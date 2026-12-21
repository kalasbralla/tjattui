# tjattui, theming overhaul plan

Date: 2026-12-21. Read the repo `CLAUDE.md` first.

Status (2026-12-21): done are popups with `Shadow` and a dark backdrop, the chat scrollbar,
tachyonfx (phase 7 effects), readable nick colors, `/me`, Nerd Font icons with a plain
fallback and a nick mark per theme (6.1, part of 2), identicons on the profile page (part of
6.2), the link popup, the page tabs, rounded chips and tabs, and reactions from the fallback
grammar (4, without the tag form, the picker and the daily stats rule). Open: phase 1 tokens,
the rest of 2, 3 and 4, 5 cards, 6.3 SVG, 8 tooling.

The goal: message lines, nicks, reactions, `/me` lines and link cards get a clear look of
their own in each theme, and the UI uses all that ratatui 0.30, ratatui-image and the terminal
(foot with sixel and a Nerd Font) can do. Work one phase at a time. After each phase: `cargo fmt`,
`cargo clippy --all-targets` clean, `cargo test`, commit, push, `cargo build --release`, and
restart the client (see "Workflow").

## Facts that were checked (2026-12-21)

| Thing | Fact | Source |
| --- | --- | --- |
| ratatui | 0.30.2 in `Cargo.lock`, also the newest on crates.io | crates.io |
| `widgets::Shadow`, `widgets::Fill` | exist in ratatui 0.30 | docs.rs/ratatui/latest/ratatui/widgets |
| `symbols::border` | has `ONE_EIGHTH_WIDE`, `ONE_EIGHTH_TALL`, `PROPORTIONAL_*`, `QUADRANT_*` | docs.rs/ratatui/latest/ratatui/symbols/border |
| `symbols::Marker` | has `Braille`, `HalfBlock`, `Quadrant`, `Sextant`, `Octant` | docs.rs/ratatui/latest/ratatui/symbols/enum.Marker.html |
| tachyonfx | 0.25.3, depends on `ratatui-core ^0.1.2` (the lock has 0.1.2) | crates.io API, dependencies of 0.25.3 |
| resvg | 0.51.0 (SVG to pixels, pure Rust) | crates.io |
| ratatui-image | 12.0.0 in the lock: sixel, kitty, iTerm2, halfblocks | Cargo.lock |
| Font of the test terminal | foot uses `JetBrainsMono Nerd Font:size=12` | `~/.config/foot/foot.ini` |

Verify a version again before you add a crate. Do not guess an API: read docs.rs.

## The limits of the medium

These are true for each design in this plan. Do not plan around them.

1. **The cell grid.** Text is in cells of about 8 x 16 px. There is no font size, no sub-cell
   position for text, no kerning. Bold, italic, underline, reverse, dim and strikethrough are all.
2. **Color is per cell.** One fg and one bg for each cell, 24-bit. There is no alpha. A "tint" is
   a color that the code mixes (`theme::mix`). Under an image there is no text.
3. **Sub-cell shapes only with glyphs.** Half blocks `▀▄`, eighth blocks `▁..█ ▏..▉`, quadrants,
   sextants and octants give 2 to 8 "pixels" per cell, but each cell still has only 2 colors.
   Octants and sextants need a font that has them; foot draws block glyphs itself, so they are
   safe in foot.
4. **Images are cell rectangles.** ratatui-image puts a bitmap in a rectangle of whole cells.
   Images do not overlap text and have no transparency against the cell bg. Each new image costs
   an encode (sixel) and a transfer. Keep the count on screen small, reuse protocols
   (`Mini` in `src/preview.rs`), and never re-encode an image on each frame.
5. **SVG is not native.** An SVG must be rasterized (resvg) to a bitmap, then shown as an image.
   So an SVG icon has the same cost and limits as an image, and it is wrong for small inline
   icons in text. Use it only for large art (splash, avatars, empty states).
6. **Nerd Font icons are text.** They are one glyph each (some 2 cells wide in practice), they
   take the fg color, and they work in each place where text works. They depend on the font:
   with no Nerd Font they show as boxes. So each icon needs a plain fallback (`[ui] icons =
   "nerd" | "plain"`).
7. **Emoji are 2 cells wide.** `unicode-width` gives the width. A variation selector (U+FE0F)
   can make foot and unicode-width disagree. Test reaction chips with `❤️` and `👍🏽`.
8. **Redraw rate.** The loop draws on events and on a 1 s tick. Animation (tachyonfx) needs a
   frame timer of about 30 fps while an effect runs, and back to the 1 s tick when idle. Sixel
   images must not redraw on each animation frame.
9. **The tmux/freeze renders lie a little.** They drop the color of bold text after a color code
   and do not draw some block glyphs. foot is the truth (see `CLAUDE.md`).

## What the code does now

- `src/theme.rs`: 12 base tokens per theme (`bg surface overlay subtle muted fg bright error
  warning success accent accent2`), a nick palette, and `finish()` mixes `dim soft line own
  mention card`. `nick()` picks from the palette or a hue from a hash, then moves the color
  toward `bright` until the WCAG contrast on `bg` is 4.5 (commit b0eaf64).
- `src/ui.rs`: `chat_rows` with three styles (`slack_rows`, `rail_rows`, `line_rows`),
  `styles()` and `tint()` for each kind of line, `preview_rows` for cards, `ink()` maps the 16
  IRC colors to tokens, `fold_row`, `new_rule`, `day_rule`.
- `/me`: a `*`, italic text between the nick color and `fg`, a faint tint of the nick color.
- Reactions: none.
- Link card: a `▎` bar in `accent2` on the `card` tint, a small thumbnail at the left, three
  text rows.

## Phase 1: semantic tokens

Add tokens so no draw function mixes colors by hand. All are made in `Theme::finish()` from the
12 base tokens, so the `[theme]` table of a config needs no change.

| Token | Made from | Use |
| --- | --- | --- |
| `text_faint` | `mix(fg, bg, 0.42)`, checked to 3.0 on `bg` | Times, fold rows |
| `link` | `accent2`, checked to 4.5 on `bg`, `card`, `own` | Links in text |
| `action_fg(nick)` | `mix(nick, fg, 0.45)` | `/me` text |
| `action_bg(nick)` | `mix(nick, bg, 0.08)` | `/me` row |
| `reaction_bg` | `mix(fg, bg, 0.10)` | Reaction chip |
| `reaction_own_bg` | `mix(accent, bg, 0.22)` | Chip with your own reaction |
| `reaction_fg` | `fg` | Chip count |
| `card_edge(nick)` | nick color of the poster, or `accent2` | Bar at the left of a card |
| `card_title`, `card_site`, `card_text` | `bright`, `accent2`, `soft` | The rows of a card |
| `rule_new` | `error` | New messages rule |
| `rule_day` | `accent2` on `line` | Day rule |
| `scroll_thumb`, `scroll_track` | `accent`, `line` | Scrollbar |

Add `fn readable(c, bg, min) -> Color` (generalize the loop in `nick()`) and use it for each fg
token above. Add a test like `mixes_and_converts`: for each theme in `SPECS`, each text token has
the contrast of the table on each bg where it is drawn (as the RULES list in
`tjatt/src/ui/theme/contrast.ts`).

Optional: move the mixing to Oklch with the `palette` crate (ratatui has a `palette` feature with
`Color::from_hsluv`). Do this only if the RGB mix gives muddy tints in a test render. It is not
required.

Done when: no `theme::mix` call is left in `src/ui.rs` for these parts, and the contrast test
passes for each theme.

## Phase 2: nicks

1. Hash nicks to an even lightness. For a theme without `nicks`, use HSLuv
   (`Color::from_hsluv`, ratatui `palette` feature) with a fixed lightness (70 on dark, 40 on
   light) and the hue from the hash. The current HSL with `readable()` is the fallback.
2. Avoid near collisions: when two nicks in the nick list of the buffer get palette entries
   closer than 25 degrees of hue, the second one takes the next free entry. Keep the result
   stable for the session (a `HashMap` in `App`), so a color never changes while you read.
3. The avatar chip: today it is the initial on the nick color. Option A (text): two letters
   on the nick color. Option B (image, see phase 6): a 2 x 1 cell identicon bitmap. Start with A.
4. Mentions of a nick in the text (`nick:` at the start, or the nick anywhere) are drawn in
   that nick color, bold. Your own nick in a message stays the `mention` style.
5. The nick list and the channel list use the same color and the same chip as the chat.

Done when: the nick list of a busy channel shows no two neighbours with the same color in
tjattis, catppuccin-latte and grafana.

## Phase 3: message lines

1. Own lines: keep the `own` tint, and add a `▎` in `accent` at the left edge in `slack` and
   `classic` style, so an own line reads without color vision.
2. Mentions: the `mention` tint plus a `▎` in `warning` and the `mention` chip (slack) as now.
3. Continuation rows in `slack`: no lead glyph. A terminal has no hover, so the time shows at
   the right edge only when it differs from the row above (as `rail`).
4. Quotes and replies (the tjatt fallback grammar, see phase 4): a line `nick: re "snippet":
   text` draws a first row `┌ nick: snippet` in `text_faint`, with the bar in the nick color of
   the parent, then the text.
5. Code: text between backticks gets `overlay` bg and `bright` fg. A line that starts with
   `> ` gets a `▎` in `line` and `soft` text.
6. Fold rows (`⇄`) and server lines take `text_faint`, one row.
7. Rules: the new messages rule and the day rule use `ONE_EIGHTH` glyphs (`▁` or `─`) with the
   label as a chip, not bold text on a line.

## Phase 4: reactions

There are no reactions in tjattui today. Use the rules of tjatt, so both clients agree:

- Source of the rules: `~/misc/dev/projects/tjatt/src/addon/fallback.ts` (`parse`, `react`,
  `reactionEmojis`) and `tjatt/docs/superpowers/specs/2026-11-21-irc-addon-design.md`, section
  "The fallback grammar". Test vectors: `tjatt/tests/vectors/fallback.json`. Port the parts
  for reactions and use the same vectors in a Rust test.
- Fallback form: a line `<nick>: <1 to 3 emoji>` with nothing else is a reaction on the newest
  message or action of `<nick>` in the last 10 minutes (`SHORT_REPLY_MS`) and the last 500 lines.
  With no parent it is a normal line.
- Tag form: WeeChat keeps IRCv3 client tags as line tags `irc_tag_+draft/react=<emoji>` with
  `irc_tag_+draft/reply=<msgid>`, and the parent has `irc_tag_msgid=<id>`. WeeChat changes each
  comma of a value to `;` (`tjatt/src/source/weechat/map.ts`, `ircTag`). Read `tags_array` in
  `src/model.rs` (it already reads `irc_action`, `irc_privmsg`, `self_msg`).

Model: `Buffer` gets `reactions: HashMap<LineKey, Vec<Reaction>>` with `emoji`, `nick`, `own`.
A reaction line is hidden in the chat. Open decision 1 says if it counts in the daily stats.

Draw: one row under the message (and under its card), a chip per emoji: ` 👍 3 ` on
`reaction_bg`, ` ❤️ 1 ` on `reaction_own_bg` when one is yours, one cell between chips, at most
12 chips, then `+n`. With `[ui] icons = "nerd"` the chips get rounded ends with the Nerd Font
powerline glyphs `` and `` (U+E0B6, U+E0B4) in the chip color on the row bg. A click on a
chip puts `<nick>: <emoji>` in the input (rule 1 of the addon spec: never send a line that the
user did not see). Hover is not possible, so the nicks show in the profile style popup on a
right click or with C-o hints.

Send: `M-r` on the newest line of a nick or a hint (C-o) opens an emoji picker (the emoji list
of `src/emoji.rs`, fuzzy as C-k) and puts the fallback line in the input.

Done when: the vectors pass, and a test buffer with `ann: hi` then `bob: ann: 👍` draws one
message with one chip.

## Phase 5: link cards

1. The bar at the left takes the nick color of the poster (`card_edge`), so a card reads as part
   of its message.
2. The card is a tinted block with an eighth-block edge: `▕` or the `ONE_EIGHTH_WIDE` set for
   the right edge, so the block has a soft end, not a hard cut of the tint.
3. A site icon in front of the site name: a Nerd Font glyph for known sites (YouTube, GitHub,
   Wikipedia, Reddit, Twitter/X, Mastodon, Spotify, SoundCloud, Twitch, Vimeo) and `` (globe)
   for the others, with a plain fallback (`▶`, `◆`, `•`). One table in `src/preview.rs` or a
   new `src/icons.rs`. Pick code points from https://www.nerdfonts.com/cheat-sheet and test each
   in foot.
4. Facts row: chips for the length (`▶ 3:42`) and the views, in `card_site` and `text_faint`.
5. The poster thumbnail keeps the rules of `CLAUDE.md` (Mini 14 x 3 in cards, 24 x 6 in the
   grid).
6. Loading: while a preview downloads, one row `⋯ loading site.com` with a spinner glyph that
   steps on the tick (`⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏`), no new crate needed.

## Phase 6: icons, bitmaps and SVG

1. **Nerd Font icons** (cheap, do first). A new `src/icons.rs` with a struct of `&'static str`
   for each icon in two sets, `NERD` and `PLAIN`, picked by `[ui] icons` (F1 row, default
   `nerd`). Places: the channel list (`#` channel, `@` direct, server), panel titles (images,
   links, mentions, nicks, stats), the header status, the menu, card sites, file kinds, the
   footer keys. Keep each icon 1 cell wide: test with `unicode-width` and in foot; if foot draws
   a glyph 2 wide, add a space after it in the layout.
2. **Bitmaps** (ratatui-image, already in use): avatars as identicons. Make a 5 x 5 symmetric
   pattern from the nick hash in the nick color on `bg`, scale to the cell size, and show it in
   a 2 x 1 cell slot in the slack header row. Cache one protocol per nick. Do this only in the
   slack style and only when the chat has images on (the protocol cost is per visible row).
3. **SVG** (resvg 0.51, new dependency): only for large art. Candidates: the splash or the empty
   state of a buffer (the app name and icon), and the daily stats charts at high resolution.
   Rasterize once per size and theme, cache as PNG in the preview cache. Do not use SVG for
   inline icons (limit 5). Check that resvg builds with no C code (it is pure Rust) so
   `package.nix` stays simple.

## Phase 7: ratatui widgets and effects

| Idea | API | Where |
| --- | --- | --- |
| Shadow under overlays | `widgets::Shadow` | C-k switcher, menu, search, theme picker, lightbox |
| Dim behind overlays | dim the buffer cells, or a `Shadow` preset | same |
| Scrollbar | `widgets::Scrollbar`, `ScrollbarState` | chat (only while scrolled back), sidebar panels with `↑n`, gallery |
| Padding | `Block::padding`, `widgets::Fill` | composer and cards: a tinted fill with one column of padding in place of a border |
| Sparklines | `widgets::Sparkline`, or `Marker::Octant` in a `Canvas` | activity per buffer in the channel list, profile and daily pages |
| Charts | `Chart`, `BarChart` with `Marker::Braille` or `Octant` | daily stats hours and heatmap |
| Tabs | `widgets::Tabs` | profile page in a narrow window |
| Effects | `tachyonfx` 0.25.3 | see below |

Effects (tachyonfx, optional, behind `[ui] effects = true|false`, default on):

- `fx::fade_from_fg` on a new line in the open buffer, about 300 ms.
- `fx::sweep_in` when an overlay opens, `fx::dissolve` or `fade_to` when a panel closes.
- `fx::hsl_shift_fg` with `ping_pong` as a short pulse on a new mention chip in the channel list.
- `fx::coalesce` on the app name at start.

Rules: the event loop in `src/main.rs` gets a frame timer of about 33 ms while an effect runs,
and stays at the 1 s tick when idle. An effect never runs over a cell with an image. Not all
terminals tell the focus of the window, so keep each effect short.

## Phase 8: theme tooling

1. A render check for each theme: a test that builds a fixed `Buffer` (own line, mention, /me,
   reaction, card, fold, day rule) and draws it with `ratatui::backend::TestBackend` for each
   theme. Assert the contrast of each drawn fg/bg pair with `readable()`. This finds bad tokens
   with no screenshots.
2. Update the F6 picker preview so it shows the same fixed scene.
3. Update `docs/design/HANDOFF.md` on branch `design/handoff` with new screens (helper
   `/tmp/opencode/shot.sh` may be gone; the method is in `CLAUDE.md`, "Check the look").

## More crates to consider

Versions as the research of 2026-12-21 found them. Verify again before you add one.

| Crate | Use here |
| --- | --- |
| `tui-big-text` 0.8 | A big name on the profile page, the empty state of a buffer |
| `throbber-widgets-tui` 0.11 | A spinner while a preview loads or the relay connects |
| `tui-textarea` | A real editor for the input: selection, undo, multi-line |
| `nucleo` (helix) | Better fuzzy matching for C-k and C-f |
| `palette` 0.7 | Oklch mixing for tints and nick colors (phase 1) |
| `colorgrad` 0.9 | Gradients for rules and the header |
| `tui-markdown` 0.3 | `*bold*`, `code` and quotes in messages |
| `resvg` 0.51 | SVG art (phase 6.3) |

## Order and size

| Phase | Size | Depends on |
| --- | --- | --- |
| 1 tokens | small | - |
| 2 nicks | small | 1 |
| 3 lines | medium | 1 |
| 6.1 Nerd icons | small | - |
| 5 cards | small | 1, 6.1 |
| 4 reactions | large (model, parse, draw, send) | 1, 3 |
| 7 widgets | medium | 1 |
| 7 effects | medium (event loop) | 7 widgets |
| 6.2 identicons | medium | 2 |
| 6.3 SVG | medium, new crate | - |
| 8 tooling | small | 1 |

## Workflow for each phase

```
nix develop -c cargo fmt
nix develop -c cargo clippy --all-targets
nix develop -c cargo test
git commit && git push origin main
nix develop -c cargo build --release
for id in $(niri msg --json windows | jq -r '.[] | select(.app_id=="tjattui") | .id'); do niri msg action close-window --id $id; done
setsid -f footclient --app-id tjattui --title tjattui "$PWD/target/release/tjattui"
```

Also update `CLAUDE.md` (the "Decisions" list) with each decision. Test live in tmux on its own
socket with a copy of the config (`CLAUDE.md`, "Test live"). Do not update the NixOS flake
input; the user does it.

## Open decisions for the user

1. Do reaction lines count as messages in the daily stats?
2. Default of `[ui] icons`: `nerd` (the test terminal has the font) or `plain`?
3. Effects on by default?
4. Identicon avatars, or keep the letter chips?
