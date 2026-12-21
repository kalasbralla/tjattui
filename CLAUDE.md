# tjattui

A ratatui terminal client for the WeeChat relay protocol. It is one binary for one user. It is
not a service.

## Commands

- `nix develop -c cargo test` runs the unit tests. cargo is only in the dev shell.
- `nix develop -c cargo fmt` formats the Rust code.
- `nix build` builds `package.nix`. `buildRustPackage` runs `cargo test` in the build.
- `nix run` starts the client with `~/.config/tjattui/config.toml`.
- `nix flake check` builds the package. There is no module to check.
- `nix fmt` formats the Nix files with nixfmt.

## Shape

- `src/main.rs` has the event loop: terminal keys, relay events and a 1 s tick.
- `src/relay.rs` connects over `tcp://`, `ws://` or `wss://`, does the handshake and the sync. It
  connects again 5 s after a disconnect.
- `src/proto.rs` decodes the WeeChat binary messages and their color codes (`parse_colors`). `src/model.rs` holds the buffers, lines
  and nicks.
- `src/app.rs` has the state and the keys. `src/ui.rs` draws the screen. `src/theme.rs` has the
  colors.
- `src/config.rs` reads the config and writes the `[ui]` table back.
- `src/preview.rs` downloads links, reads the og tags of web pages and holds the preview cache.
- `src/emoji.rs` has the emoji shortcodes and the commands for Tab.
- `src/transfer.rs` sends files between tjattis users: the offer is the CTCP `TJATTIS-FILE <code>
  <size> <name>`, and wormhole-rs (magic-wormhole) moves the file, end to end encrypted.
- `src/video.rs` plays a video muted in its chat slot: yt-dlp for the stream of a site, ffmpeg
  for raw frames. `package.nix` puts ffmpeg and yt-dlp on the PATH. mpv comes from the user.

## Decisions

- The config is `$XDG_CONFIG_HOME/tjattui/config.toml`. `TJATTUI_URL` and `TJATTUI_PASSWORD`
  override it. The password comes from `password_command`, never from the file.
- Only plain password auth (`password_hash_algo=plain`). wss and the tailnet give the encryption.
- The sync asks for `first_line(*)` of each buffer, so the client gets each line that WeeChat
  keeps in memory (`weechat.history.max_buffer_lines_number`, 4096 on fraktal). Older lines are
  only in the logs on fraktal, which the relay cannot read. The relay messages use zlib.
- The `[theme]` keys are the `local.theme.color` tokens of the NixOS repo, so Nix can pass that
  attrset directly.
- The F1 settings page writes `[ui]` with `toml_edit` and keeps the comments of the file. If the
  file is read-only (from the Nix store), a change lasts until exit.
- The colors and attributes of a message are kept (`Line::paint`). The 16 colors of WeeChat go
  to colors of the theme (`ink()` in ui.rs), so bots fit the theme; extended colors stay 256
  colors. A link is drawn over its color.
- Inline previews: the 30 newest links of the open buffer and the links on the screen are
  downloaded automatically. A card is a Slack unfurl: site and facts (author, length, views,
  date), title, up to 3 rows of text, then the og:image as a thumbnail. Video sites (YouTube,
  Vimeo and more in `is_video_site`) get the card from `yt-dlp -j`, YouTube falls back to
  oEmbed. A `video/*` link gets its length from ffprobe and a poster frame from ffmpeg.
  `image/*` gives a thumbnail in the size of `[ui] image_size`: small 24 x 6 cells (160 px),
  medium 40 x 12 (320 px, the default) or large 64 x 20 (512 px). F1 changes it, and the
  thumbnails are made again from the 1024 px copy. Bigger sizes keep a small second protocol for
  the images grid. `[ui] hide_image_urls` (on by default) hides the link of an image preview in
  the message. A video poster is 48 columns and 12 rows. foot shows sixel, kitty its own protocol, other terminals halfblocks. Specs in
  `docs/superpowers/specs/`.
- The header has no channel chip. The topic is a rainbow of the nick palette of the theme (else
  its accents); a click opens a popup with the full topic and the history of changes (lines
  with the tag `irc_topic`, `Line::topic`). `e` or a click in it makes the topic an input
  field in the popup (`App::topic_edit`); Enter sends `/topic`, Esc stops editing. The theming plan is
  `docs/superpowers/specs/2026-12-21-theming-overhaul-plan.md`.
- The message style is `[ui] style`: `slack` (header row with an avatar chip, then the text,
  runs end after 10 minutes), `rail` or `classic`. F1 cycles it.
- The shell is Slack-like: channel list with sections (F3), the chat with its composer, and a
  sidebar of `[ui] panels` (images grid, link cards, mentions, nicks, stats; F2). A panel has a
  `×` that hides it.
  The grips between the columns set `list_width` and `side_width`. A drag saves on release.
- File transfer is paused (`transfer::ENABLED = false`, and package.nix has no wormhole-rs).
  When on: `/send <nick> <path>` offers a file. The client looks for offers in the last lines of each
  buffer (WeeChat shows an unknown CTCP in the server buffer, often hidden), only from the last 10
  minutes. A strip above the input has accept, no, open and dismiss, also M-y and M-n. Files go
  to `~/Downloads/tjattis`. The code is a random nameplate and 80 random bits; the IRC server sees
  it, so a quick third party could take the file. Without wormhole-rs on the PATH the client runs
  it with `nix run nixpkgs#magic-wormhole-rs`.
- C-f searches the lines of this buffer or, with Tab, of all buffers. Enter or a click jumps:
  the chat puts the line in the middle (`ChatOpts::jump`) and lights it up for 4 seconds.
- Minimal mode has a row of air under the header, with a `▔` hairline in the color of the header,
  and an empty row above the input.
- A panel has a rounded box (`panel()`). The sidebar is one box with sections, as batikdruid
  drew it: the first panel has the top, each next one starts with a `├─ title ─┤` joint, and
  only the end has a bottom. In the sidebar a drag on the name of a panel moves it, a drag on
  the rest of its title row moves the edge above it. That grip is hidden until it is dragged. The wheel over a panel
  scrolls it (`scroll_of`, `↑n` in its title). The links panel leaves out the images. M-g or the
  `▦` of the images panel opens the gallery page with all images.
- A sixel image would cover a popup, so `lift` blanks each image of the frame (`DRAWN`) that is
  under the popup or its shadow. Popups have a padding of 2 columns and 1 row.
- A popup floats (`lift`): the screen behind it goes dark (not for the theme picker, which is
  a live preview) and a ratatui `Shadow` with the `dimmed` effect falls to its lower right. A
  scrollbar shows at the right edge of the chat only while it is scrolled back.
- Animations use tachyonfx (`effects()` in ui.rs, `[ui] effects`, on by default): the header
  coalesces at start, a new line fades in, a popup sweeps in, F8 fades from the old theme. The
  loop draws at about 30 fps only while `app.fx.is_running()`.
- A click on a card of the links panel opens a popup like a search result (`draw_link_info`):
  the address as crumbs, the title, the facts, the text and the thumbnail, then the posts of the
  link with the replies of the next 15 minutes. A click on a post, `j` or `1`-`5` jumps to it
  in the chat; `o` opens the link and `y` copies it. A hint label still opens the link.
- Icons come from `src/icons.rs`: Font Awesome glyphs of Nerd Fonts, or plain glyphs with
  `[ui] nerd_icons = false` (F1). Each theme has its own mark before a nick (`icons::nick`, a
  heart in tjattis), in the place of the old letter chip. Channels, servers, panel titles and
  link sites have icons.
- The header has tabs for the pages: chat, gallery, daily, and the nick of an open profile
  (`Target::View`, `App::go_view`). From 110 columns a tab shows its icon and name, from 70
  its icon only. A click on the stats panel or the stat row opens daily. On
  the daily page a nick of the leaderboard or of who talks when opens its profile; on a profile
  a nick of talks with opens that profile, and a buffer of buffers opens that buffer.
- Hover: crossterm mouse capture sends motion (mode 1003). A nick under the mouse glows as a
  pill in its color with `▐ ▌` ends and lights up with a tachyonfx fade (`hover()` in ui.rs).
  Over any target the pointer is a hand (OSC 22, `app::set_pointer`), reset at exit.
  A hovered nick also shows a small card under it (`hover_card`): mode, numbers, rank, badges
  and its last message.
- Images have rounded corners in their pixels (`preview::round`, blended into the bg of the
  theme, or the card tint for card thumbnails): chat images, tiles, card thumbnails, avatars.
- Chips and tabs are rounded: `chip()` and `tab()` put the Nerd Font half circles U+E0B6 and
  U+E0B4 at their ends, and `round_caps` gives each end the chip color in front and the color
  of the cell next to it behind. An active tab has the bg of the page; in minimal mode it runs
  into the row under it. The hover pill uses the same ends.
- The messages of a profile are drawn by `chat_rows` from a buffer with only the lines of the
  nick, so they look like the chat log, with day rules.
- Reactions follow the fallback grammar of tjatt (`src/react.rs`): a line `<nick>: <1 to 3
  emoji>` reacts on the newest message of that nick in the 10 minutes and 500 lines before it.
  The reaction line is hidden, and the message gets a row of chips (emoji and count, accent
  when one is yours). A click on a chip puts the same reaction in the input. IRCv3
  `+draft/react` tags are not read yet.
- In the slack style a mention has no background (`mention_rows`): a `┃` bar in the warning
  color, warm text, and while it glows a shine sweeps over the text, from the clock at draw
  time so it follows the scroll.
- In the slack style your own message is soft pills (`bubble()`): each text row on a faint
  accent tint (12 %) with round Nerd Font ends, all rows of one width, no padding rows. The
  text stays in the column of the other messages. The nick of a mention is a pill that pulses
  for 6 s (`App::pulse`, `pulse_until`) after a new mention or a change of buffer; the loop
  draws at 30 fps only then. Your header rows have no band.
- Each nick of the open buffer has a color of its own (`Theme::assign`, set each frame in the
  `NICKS` thread local that `nick_color` reads): a free entry of the palette, else a hue at the
  golden angle. Colors near `accent`, `accent2` and `warning` are left out, as the header, the
  footer and mentions use them; the topic rainbow uses only the accents.
- The look of a nick is part of the theme (`NickLook`: bold, pill, underline, brackets;
  `[theme] nick_look` for the theme of the config, which is pill by default). The slack header
  row uses it.
- The channel name before the input is plain bold text in the color of the connection;
  `[ui] input_chip = true` (F1) puts it on a chip.
- The chat is always a box titled with the buffer, its members and its lines, also in minimal
  mode. A mention drops your nick at its start (`model::strip_me`, `Buffer::me` from the local
  variable `nick`): `tugg: hi` shows `hi`, in the chat and in the mentions panel. The mentions
  panel names the buffer only when it is not the open one. `[ui] mentions_here` (F1) makes it
  list only the mentions of the open buffer. A video site keeps its thumbnail in
  a narrow links panel.
- The chat has a little air: an empty row under each day rule, and between two speakers by
  `[ui] air`: `pause` (default, when 3 minutes passed), `speaker` (each change) or `off`. A row
  is the smallest step, so the air comes less often rather than thinner. Events do not get it.
- `[ui] nick_width` (3 to 20, default 12) is the nick column of the classic and rail styles
  while the sidebar shows, `nick_width_full` while it does not (`SIDE`, `App::side_shown`). A
  drag on the edge after the column changes the one in use (`Drag::Gutter`, a `┊` shows while
  it moves).
  Below 10 the input prompt is an icon (`icons::talk`), not the channel name.
  A narrow column (under 10) in the classic style shows the nick only on the first line of a
  run, without its mode sign and cut with `…`, and the time only when it changes.
- There are no badges (night owl and so on): they were noise. Minimal mode keeps an empty row
  under the input, so it does not touch the bottom edge.
- Own lines and mentions have no row background in any style (`tint` is only for `/me`). In the
  classic and rail styles a mention has its nick in the warning color and warm text.
- A mention on screen breathes: a soft glow of 3 s up to 0.35 (`App::pulse`, `GLOW` for the
  classic and rail styles), drawn 10 times a second while `App::breathing` (about 2 % CPU). The
  6 s after a new mention pulse strongly with the shine.
- The input grows to 6 rows for long text and scrolls with the cursor (`input_rows`,
  `input_height`). Where WeeChat will split the message (`split_points`: 512 bytes per IRC line
  less the prefix, with 80 bytes kept for the host, cut at a space), the next part starts on a
  new row with `✂` in another tone, and a chip says how many messages go out. The field has
  round ends.
- C-k, or a click on the buffer name in the chat title or on the input prompt
  (`Target::Switcher`), opens a fuzzy switcher. Up and Down in the input recall the sent lines. Tab completes a
  command at the start (`emoji::COMMANDS`), `:name` to an emoji (`emoji::EMOJI`, GitHub names),
  else a nick, and Tab again gives the next match. A typed `:name:` becomes its emoji.
- From tjatt and Slack: a red "new messages" rule above the lines that came after the last
  visit of a buffer (the marks are in `$XDG_STATE_HOME/tjattui/marks.json`, saved at each
  change of buffer and at exit), three or more events in a row fold into
  one `⇄` row, and the `mentions` panel lists the highlights of all buffers.
- F7 opens the daily stats of the buffer (`src/daily.rs`): numbers, hours, a leaderboard, who
  talks when (a heatmap), awards (chatterbox, early bird, night owl, link dropper, curious,
  novelist), top words and the most mentioned nicks. Left and Right go to the other days. A day
  rule in the chat says the messages and people of its day.
- `[ui] app_name` and `app_icon` set the name and the icon of the header, default `tjattis`
  and `♥` with the theme `tjattis` (neon pink and cyan with hearts). F1 has rows to edit them.
  F8 picks a random theme. The cyberspace themes neonwire, ghostmesh, datahaven, koinull and
  synapse are in the F6 picker.
- The client saves only the `[ui]` keys that it changed, and it reads the file again on each
  tick when its time changes. So an edit by hand applies at once and is never overwritten.
- Minimal mode (F4) grew from design 2d of the Claude Design project "Tjattui UI Design Request":
  the nick right aligned once per run of the same nick, a `▎` rail in the nick color (dimmer on
  the next rows), and the time at the right edge when it changes. The full layout keeps the time
  and prefix gutter. Both tint your own lines and mentions, show joins and parts as `→` and `←`,
  draw a day rule between days, and draw link cards as a tinted block with a bar.
- Themes live in `theme.rs`: the `[theme]` table is the theme `nixos`, then built-in themes
  (catppuccin, sakura and bubblegum in pink, tokyo-night, rose-pine, gruvbox, nord, dracula,
  grafana). F6 opens a picker with a live preview, and Enter saves `[ui] theme`. The UI takes its
  text colors from `dim`, `soft`, `line` and the tints, which `finish()` mixes from `fg`, `bg` and
  the accents, so dark `subtle` and `muted` tokens stay readable. A theme without `nicks` gives
  each nick a hue from its hash. A nick color moves toward `bright` until its contrast on `bg`
  is 4.5 (WCAG). A `/me` line has a `*`, text between the nick color and `fg`, and a faint tint
  of the nick color.
- A click on a nick, in the chat or the nick list, opens the page of the nick in place of the
  chat, as the profile of tjatt: an identicon (`preview::identicon`, cached in `App::avatars`),
  the rank, badges, 8 number tiles and a week by hour heatmap at the top (facts in
  `src/profile.rs`); from 120 x 34 a band with talks with, top words and buffers; then its
  messages, links and images (side by side from 120 columns, else tabs). `l` shows its links in the sidebar, `m`
  puts the nick in the input, Esc goes back.
- Each thumbnail has a small copy (`Mini`) with its own protocol and the cells that it fills:
  a square tile for the images grid (`preview::tile`, the middle of the image zoomed to fill
  it, no labels; the tiles touch and a 3 px gap in the color of bg is in the pixels). `[ui]
  grid_cols` (default 3) sets the tiles in a row of the images panel; the gallery and the
  profile use the same tile width. 14 x 3 for cards. An image at the top or the
  bottom edge of the chat shows its visible part (`Resize::Crop`). Cards in the chat and in the links panel show it
  at the left of their text, so a card is 3 rows. Only a video file has a big slot under its
  card.
- Check the look without a window: run the client in tmux, `capture-pane -e`, then charm-freeze
  to SVG with `-b` set to the theme bg, and `rsvg-convert` to PNG. freeze drops the color of
  bold text that follows a color code, so faint bold text in the PNG is not a bug.
- Minimal mode with the sidebar is the default (`minimal = true`). The sidebar gets narrower
  to fit, down to 28 columns, before it hides. F2 with no panels left (all closed with `×`)
  brings back the default panels.
- The layout is responsive. Below 90 columns or 16 rows the client is minimal, also with
  `minimal = false`. The sidebar shows when the chat keeps 50 columns (70 in minimal mode). A
  thumbnail in the images grid has the size of the chat thumbnail, so the protocol is not
  resized again.
- C-o puts hint labels on the menu button, the links and the images on the screen. A click does
  the same. An image opens a lightbox (Left and Right for the other images of the buffer) from a
  copy of at most 1024 px, kept in the cache. A link of a video site (YouTube and the others of
  `is_video_site`) keeps its thumbnail and opens in mpv, with xdg-open as the fallback. A video
  file plays in its slot, the second time full screen (M-v); Space pauses with SIGSTOP, `m`
  opens mpv with sound, Esc stops it. The
  menu (F10 or the `≡` button) has a letter for each item.
- A click on a nick, or M-u, shows only the links of that nick. Esc shows all again.
- The picker probes kitty for shared memory transmission (ratatui-image 12).
- `[ui] ignored_nicks` drops the lines of those nicks in the model, so they do not count as unread.
  On `elf` it holds `dubotnik`, the channel bot that posted link titles.
- Mouse capture is on for clicks and the wheel. A drag in the chat, on no link, image or nick,
  selects text like a terminal and copies it with OSC 52 when the button goes up (the client
  keeps the last drawn screen for this). Shift-drag still gives the selection of foot.
- `reqwest` uses `rustls-no-provider`, and `main` installs the ring provider. This keeps
  aws-lc-rs and its C build out of the package.

## Where it runs

- Only on `elf`. The NixOS repo installs it in `modules/elf/tjattui.nix`, as a niri scratchpad
  on Mod+I in a foot window with the app-id `tjattui`. foot gives it 14 x 10 pixels of padding
  (`footclient -o pad=14x10`, NixOS repo commit 03adbc9), as the client can pad only in cells. foot shows images with sixel.
- Develop locally. Do not update the NixOS input during development. Mod+I starts
  `target/release/tjattui` of this checkout when it is there (NixOS repo commit 19deda7), else
  the package of the flake input. So after `nix develop -c cargo build --release`, close the
  window and press Mod+I to run the new build.
- WeeChat on fraktal loads 4096 lines of each log into a new buffer (`logger.look.backlog`). The
  NixOS repo has it in `modules/server/weechat.nix`, and it was set live through the relay.
- The relay is WeeChat on `fraktal`, behind Caddy at `wss://weechat.ganska.lat/weechat`
  (`modules/server/weechat-relay.nix` in the NixOS repo).
- `~/.config/tjattui/config.toml` on `elf` is written by hand. Nix does not make it.
- The repo is the private `kalasbralla/tjattui`. To update `elf`, push, then run
  `sudo nix flake update tjattui` in the NixOS repo.

## Test live

Run the client in tmux on its own socket (`tmux -L tjt`) and read the screen with
`capture-pane`. Set `XDG_CONFIG_HOME` to a copy of the config, because the settings page writes to
the file.
