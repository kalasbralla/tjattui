# tjattis design handoff

This file is for Claude Design. It tells what the terminal client looks like now, the limits of
the medium, and the questions that are open. Answer in this file or in the PR, and the next
code session reads it from here.

The earlier design work is the Claude Design project "Tjattui UI Design Request". Its design 2d
became the `rail` message style. The repo is still called tjattui; the app shows the name of
`[ui] app_name`, by default `tjattis ♥`.

## What tjattis is

A WeeChat relay client for IRC in the terminal, written with ratatui. One user, on one laptop,
in a foot window that niri shows as a drop-down on Mod+I. The goal: a Slack-like chat in the
terminal that is nice to look at and fast to use with the keyboard and the mouse.

## The medium: limits for each design

- The grid is cells, not pixels. One cell is about 8 x 16 px. A design gives positions in
  columns and rows. Padding smaller than a row is possible only with block glyphs (`▔ ▀ ▄`).
- Text is monospace. Each glyph is 1 cell wide. Emoji and other wide glyphs are 2 cells.
- Colors are 24-bit, foreground and background per cell. There is no alpha. A tint is a mix that
  the code computes (see the tokens).
- Styles: bold, italic, underline. No font sizes. A title is bold or a color, not bigger.
- Box drawing glyphs: `─ │ ╭ ╮ ╰ ╯ ├ ┤`, blocks `▎ ▌ █ ▁..█` and dots `• ● ◦ ⋮ ⋯`. These are safe.
- Images: real images through sixel (foot) or the kitty protocol, in a rectangle of cells. Text
  must not draw over an image. A label goes next to an image, not on it.
- The window size changes. Below 90 columns or 16 rows the client is minimal (chat and input).

## Screens

The renders are 200 to 220 columns, from a tmux capture: images are halfblocks, some bold text
lost its color, and the last column of the window is cut (see "Rendering notes").

| File | What |
| --- | --- |
| `screens/tjattis-minimal.png` | Minimal mode with the sidebar, theme tjattis, Slack style |
| `screens/tjattis-full.png` | Full layout: header, stat row, chat box, sidebar |
| `screens/profile.png` | The page of a nick: stats, activity, messages, links, images |
| `screens/daily.png` | F7 daily stats: leaderboard, who talks when, awards, words |
| `screens/search.png` | C-f search with the hits marked |
| `screens/sakura-full.png` | Theme sakura (light pink), an older layout |
| `screens/latte-full.png` | Theme catppuccin-latte (light), an older layout |
| `screens/bubble-min.png` | Theme bubblegum (dark pink), an older layout |
| `screens/switcher.png` | C-k quick switcher |
| `screens/picker.png` | F6 theme picker, live preview |
| `screens/menu.png` | The menu (F10 or the `≡` button) |
| `screens/hints.png` | C-o hint labels on links, images and the menu button |

## Layout

```
 ≡ tjattis ♥ [#channel] topic ...                         ● connected [01:09]   header
 ▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔▔   hairline
 ╭ channels ╮⋮╭ #channel 16 members · 72 lines ──╮⋮╭ images 6 ─────────── × ╮
 │ ▾ channels│ │ B batikdruid 19:14  mention      │ │ [thumb][thumb]         │
 │ ▌# chan  3│ │   message text                   │ ├ links ──────⋯────── × ┤
 │ ▾ direct  │ │   ▎[img] site · facts            │ │ ▶ YouTube nick · 32m   │
 │  A ann    │ │   ▎[   ] title                   │ │   title                │
 ╰───────────╯ │   ▎[   ] ▶ open in mpv           │ ├ mentions 4 ─⋯────── × ┤
               ╰──────────────────────────────────╯ │ #chan nick · 2m        │
               [#channel] › message #channel ♥       ╰────────────────────────╯
 C-k jump  M-a activity  C-o hints  ...                     ♥ theme  weechat 4.10   footer
```

- Channel list (F3): sections `channels`, `direct messages`, `servers`. A direct message has an
  avatar chip with the initial in the nick color. Unread is bold with a gray count chip, a
  mention a warning chip.
- Chat: the message style is `slack` (header row: avatar chip, nick, time; text under it; a
  run ends after 10 minutes), `rail` (nick at the left of a rail in its color) or `classic`
  (time and prefix in a gutter). A red `new messages` rule marks the last visit. Three or more
  joins and parts fold into one `⇄` row. A day rule tells the messages and people of its day.
- Sidebar (F2): one box with sections, as a user (batikdruid) proposed: the first panel has the
  top, each next one a `├─ title ─┤` joint, only the end a bottom. Panels: `images`, `links`,
  `mentions`, `nicks`, `stats`, in the order of `[ui] panels`. `×` hides a panel, a drag on its
  name moves it, a drag on the rest of its title row (the `⋯` grip) sets the height. The `⋮`
  grips set the width of the channel list and of the sidebar.
- Minimal mode: a hairline under the header and an empty row above the input. Users found full
  empty rows and half-block bands too heavy.
- Composer: the channel chip, `›`, the input. Up and Down recall sent lines, Tab completes
  commands, `:emoji` and nicks.

## Components

- Link card (a compact Slack unfurl, 3 rows): the small copy of the image (at most 14 x 3 cells)
  at the left, then site and facts (author · `▶ 3:42` · `12.4k views` · date), the title, and
  one more row (text, or `▶ open in mpv` for a video site). A `▎` bar in accent2 on a `card`
  tint. Only a video file has a big slot under the card for its poster and player.
- Image: in the chat at `[ui] image_size` (24 x 6, 40 x 12 or 64 x 20 cells), the link text is
  hidden by default. In the images panel each image takes only its own cells, one column apart.
- Lightbox: an image fills the screen, `image 3 / 7`, Left and Right.
- Profile page (a click on a nick): avatar chip, mode, stats, an activity chart by hour, then the
  messages, links and images of the nick side by side (tabs in a narrow window).
- Daily stats (F7): numbers, hours, a leaderboard with medals, a heatmap of who talks when,
  awards (chatterbox, early bird, night owl, link dropper, curious, novelist), top words, most
  mentioned. Left and Right go to other days.
- Search (C-f): hits with the match marked; a jump puts the line in the middle and lights it up.
- Chips: ` text ` with a background. Keys in the footer, counts, the clock, labels.
- Hint labels: a warning chip with one or two letters on each link, image and the menu button.

## Tokens

Each theme gives 12 colors with the names of `local.theme.color` in the NixOS repo, and an
ornament glyph. `src/theme.rs` mixes the rest, so a theme with a dark `subtle` stays readable.

| Token | Use |
| --- | --- |
| `bg` | Panels and chat |
| `surface` | The frame between the panels, overlays, the header bar |
| `overlay` | Input row, selected rows, key chips |
| `fg`, `bright` | Text, strong text |
| `accent` | Links, the selected mark, key letters, prompt chip |
| `accent2` | Titles of cards, the bar of cards, borders of overlays |
| `success`, `warning`, `error` | Online, mentions and hints, offline, parts and the new rule |
| `dim` = mix(fg, bg, 0.55) | Times, facts, secondary text |
| `soft` = mix(fg, bg, 0.78) | Card text, quieter text |
| `line` = mix(fg, bg, 0.16) | Borders, rails, rules |
| `own` = mix(accent, bg, 0.10) | Rows of your own messages |
| `mention` = mix(warning, bg, 0.16) | Rows that mention you, search hits |
| `card` = mix(accent2, bg, 0.07) | Link card blocks |
| nicks | A palette per theme, or a hue from the hash of the nick |

IRC colors of messages go to the theme too: red to `error`, green to `success`, blue to
`accent` and so on. Extended colors stay 256 colors.

Themes: `tjattis` (the default: neon pink and cyber cyan on night purple, `♥`), `nixos` (from
the config), catppuccin macchiato, mocha and latte, `sakura` (light pink, `✿`), `bubblegum`
(dark pink, `♥`), five cyberspace themes `neonwire`, `ghostmesh`, `datahaven`, `koinull`,
`synapse`, then tokyo-night, rose-pine, gruvbox, nord, dracula, grafana. F8 picks one at random.

## Open questions for design

1. The Slack style takes a header row for each run. Is a denser variant needed for small windows?
2. The stat row and the stats panel show the same numbers. Keep one?
3. Minimal mode: is the hairline under the header the right weight, or should the header end in
   a different way?
4. The images grid has 24 x 6 cell cells. Bigger cells in a wide sidebar?
5. The light themes (sakura, latte): do the tints have enough contrast?
6. The daily stats page: what else belongs on it, and how should a week view look?
7. A file transfer between tjattis users is built but paused. How should a file card and the
   progress look in the chat?

## Rendering notes

- The renders come from `tmux capture-pane -e`, charm-freeze and rsvg-convert. freeze drops the
  color of bold text that comes right after a color code, so some bold text is gray in the PNGs
  but not in the terminal. freeze also cuts the last column, so the right border of the sidebar
  is missing in the renders.
- Images in the PNGs are halfblocks. In foot they are sixel, at full resolution in the cells.
- The screenshots show real messages of #styrelserummet.

## Code map

| Part | File |
| --- | --- |
| Layout, panels, chat rows, overlays | `src/ui.rs` |
| Themes and tokens | `src/theme.rs` |
| Keys, mouse, drags | `src/app.rs` |
| Cards and thumbnails | `src/preview.rs` |
| Daily stats | `src/daily.rs` |
| Settings that persist (`[ui]`) | `src/config.rs` |
