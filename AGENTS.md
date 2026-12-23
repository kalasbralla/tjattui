# AGENTS.md

This file is the guide for coding agents that work on tjattui. It is also the design record
of the project. Read it before you change a file.

tjattui is a ratatui terminal client for the WeeChat relay protocol, written in Rust. It is
one binary for one user. It is not a service. It runs on Linux.

This file is the place where the knowledge of the project stays. Keep it correct: when you
change a decision, change its line here in the same commit.

## Start here

| You want to | Do this |
| --- | --- |
| Get the toolchain | `nix develop`, or install a stable Rust and a C compiler |
| Run the unit tests | `nix develop -c cargo test` |
| Run the client against a made-up chat | `scripts/demo.sh`, then the command that it prints |
| See the screen without a window | [Test live in tmux](#test-live-in-tmux) |
| Know if a change is done | [Checks](#checks) |
| Find the code of a feature | [Shape](#shape), then grep for the name in [Decisions](#decisions) |

## Set up

With Nix (recommended):

```sh
nix develop          # a shell with cargo, rustc, clippy, rustfmt and rust-analyzer
```

`.envrc` has `use flake`, so direnv loads the same shell. To run one command, put
`nix develop -c` before it, for example `nix develop -c cargo test`.

Without Nix: install Rust 1.90 or newer and a C compiler. Then use the
`cargo` commands of this file without `nix develop -c`. The scripts in `scripts/` get their
tools with `nix shell`, so they need Nix.

## Commands

- `nix develop -c cargo test` runs the unit tests. With Nix, cargo is only in the dev shell.
- `nix develop -c cargo fmt` formats the Rust code.
- `nix develop -c cargo build --release` makes `target/release/tjattui`.
- `nix build` builds `package.nix`. `buildRustPackage` runs `cargo test` in the build.
- `nix run` starts the client with `~/.config/tjattui/config.toml`. Without a config, it runs
  the setup first.
- `nix run .#demo` starts the client against the made-up chat of `scripts/demo.sh`, with its own folders for
  the config, the state and the cache. It is for a first look.
- `nix flake check` runs each check. See [Checks](#checks).
- `nix develop -c cargo audit` looks for crates with known vulnerabilities.
- `nix fmt` formats the Nix files with nixfmt.
- `scripts/demo.sh` starts a WeeChat with a made-up chat and a relay. See
  [Test live in tmux](#test-live-in-tmux).
- `scripts/screens.sh` makes the pictures in `docs/screens`. See
  [Make the pictures](#make-the-pictures).

## Checks

A change is done when `nix flake check` passes. CI (`.github/workflows/ci.yml`) runs the same
command on x86_64 and aarch64. Its checks are in `flake.nix`: `package` (with the unit tests),
`clippy`, `format` (rustfmt, nixfmt, shellcheck), `e2e` and `home-module`.

While you work, these are faster:

```sh
nix develop -c cargo fmt
nix develop -c cargo clippy --all-targets -- -D warnings
nix develop -c cargo test
nix build .#checks.x86_64-linux.e2e -L     # only the end to end test
```

CI also installs from source with the `rust-version` of `Cargo.toml`, and runs `cargo audit`.

A flake build uses only the files that git tracks. Run `git add` on a new file before
`nix build`, `nix run` or `nix flake check`. The package source is a file set in
`package.nix` (`Cargo.toml`, `Cargo.lock`, `config.example.toml`, `src`). Add a new file to it
if the build or a test reads the file.

## Test live in tmux

Do not test against a real relay. `scripts/demo.sh` gives you a private one:

- It starts `weechat-headless` in a temp folder, with the made-up chat of `scripts/seed.py`.
- The relay listens on `127.0.0.1:9411`. `TJT_DEMO_PORT` sets a different port.
- The password is `demo`.
- It prints the command that connects tjattui to it.
- Ctrl-C (or a kill of the script) stops WeeChat and deletes the temp folder.

Run the client in tmux on a socket of its own, and read the screen with `capture-pane`:

```sh
scripts/demo.sh &                       # prints the connect command when the relay is up
nix develop -c cargo build --release

export XDG_CONFIG_HOME=$(mktemp -d) XDG_STATE_HOME=$(mktemp -d)
tmux -L tjt new-session -d -x 160 -y 48 \
  "TJATTUI_URL=tcp://127.0.0.1:9411 TJATTUI_PASSWORD=demo target/release/tjattui"

tmux -L tjt capture-pane -p             # the screen as text, -e keeps the colors
tmux -L tjt send-keys F7                # press a key, then capture again
tmux -L tjt send-keys C-c               # exit
tmux -L tjt kill-server
kill %1                                 # stop the demo relay, or kill its process id
```

- Set `XDG_CONFIG_HOME` to an empty folder or to a copy of a config. The F1 settings page
  writes to the file, so do not use the real config of the user.
- With `TJATTUI_URL` and `TJATTUI_PASSWORD` set, the client does not ask for the setup.
- tmux has no sixel, so the images show as halfblocks there. For real images, make the
  pictures.
- To test the setup, run `tjattui setup` and pipe the answers in: an address line, then a
  password line. The setup reads stdin. No more lines is a no to the triggers.
- The demo chat has links. The client downloads their previews from the internet.
- To send a private message to the client, write to the FIFO of the demo WeeChat:
  `echo 'core.weechat */demo_pm zed hi' > /tmp/tmp.*/weechat_fifo_*`. A new nick opens a new
  private buffer.

## Make the pictures

`scripts/screens.sh` makes `docs/screens/*.png` and `docs/screens/demo.gif` again. It builds
the release binary, starts `scripts/demo.sh`, and runs tjattui in foot (sixel images) in a
headless sway. No window opens. `wtype` sends the keys, `vncdo` clicks and `grim` takes the
pictures. It needs the fonts JetBrainsMono Nerd Font and an emoji font on the machine, and it
can take some minutes.

Run it by hand after a change that you can see. Look at each picture before you commit it.

## Rules

- **No secrets.** Do not put a password, a token, a real host name or a real nick in a file,
  a test, a commit message or an issue. The tests and `scripts/seed.py` use made-up names.
- **The password is never in `config.toml`.** It comes from `password_command` or from
  `TJATTUI_PASSWORD`. The setup writes it to the file `password` (mode 600) next to the
  config. Do not print a relay password, also not in a log or in the output of a test.
- **Keep the tests passing.** The unit tests are in a `#[cfg(test)]` module in the source
  file that they test. Add a test for new logic that has no screen (protocol, model, config,
  setup, text layout).
- **Keep `nix flake check` green.** clippy runs with `-D warnings`. Do not turn a lint off to
  pass.
- **Simple code.** Use the simplest solution that works. No abstraction for one use. Few
  comments, at most 2 lines, with a link to the source when a spec is the reason.
- **Keep the design record.** A new decision gets a line in [Decisions](#decisions). A
  change that a user sees gets a line in `CHANGELOG.md` under `[Unreleased]`, and the README,
  `docs/features.md`, `docs/relay.md` and `docs/troubleshooting.md` must stay correct
  (keys, config keys, error texts).
- **Do not change the name of a `[ui]` key** without a reason. The config has
  `deny_unknown_fields`, so an old key in a config of a user stops the start.
- **Commit style.** A short subject in the imperative that says what changed, for example
  `Add search with jump` or `Fix panics in small windows`. Put the reason in the body when
  it is not clear from the subject. One logical change in a commit.
- **Prose.** Write documentation, comments and commit messages in short, simple sentences
  (ASD-STE100 Simplified Technical English). Use plain hyphens and straight quotes.

## Shape

| File | Content |
| --- | --- |
| `src/main.rs` | The event loop: terminal keys, relay events and a 1 s tick. |
| `src/relay.rs` | Connects over `tcp://`, `tls://`, `ws://` or `wss://`, does the handshake and the sync. It connects again 5 s after a disconnect. |
| `src/tls.rs` | The check of the certificate of the relay, and its fingerprint. |
| `src/proto.rs` | Decodes the WeeChat binary messages and their color codes (`parse_colors`). |
| `src/model.rs` | The buffers, lines and nicks. |
| `src/app/` | The state (`App`) and what changes it. `mod.rs` has the state, the relay events and the buffers, `keys.rs` the keys, `mouse.rs` the mouse, `input.rs` the input line and the replies, `options.rs` the `[ui]` options and the F1 page, `media.rs` links, images and videos, `tests.rs` the tests with no screen. Each file has `use super::*`. |
| `src/term.rs` | What the client asks of the terminal and the desktop: the clipboard, notifications, the pointer, `xdg-open`. |
| `src/ui/` | Draws the screen. `mod.rs` has `draw`, the keys, the nick colors, the effects and the tests of single functions. `screen_tests.rs` draws the whole screen into a buffer. `chat.rs` the chat and what is between its messages, `message.rs` the text of one message in the three styles, `chrome.rs` the layout, header, channel list, input and footer, `sidebar.rs` the panels, `popups.rs` the popups, `pages.rs` the profile and daily pages, `widgets.rs` the small parts (panel, popup box, chip, tab, and `fg`, `bold` and `dim` for a colored text). Each file has `use super::*`. |
| `src/theme.rs` | The colors and the built-in themes. |
| `src/icons.rs` | The icons: Nerd Font glyphs or plain glyphs. |
| `src/config.rs` | Reads the config and writes the `[ui]` table back. |
| `src/setup.rs` | `tjattui setup`: it asks for the relay address and password, tests them with `relay::check` and writes the config and the `password` file (mode 600). It also runs at start when there is no config and stdin is a terminal. |
| `src/settings.rs` | The sections and rows of the F1 page. `App::settings_act` changes a value, `draw_settings` in ui/popups.rs draws them. |
| `src/preview/` | The previews of links. `mod.rs` has the types and the cache in memory, `disk.rs` the cache on the disk, `fetch.rs` the downloads and the check of the addresses, `card.rs` reads the og tags, oEmbed and yt-dlp, `pixels.rs` makes the thumbnails, tiles and avatars. |
| `src/video.rs` | Plays a video muted in its chat slot: yt-dlp for the stream of a site, ffmpeg for raw frames. `package.nix` puts ffmpeg and yt-dlp on the PATH. mpv comes from the user. |
| `src/emoji.rs` | The emoji shortcodes and the commands for Tab. |
| `src/react.rs` | The reactions: the triggers in WeeChat, their lines, the typing notices, and lines of the form `<nick>: <emoji>`. |
| `src/daily.rs` | The numbers of the daily stats page. |
| `src/profile.rs` | The numbers of the profile page of a nick. |
| `scripts/demo.sh` | A WeeChat with a made-up chat and a relay on `127.0.0.1`, for tests and for the pictures. |
| `scripts/seed.py` | The made-up chat. It is a WeeChat Python script. |
| `scripts/screens.sh` | Makes the README pictures and the demo in `docs/screens`. |
| `scripts/release-notes.sh` | Prints the changelog section of a tag. `release.yml` uses it. |
| `tests/e2e.sh` | The end to end test: ngircd, Ergo (IRCv3), a headless WeeChat and the client in tmux. A new flow of the relay gets a `see` line here. |
| `nix/home-module.nix` | The home-manager module `programs.tjattui`. |
| `docs/ircv3.md` | What WeeChat gives of IRCv3, and how tjattui uses it. |
| `config.example.toml` | All config keys with their defaults. The setup starts a new config from it, and a test reads it. |
| `package.nix`, `flake.nix` | The Nix package, the dev shell and the checks. |

In this file, `C-k` is Ctrl-K and `M-g` is Alt-G.

## Decisions

Each line is a decision that was made on purpose. Do not undo one as a side effect. If you
must change one, change its line too.

### Config, relay and security

- The config is `$XDG_CONFIG_HOME/tjattui/config.toml`. `TJATTUI_URL` and `TJATTUI_PASSWORD`
  override it. The password comes from `password_command`, never from the config file; `tjattui setup`
  keeps it in a separate file.
- The handshake offers all password hash algorithms of WeeChat, and the relay takes the strongest
  (`password_hash` in relay.rs). `plain` stays in the offer for a relay that allows only that. The
  salt goes into the hash as bytes, not as hex digits.
- `tls://` and `wss://` use the same check (`Tls` in tls.rs): a known authority (webpki-roots) and
  the correct name, or the fingerprint of `tls_fingerprint`. With a fingerprint nothing else is
  good. Only the setup can accept a certificate, after a yes, and the password goes out only
  after the check. There is no option to turn the check off. The setup warns when more is wrong
  than an unknown signer (`Untrusted::problem`), as a wrong name or an old date.
- The fingerprint is only for the `url` of the file, not for `TJATTUI_URL`. The client reads both at
  its start, so it must start again after a new setup.
- WeeChat with TLS closes a plain connection and gives no reason, and one without TLS lets a TLS
  client wait. So both errors name the other scheme, and the setup offers `tls://` after the first.
- The sync asks for `first_line(*)` of each buffer (`relay::lines`), so the client gets each line
  that WeeChat keeps in memory (`weechat.history.max_buffer_lines_number`). One request for each
  buffer, after the answer to `BUFFERS`, because all lines together can be larger than
  `MAX_FRAME`. The answer replaces the lines that came before it. Older lines are
  only in the logs of WeeChat, which the relay cannot read. The relay messages use zlib.
- The `[theme]` keys are 12 color tokens, so Nix can pass an attrset directly.
- Each new `[ui]` key gets a row in `settings::rows`, with a help text of at most two rows. Only
  `panel_sizes` has none: a drag sets it. Each change goes through `App::change`, which also
  makes the thumbnails again or asks for the lines again (`follow_ui`).
- `notify`, `previews` and `effects` are main switches. The finer keys (`notify_private`,
  `notify_mentions`, `preview_videos`, `mention_glow`) work only while the main one is on.
- The footer shows the version of tjattui, and the F1 page the one of WeeChat.
- The F1 settings page writes `[ui]` with `toml_edit` and keeps the comments of the file. If the
  file is read-only (from the Nix store), a change lasts until exit.
- The client saves only the `[ui]` keys that it changed, and it reads the file again on each
  tick when its time changes. So an edit by hand applies at once and is never overwritten.
- `[ui] ignored_nicks` drops the lines of those nicks in the model, so they do not count as unread. A
  name also matches with marks after it (`bot_`), and `*` is any text (`ignores` in model.rs).
- `reqwest` uses `rustls-no-provider`, and `main` installs the ring provider. This keeps
  aws-lc-rs and its C build out of the package. rustls 0.23.48 deprecates the ring provider,
  because ring has no post-quantum key exchange, and it has no ring replacement. So
  `tls::provider` has `#[allow(deprecated)]`, and is the only place that names it. The install commands use `--locked`, so a user gets the tested
  `Cargo.lock`.
- The previews stay on the disk between two starts (`src/preview/disk.rs`), in
  `$XDG_CACHE_HOME/tjattui/previews` (mode 700), one file for each link, named by its SHA-256. A
  start deletes those older than 30 days, and the oldest over 500 MB. A card whose picture did
  not load, and a link with no preview, are not kept, so they load again.
- The arguments are `setup`, `-h`/`--help` and `-V`/`--version` (`HELP` in main.rs). Each other
  argument gives the usage line and exit code 2, so a typo never starts the TUI.
- After a failed try, the setup offers the address of that try as the next default.
- The setup (`src/setup.rs`) looks for a WeeChat on the same machine: `local_relay` reads
  `$XDG_CONFIG_HOME/weechat/relay.conf`, then `~/.weechat/relay.conf`, and takes
  the first `weechat` relay of the `[port]` section, one without TLS if there is one
  (`relay_address`). A `unix` relay and the `api` protocol are left out. Its address on `127.0.0.1`
  is then the default.
- A connection error names its cause. `proto::next_frame` sees an HTTP answer (the bytes
  `HTTP`, which gave "bad message length 1213486160" before) and a TLS record (RFC 8446 5.1),
  and `relay::login` has a timeout of 10 s for the connect, the handshake and the init. The
  setup prints the error after `failed:`, the header shows it after `down:`.
- `[ui] previews = false` (F1) stops all automatic downloads (`App::request_previews`), so the
  client connects only to the relay. It is on by default. A switch to off also stops the
  downloads that run (`App::fetches`).
- Links come from other people. So previews do not go to private, loopback, link-local or
  CGNAT addresses, also not after a redirect (`public` in preview/fetch.rs). An image is at most
  8 MiB, the client reads only the first 512 KiB of a page, and only 4 downloads run at the
  same time (`FETCHES`). ffmpeg and ffprobe look up names themselves, so they go through a small
  proxy on `127.0.0.1` with the same check (`media_proxy`). The relay decoder limits the size of a frame (`MAX_FRAME`).

### Build and release

- The project is for Linux, and Nix is the supported install. It must also compile with cargo
  alone, so CI has the job `source`. There are no binary downloads.
- `nix flake check` is the only gate, so a green check on a machine means a green check in CI.
  `cargo audit` is not in it, because it needs the network and its answer changes with time.
- The version is only in `Cargo.toml`. `package.nix` reads it. A tag `vX.Y.Z` makes the release.
- `rust-version` is the oldest Rust that the crates accept. Raise it when a crate needs it.
- The GitHub actions are pinned to a commit. Dependabot updates them and the crates each month.
- There is no NixOS module, because the client is for one user. The home-manager module writes
  `config.toml` only when `settings` is not empty, so `tjattui setup` stays possible.

### Shell and layout

- The shell is Slack-like: channel list with sections (F3), the chat with its composer, and a
  sidebar of `[ui] panels` (images grid, link cards, mentions, nicks, stats; F2). A panel has a
  `×` that hides it.
  The grips between the columns set `list_width` and `side_width`. A drag saves on release.
- The header has no channel chip. The topic is a rainbow of the nick palette of the theme (else
  its accents); a click opens a popup with the full topic and the history of changes (lines
  with the tag `irc_topic`, `Line::topic`). `e` or a click in it makes the topic an input
  field in the popup (`App::topic_edit`); Enter sends `/topic`, Esc stops editing.
- The header has tabs for the pages: chat, gallery, daily, and the nick of an open profile
  (`Target::View`, `App::go_view`). From 110 columns a tab shows its icon and name, from 70
  its icon only. A click on the stats panel or the stat row opens daily. On
  the daily page a nick of the leaderboard or of who talks when opens its profile; on a profile
  a nick of talks with opens that profile, and a buffer of buffers opens that buffer.
- The chat is always a box titled with the buffer, its members and its lines, also in minimal
  mode. A mention drops your nick at its start (`model::strip_me`, `Buffer::me` from the local
  variable `nick`): `me: hi` shows `hi`, in the chat and in the mentions panel. The mentions
  panel names the buffer only when it is not the open one. `[ui] mentions_here` (F1) makes it
  list only the mentions of the open buffer.
- A panel has a rounded box (`panel()`). The sidebar is one box with sections, as in the design: the first panel has the top, each next one starts with a `├─ title ─┤` joint, and
  only the end has a bottom. In the sidebar a drag on the name of a panel moves it, a drag on
  the rest of its title row moves the edge above it. That grip is hidden until it is dragged. The wheel over a panel
  scrolls it (`scroll_of`, `↑n` in its title). The links panel leaves out the images. M-g or the
  `▦` of the images panel opens the gallery page with all images.
- The channel name before the input is plain bold text in the color of the connection;
  `[ui] input_chip = true` (F1) puts it on a chip.
- The input grows to 6 rows for long text and scrolls with the cursor (`input_rows`,
  `input_height`). Where WeeChat will split the message (`split_points`: 512 bytes per IRC line
  less the prefix, with 80 bytes kept for the host, cut at a space), the next part starts on a
  new row with `✂` in another tone, and a chip says how many messages go out. The field has
  round ends.
- A message can have line breaks (IRCv3 `draft/multiline`). `Buffer::multiline` is `input_multiline` of
  WeeChat, asked at the sync and at each change of buffer, as no event tells it. Where it is off, WeeChat
  sends only the first line, so `submit` turns the breaks into spaces. A command never has a break.
  WeeChat makes a batch only from a text with breaks, so a long line still splits and keeps its `✂`.
- The handshake asks for `escape_commands`, and `one_line` in relay.rs escapes each command. So a line
  break in a text can never start a second relay command.
- WeeChat loses the `msgid` of a message with line breaks, as the server puts it on the `BATCH`. So such a
  message gets text replies and text reactions, and `echoes` does not look at it.
- Minimal mode with the sidebar is the default (`minimal = true`). The sidebar gets narrower
  to fit, down to 28 columns, before it hides. F2 with no panels left (all closed with `×`)
  brings back the default panels.
- The layout is responsive. Below 90 columns or 16 rows the client is minimal, also with
  `minimal = false`. The sidebar shows when the chat keeps 50 columns (70 in minimal mode). A
  thumbnail in the images grid has the size of the chat thumbnail, so the protocol is not
  resized again.
- Minimal mode has a row of air under the header, with a `▔` hairline in the color of the header,
  and an empty row above the input.
- Minimal mode (F4) grew from a design study:
  the nick right aligned once per run of the same nick, a `▎` rail in the nick color (dimmer on
  the next rows), and the time at the right edge when it changes. The full layout keeps the time
  and prefix gutter. Both tint your own lines and mentions, show joins and parts as `→` and `←`,
  draw a day rule between days, and draw link cards as a tinted block with a bar.
- `fix_emoji` in ui/mod.rs gives a cell with U+FE0F a forced width. Without it, ratatui-core 0.1.2
  prints a blank after the emoji (`buffer/diff.rs`) with no cursor move, and foot shifts the row.
- There are no badges (night owl and so on): they were noise. Minimal mode keeps an empty row
  under the input, so it does not touch the bottom edge.

### Messages

- The message style is `[ui] style`: `slack` (header row with an avatar chip, then the text,
  runs end after 10 minutes), `rail` or `classic`. F1 cycles it.
- The colors and attributes of a message are kept (`Line::paint`). The 16 colors of WeeChat go
  to colors of the theme (`ink()` in ui/message.rs), so bots fit the theme; extended colors stay 256
  colors. A link is drawn over its color.
- Own lines and mentions have no row background in any style (`tint` is only for `/me`). In the
  classic and rail styles a mention has its nick in the warning color and warm text.
- In the slack style a mention has no background (`mention_rows`): a `┃` bar in the warning
  color, warm text, and while it glows a shine sweeps over the text, from the clock at draw
  time so it follows the scroll.
- In the slack style your own message is soft pills (`bubble()`): each text row on a faint
  accent tint (12 %) with round Nerd Font ends, all rows of one width, no padding rows. The
  text stays in the column of the other messages. The nick of a mention is a pill that pulses
  for 6 s (`App::pulse`, `pulse_until`) after a new mention or a change of buffer; the loop
  draws at 30 fps only then. Your header rows have no band.
- A mention on screen breathes: a soft glow of 3 s up to 0.35 (`App::pulse`, `GLOW` for the
  classic and rail styles), drawn 10 times a second while `App::breathing` (about 2 % CPU). The
  6 s after a new mention pulse strongly with the shine.
- Replies use the IRCv3 tags `msgid` and `+draft/reply`, which WeeChat gives as line tags
  (`Line::id`, `Line::reply`). The client sends them with `/quote @+draft/reply=... PRIVMSG`
  (`answer` in app/input.rs). The text always starts with `nick: `, for the clients that do not show
  replies, and `chat_rows` hides it under the quote (`quote_row`). Without a `msgid`, or when the
  own messages have none (no `echo-message`, so WeeChat would not show the text), it is a normal
  message. `docs/ircv3.md` has the whole picture.
- A reply has both `+draft/reply` and `+reply`, as hackint lets only `+reply` through.
- WeeChat puts nearly each answer of the server in the buffer of the server, which minimal mode never
  shows. So `State::apply` also puts a copy in the open buffer (`is_answer` in model.rs): always for an
  error, an invite of you, a notice of a person or service, and for 10 s after a command each line of
  that server and of `core.weechat`. A copy has no number, is not unread, and is gone at the next sync.
- `secret_from` in app/input.rs finds a password in the input: the commands of the WeeChat trigger `cmd_pass`,
  `/set` of an option with `pass`, and the text to NickServ in its buffer. It is drawn as `*` and stays out
  of the history. WeeChat repeats the value in its answer to `/set`, so `is_answer` leaves out such a line.
- `/list` opens the buffer of WeeChat (kind `list`), and a click on a row joins (`App::join_from_list`).
  It keeps all rows, also over `MAX_LINES`. WeeChat 4.10.6 needs about 38 s of CPU for 40000 channels and the
  client 2 s, so the docs say `/list >100`.
- The text of the input belongs to its buffer. When the open buffer goes away, the text goes to
  the history, never to the next buffer. A paste never sends.
- Reactions follow the fallback grammar of tjatt (`src/react.rs`): a line `<nick>: <1 to 3
  emoji>` reacts on the newest message of that nick in the 10 minutes and 500 lines before it.
  The reaction line is hidden, and the message gets a row of chips (emoji and count, accent
  when one is yours).
- IRCv3 reactions (`+draft/react`, `+draft/unreact`) count in the same chips (`Buffer::reacts`), a
  nick once for each emoji. WeeChat drops `TAGMSG`, so two triggers (`react::ADD_TRIGGERS`) print
  them in the hidden buffers `core.tjattui` and `core.tjattui_typing`, whose lines are never text or
  unread (`State::apply`). The client adds the triggers only after a yes: in the setup, or in F1. A line
  with a prefix is dropped, as a tab in the data could forge one.
- Typing notices (`+typing`) have a trigger and a buffer of their own, which it clears before each
  line. In the buffer of the reactions they would push the reactions out. A notice ends after 6 s
  or with a message of the nick (`Buffer::typing`), and shows in the row above the input
  (`draw_typing`).
- `[ui] send_typing` is off, as it tells others when you write. WeeChat has an anti flood wait of 2 s for
  each server, so a notice can hold back the next message. So it goes out at most each 5 s, never for a
  command, and only in a buffer with a `msgid` (`App::tell_typing`).
- The away state of a nick is its color in the nick list of WeeChat (`weechat.color.nicklist_away`), as the
  relay has no other field for it, so it comes live. The account comes from the infolist `irc_nick`
  (`relay::account`), asked for one nick when it is hovered or its profile opens. WeeChat gives the same
  empty account for "not logged in" and "not known", so an empty one shows nothing.
- `App::react` sends `/quote @+draft/react=... TAGMSG` and shows it at once, so sending works without
  the triggers. There is no emoji popup: the reply bar has five emoji (`PICKS`), and a reply of only
  emoji is a reaction. A network that blocks the tags drops them with no error (Libera.Chat, December
  2026), so the client first asks WeeChat for `CLIENTTAGDENY` (`App::on_tagdeny`). There, and
  without a `msgid` or an echo, a click puts `nick: <emoji>` in the input, and a typed one goes out
  as text.
- From tjatt and Slack: a red "new messages" rule above the lines that came after the last
  visit of a buffer (the marks are in `$XDG_STATE_HOME/tjattui/marks.json`, saved at each
  change of buffer and at exit), three or more events in a row fold into
  one `⇄` row, and the `mentions` panel lists the highlights of all buffers.
- The unread counts of the channel list start from the same marks: the first sync counts the
  lines after the mark of each buffer (`State::apply`, `Buffer::count`). A buffer that
  was never open counts from the first start of the client (`FIRST_START` in the marks), so a
  private message of a new nick is not lost while the client is closed. The client does not read the hotlist of WeeChat, which follows the reads in
  WeeChat itself.
- Private messages are like Slack direct messages: in minimal mode, which has no channel list,
  the header has a chip with the newest unread sender, and a click or M-a opens it (`next_active`
  takes private buffers first). Each new private message or mention (`State::alerts`, only from
  `_buffer_line_added`, so not from the sync) gives a desktop notification with OSC 777
  (`notify` in term.rs, `[ui] notify`). Control codes are taken out of the text, which comes from
  others. The terminal decides when to show it: foot shows it only without focus.
- `/query`, `/join` and their aliases `/q` and `/j` also open the buffer in the client (`opens`
  and `App::follow` in app/input.rs), as WeeChat does. The buffer comes from the relay after the
  command, so the client waits for it for at most 15 s, and a change of buffer by hand stops
  the wait. `-noswitch` is respected. `d` on a profile page sends `/query`.
- A right click on a message copies its whole text with OSC 52 (`Chat::texts`, one entry for
  each screen row).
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
- A text is cut and wrapped by grapheme (`graphemes` in ui/widgets.rs), never by char: an emoji
  with U+FE0F is 2 cells, but its chars are 1 and 0. Another person can put it in a nick.
- Each nick of the open buffer has a color of its own (`Theme::assign`, in the `NICKS`
  thread local that `nick_color` reads; made again only when the nicks or the theme change, as
  it takes about 60 ms for 650 nicks; a nick that is still there keeps its color): a free entry of the palette, else a hue at the
  golden angle. Colors near `accent`, `accent2` and `warning` are left out, as the header, the
  footer and mentions use them; the topic rainbow uses only the accents.
- The look of a nick is part of the theme (`NickLook`: bold, pill, underline, brackets;
  `[theme] nick_look` for the theme of the config, which is pill by default). The slack header
  row uses it.

### Previews, images and video

- Inline previews: the 30 newest links of the open buffer and the links on the screen are
  downloaded automatically. A card is a Slack unfurl: site and facts (author, length, views,
  date), title, up to 3 rows of text, then the og:image as a thumbnail. Video sites (YouTube,
  Vimeo and more in `is_video_site`) get the card from `yt-dlp -j`, YouTube falls back to
  oEmbed. A `video/*` link gets its length from ffprobe and a poster frame from ffmpeg.
  `image/*` gives a thumbnail in the size of `[ui] image_size`: small 24 x 6 cells (160 px),
  medium 40 x 12 (320 px, the default) or large 64 x 20 (512 px). F1 changes it, and the
  thumbnails are made again from the 1024 px copy. Bigger sizes keep a small second protocol for
  the images grid. `[ui] hide_image_urls` (on by default) hides the link of an image preview in
  the message. A video poster is 48 columns and 12 rows. foot shows sixel, kitty its own protocol, other terminals halfblocks.
- Each thumbnail has a small copy (`Mini`) with its own protocol and the cells that it fills:
  a square tile for the images grid (`preview::tile`, the middle of the image zoomed to fill
  it, no labels; the tiles touch and a 3 px gap in the color of bg is in the pixels). `[ui]
  grid_cols` (default 3) sets the tiles in a row of the images panel; the gallery and the
  profile use the same tile width. 14 x 3 for cards. An image at the top or the
  bottom edge of the chat shows its visible part (`Resize::Crop`). Cards in the chat show it
  at the left of their text, so a card is 3 rows. The links panel shows it at the right, when 18
  columns stay for the text, so the text of all cards starts in one column (`link_card`): the
  title, then the site, who and when, then the facts if the title takes one row. Only a video file has a big slot under its
  card.
- Images have rounded corners in their pixels (`preview::round`, blended into the bg of the
  theme, or the card tint for card thumbnails): chat images, tiles, card thumbnails, avatars.
- C-o puts hint labels on the menu button, the links and the images on the screen. A click does
  the same. An image opens a lightbox (Left and Right for the other images of the buffer) from a
  copy of at most 1024 px, kept in the cache. A link of a video site (YouTube and the others of
  `is_video_site`) keeps its thumbnail and opens in mpv, with xdg-open as the fallback. A video
  file plays in its slot, the second time full screen (M-v); Space pauses with SIGSTOP, `m`
  opens mpv with sound, Esc stops it. The
  menu (F10 or the `≡` button) has a letter for each item.
- The picker probes kitty for shared memory transmission (ratatui-image 12).
- A sixel image would cover a popup, so `lift` blanks each image of the frame (`DRAWN`) that is
  under the popup or its shadow. Popups have a padding of 2 columns and 1 row.

### Pages, popups and navigation

- A popup floats (`lift`): the screen behind it goes dark (not for the theme picker, which is
  a live preview) and a ratatui `Shadow` with the `dimmed` effect falls to its lower right. A
  scrollbar shows at the right edge of the chat only while it is scrolled back.
- While the chat is scrolled back, the message at the bottom of the view keeps its place
  (`Anchor` in ui/chat.rs), also when joins fold, a reaction comes or a card loads below it. The
  anchor is never an event, because events fold.
- A click on a card of the links panel opens a popup like a search result (`draw_link_info`):
  the address as crumbs, the title, the facts, the text and the thumbnail, then the posts of the
  link with the replies of the next 15 minutes. A click on a post, `j` or `1`-`5` jumps to it
  in the chat; `o` opens the link and `y` copies it. A hint label still opens the link.
- A click on a nick, in the chat or the nick list, opens the page of the nick in place of the
  chat, as the profile of tjatt: an identicon (`preview::identicon`, cached in `App::avatars`),
  the rank, 8 number tiles and a week by hour heatmap at the top (facts in
  `src/profile.rs`); from 120 x 34 a band with talks with, top words and buffers; then its
  messages, links and images (side by side from 120 columns, else tabs). `l` shows its links in the sidebar, `m`
  puts the nick in the input, `d` opens a private conversation, Esc goes back.
- The messages of a profile are drawn by `chat_rows` from a buffer with only the lines of the
  nick, so they look like the chat log, with day rules.
- F7 opens the daily stats of the buffer (`src/daily.rs`): numbers, hours, a leaderboard, who
  talks when (a heatmap), top words and the most mentioned nicks. It has no awards (early bird,
  novelist and so on): like the badges, they were noise. Left and Right go to the other days. A day
  rule in the chat says the messages and people of its day.
- M-l, or Tab twice in C-f, searches the links of all buffers (`App::link_hits`) with
  `nucleo-matcher`, in the title, the address and the nick. Hits with less than half of the best
  score stay out, as letters far apart match nearly each long address. The titles come from the
  previews in memory and on the disk (`preview::kept_card`), else from the text of the message.
  Enter opens the popup of the link.
- C-f searches the lines of this buffer or, with Tab, of all buffers. Enter or a click jumps:
  the chat puts the line in the middle (`ChatOpts::jump`) and lights it up for 4 seconds.
- Esc and then a digit within 1 s, or M-1 to M-0, opens the buffer with that number of WeeChat
  (`App::select_number`). Merged buffers share a number and take turns. The digit is text after 1 s, as Esc
  also closes things. The header shows the numbers with activity (`act`). An event that moves numbers
  fetches all buffers again.
- C-k, or a click on the buffer name in the chat title or on the input prompt
  (`Target::Switcher`), opens a fuzzy switcher (`nucleo-matcher` in its literal mode,
  `App::switcher_hits`). Up and Down in the input recall the sent lines. Tab completes a command at
  the start (`emoji::COMMANDS`), `:name` to an emoji (`emoji::EMOJI`, GitHub names), else a nick,
  and Tab again gives the next match. A typed `:name:` becomes its emoji.
- A click on a nick, or M-u, shows only the links of that nick. Esc shows all again.

### Themes, icons and effects

- Themes live in `theme.rs`: the `[theme]` table is the theme `nixos`, then built-in themes
  (catppuccin, sakura and bubblegum in pink, tokyo-night, rose-pine, gruvbox, nord, dracula,
  grafana). F6 opens a picker with a live preview, and Enter saves `[ui] theme`. The UI takes its
  text colors from `dim`, `soft`, `line` and the tints, which `finish()` mixes from `fg`, `bg` and
  the accents, so dark `subtle` and `muted` tokens stay readable. A theme without `nicks` gives
  each nick a hue from its hash. A nick color moves toward `bright` until its contrast on `bg`
  is 4.5 (WCAG). A `/me` line has a `*`, text between the nick color and `fg`, and a faint tint
  of the nick color.
- `[ui] app_name` and `app_icon` set the name and the icon of the header, default `tjattis`
  and `♥` with the theme `tjattis` (neon pink and cyan with hearts). F1 has rows to edit them.
  F8 picks a random theme. The cyberspace themes neonwire, ghostmesh, datahaven, koinull and
  synapse are in the F6 picker.
- Icons come from `src/icons.rs`: Font Awesome glyphs of Nerd Fonts, or plain glyphs with
  `[ui] nerd_icons = false` (F1). Each theme has its own mark before a nick (`icons::nick`, a
  heart in tjattis), in the place of the old letter chip. Channels, servers, panel titles and
  link sites have icons.
- Chips and tabs are rounded: `chip()` and `tab()` put the Nerd Font half circles U+E0B6 and
  U+E0B4 at their ends, and `round_caps` gives each end the chip color in front and the color
  of the cell next to it behind. An active tab has the bg of the page; in minimal mode it runs
  into the row under it. The hover pill uses the same ends.
- Animations use tachyonfx (`effects()` in ui/mod.rs, `[ui] effects`, on by default): the header
  coalesces at start, a new line fades in, a popup and a toast sweep in, a new page or buffer
  fades in, F8 fades from the old theme. The loop draws at about 30 fps only while
  `app.fx.is_running()`.
- Each effect goes through `on_text`, which leaves out the cells of images. One cell of a sixel
  holds the whole image, and kitty has the image id in the text color.
- A frame is one synchronized update (mode 2026, in main.rs), so the terminal does not show a half
  image. The client asks for focus events (mode 1004) and rests the glow of mentions without focus.
- The client asks for the kitty keyboard protocol (only `DISAMBIGUATE_ESCAPE_CODES`). foot 1.28
  sends Alt-G as two writes without it, and crossterm then sometimes reads Escape and `g`.
- The list of awesome-ratatui was read in December 2026, from the descriptions only. The switcher
  got `nucleo-matcher` from it. Toasts, popups and the scrollbar stay our own. `ratatui-textarea`
  would add undo and a selection, but the split marks and the replies need our own input, which
  steps by grapheme (`edit_text` in app/input.rs).

### Mouse

- Mouse capture is on for clicks and the wheel. A drag in the chat, on no link, image or nick,
  selects text like a terminal and copies it with OSC 52 when the button goes up (the client
  keeps the last drawn screen for this). Shift-drag still gives the selection of foot.
- Hover: crossterm mouse capture sends motion (mode 1003). A nick under the mouse glows as a
  pill in its color with `▐ ▌` ends and lights up with a tachyonfx fade (`hover()` in ui/popups.rs).
  Over any target the pointer is a hand (OSC 22, `term::set_pointer`), reset at exit.
  A hovered nick also shows a small card under it (`hover_card`): mode, numbers, rank
  and its last message.

### Check the look

- Check the look without a window: `scripts/screens.sh` (foot in a headless sway, see
  [Make the pictures](#make-the-pictures)), or run the client in tmux against
  `scripts/demo.sh` and read the screen with `capture-pane -p`. tmux shows no sixel images.
