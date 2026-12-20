# tjattui design handoff

This file is for Claude Design. It tells what the terminal client looks like now, the limits of
the medium, and the questions that are open. Answer in this file or in the PR, and the next
code session reads it from here.

The earlier design work is the Claude Design project "Tjattui UI Design Request". Its design 2d
became the `rail` message style.

## What tjattui is

A WeeChat relay client for IRC in the terminal, written with ratatui. One user, on one laptop,
in a foot window that niri shows as a drop-down on Mod+I. The goal: a Slack-like chat in the
terminal that is nice to look at and fast to use with the keyboard and the mouse.

## The medium: limits for each design

- The grid is cells, not pixels. One cell is about 8 x 16 px. A design must give positions in
  columns and rows.
- Text is monospace. Each glyph is 1 cell wide. Emoji and other wide glyphs are 2 cells and
  break alignment. Use them only where alignment does not matter.
- Colors are 24-bit, foreground and background per cell. There is no alpha. A tint is a mix that
  we compute (see the tokens).
- Styles: bold, italic, underline. No font sizes. A title is bold or a color, not bigger.
- Box drawing glyphs: `─ │ ╭ ╮ ╰ ╯`, blocks `▎ ▌ █ ▁..█` and dots `• ● ◦ ⋮ ⋯`. These are safe.
- Images: real images through sixel (foot) or the kitty protocol, in a rectangle of cells. Text
  must not draw over an image. A label goes next to an image, not on it.
- The window size changes. Below 90 columns or 16 rows the client is minimal (chat and input).

## Screens

All renders are 200 to 220 columns. The PNGs come from a tmux capture, so the images are
halfblocks and some bold text lost its color (see "Rendering notes").

| File | What |
| --- | --- |
| `screens/rosepine-full.png` | Full layout, rose-pine, Slack style |
| `screens/sakura-full.png` | Full layout, sakura (light pink) |
| `screens/latte-full.png` | Full layout, catppuccin-latte (light) |
| `screens/bubble-min.png` | Minimal mode with a sidebar, bubblegum (dark pink) |
| `screens/nixos-minimal.png` | Minimal mode, the nixos theme, rail style |
| `screens/card.png` | Nick card over the chat, and a deep YouTube card with a poster |
| `screens/switcher.png` | C-k quick switcher |
| `screens/picker.png` | F6 theme picker, live preview |
| `screens/menu.png` | The menu (F10 or the `≡` button) |
| `screens/hints.png` | C-o hint labels on links, images and the menu button |

## Layout

```
 ≡ tjattui ✦ [#channel] topic ...                         ● connected [22:37]   header
 [nicks][msgs 1h][active 1h][links][messages / 5m, last 3h ▁▂▅]               stat row (F5)
 ╭ channels ──╮⋮╭ #channel 16 members · 60 lines ──╮⋮╭ images 2 ────────── × ╮
 │ ▾ channels │ │ B batikdruid 19:14                │ │ [thumb] [thumb]        │
 │ ▌# chan  3 │ │   message text                    │ │                        │
 │ ▾ direct   │ │   ▎ card: site · facts            │ ╰────────────────────────╯
 │  A ann     │ │   ▎ title                         │            ⋯
 │ ▾ servers  │ │   ▎ text                          │ ╭ links ───────────── × ╮
 │  ◦ libera  │ │   [image or video slot]           │ │ ▶ YouTube nick · 32m  │
 ╰────────────╯ ╰───────────────────────────────────╯ │   title, facts, text  │
               [#channel] › message #channel ✦        ╰───────────────────────╯
 C-k jump  M-a activity  C-o hints  ...                     ✦ theme  weechat 4.10   footer
```

- Channel list (F3): sections `channels`, `direct messages`, `servers`. A direct message has an
  avatar chip with the initial in the nick color. Unread is bold with a gray count chip, a
  mention a warning chip.
- Chat: the message style is `slack` (header row: avatar chip, nick, time; text under it; a
  run ends after 10 minutes), `rail` (nick at the left of a rail in its color) or `classic`
  (time and prefix in a gutter).
- Sidebar (F2): the panels `images`, `links`, `nicks`, `stats` in the order of `[ui] panels`.
  Each panel: `×` hides it, a drag on the title moves it, a drag on the `⋯` grip under it sets
  its height. The `⋮` grips set the width of the channel list and of the sidebar.
- Composer: the channel chip, `›`, the input. Up and Down recall sent lines.

## Components

- Link card (a Slack unfurl): a `▎` bar in accent2 on a `card` tint, max 84 columns. Row 1: site
  (accent2, bold) and facts (author · `▶ 3:42` · `12.4k views` · date) in dim. Then the title
  (bright, bold, max 2 rows), the text (soft, max 3 rows), for a video a row with the play
  state, then the thumbnail (24 x 6 cells) or the video slot (48 x 12 cells).
- Inline video: plays muted in its slot at 10 frames a second. A second click fills the screen.
- Lightbox: an image fills the screen, `image 3 / 7`, Left and Right.
- Nick card: avatar chip and nick in the border, mode, stats, an activity bar chart by hour,
  recent messages and links. Keys in the bottom border.
- Chips: ` text ` with a background. Keys in the footer, counts, the clock, labels.
- Day rule: `──── ✦ Sunday 20 December ✦ ────`, the glyph of the theme.
- Hint labels: a warning chip with one or two letters on each link, image and the menu button.

## Tokens

Each theme gives 12 colors with the names of `local.theme.color` in the NixOS repo, and an
ornament glyph. `src/theme.rs` mixes the rest, so a theme with a dark `subtle` stays readable.

| Token | Use |
| --- | --- |
| `bg` | Panels and chat |
| `surface` | The frame between the panels, overlays |
| `overlay` | Input row, selected rows, key chips |
| `fg`, `bright` | Text, strong text |
| `accent` | Links, the selected mark, key letters, prompt chip |
| `accent2` | Titles of cards, the bar of cards, borders of overlays |
| `success`, `warning`, `error` | Online, mentions and hints, offline and parts |
| `dim` = mix(fg, bg, 0.55) | Times, facts, secondary text |
| `soft` = mix(fg, bg, 0.78) | Card text, quieter text |
| `line` = mix(fg, bg, 0.16) | Borders, rails, rules |
| `own` = mix(accent, bg, 0.10) | Rows of your own messages |
| `mention` = mix(warning, bg, 0.16) | Rows that mention you |
| `card` = mix(accent2, bg, 0.07) | Link card blocks |
| nicks | A palette per theme, or a hue from the hash of the nick |

Themes: `nixos` (from the config), catppuccin macchiato, mocha and latte, `sakura` (light pink,
`✿`), `bubblegum` (dark pink, `♥`), tokyo-night, rose-pine (`❀`), gruvbox, nord (`❄`),
dracula, grafana. The palettes are in `SPECS` in `src/theme.rs`.

## Open questions for design

1. The Slack style takes a header row for each run. Is a denser variant needed (avatar and
   nick on the first text row) for small windows?
2. The stat row and the stats panel show the same numbers. Keep one?
3. Link cards in the chat and in the links panel: same layout, or a more compact panel card?
4. The images grid has 24 x 6 cell thumbnails. Bigger cells in a wide sidebar? (A new size
   makes the image protocol encode a second copy.)
5. Video: where do the play, pause and stop controls go, if text cannot draw on the frame?
6. A better unread marker: a `new` rule in the chat, as in Slack?
7. The light themes (sakura, latte): do the tints have enough contrast?
8. A file transfer between tjattui users (DCC) is coming. How should a file card and the
   progress look in the chat?

## Rendering notes

- The renders come from `tmux capture-pane -e`, charm-freeze and rsvg-convert. freeze drops the
  color of bold text that comes right after a color code, so some bold text is gray in the PNGs
  but not in the terminal.
- Images in the PNGs are halfblocks. In foot they are sixel, at full resolution in the cells.

## Code map

| Part | File |
| --- | --- |
| Layout, panels, chat rows, overlays | `src/ui.rs` |
| Themes and tokens | `src/theme.rs` |
| Keys, mouse, drags | `src/app.rs` |
| Cards and thumbnails | `src/preview.rs` |
| Video player | `src/video.rs` |
| Settings that persist (`[ui]`) | `src/config.rs` |
