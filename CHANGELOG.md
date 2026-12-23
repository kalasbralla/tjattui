# Changelog

All notable changes to this project are in this file.

The format is [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- An ignored nick stays ignored when it gets marks at its end, as `somebot_` or `` somebot` ``. `*` in
  `ignored_nicks` is any text, as in `some*`.

## [0.6.0] - 2026-12-22

### Added

- `nix run github:kalasbralla/tjattui#demo` starts tjattui with a made-up chat, for a first look with no WeeChat
  and no IRC account.
- What the server says shows in the open buffer: the answer of a command such as `/whois`, errors,
  invites, and notices of NickServ and other services. Before, it was only in the buffer of the server.
- `/list` opens the channels of the network. A click joins one, a typed word filters them, and
  `s:users` sorts them.
- A bot has the word `bot` after its nick, on a network with the IRCv3 bot mode.
- `Tab` completes more commands, such as `/list`, `/ban`, `/quiet`, `/op` and `/notify`.
- `Esc` and then a number opens that buffer, as in WeeChat and irssi. The header lists the numbers of the
  buffers with new messages (`act 3 5`), and the channel list and `Ctrl-K` show the number of each.
- A table of what tjattui can do on each network, in `docs/features.md`.

### Changed

- `Alt-1` to `Alt-0` use the numbers of WeeChat, not the place in the list.
- A folded row of modes names the modes, such as `+o ann`.
- A reply also has the tag `+reply`, as some networks (hackint) let only that one through.
- The README is shorter, and `docs/ircv3.md` tells how tjattui uses IRCv3.
- Newer versions of 7 crates, such as rustls and tokio.

### Fixed

- A message with line breaks kept them only until its image preview loaded.
- A password that you type for NickServ, `/oper`, `/secure` or `/set` shows as `*`, and Up does not bring it
  back.

## [0.5.0] - 2026-12-22

### Added

- IRCv3 reactions. `Alt-R` and an emoji, a click in the reply bar or a click on a chip sends one, and
  a click on your own chip takes it back. To see the reactions of others, WeeChat needs two
  triggers: `tjattui setup` asks for them, and F1 has the row `reactions and typing of others`.
  A network that blocks reactions, such as Libera.Chat, gets the text `nick: 👍`.
- IRCv3 typing notices. The row above the input shows who types. `send_typing`, off by default, tells
  others when you type.
- The card and the profile of a nick show its account and if it is away, and the nick list shows a nick
  that is away in gray. This needs a network with IRCv3, and nothing new in WeeChat.
- Messages with line breaks, on a network with IRCv3 `draft/multiline`. `Alt-Enter` or `Shift-Enter`
  makes a line break, and a paste keeps its lines. It goes out as one message.
- `Alt-L`, or `Tab` in the `Ctrl-F` search, finds a link of any buffer from a few letters of its
  title, its address or the nick.
- The previews of links stay on the disk, so a start shows them at once and does not download them
  again. They are in `~/.cache/tjattui/previews` for at most 30 days.

### Changed

- The cards of the links panel start in one column, with the title first and the picture at the
  right. A narrow panel leaves the picture out and always shows the age.
- The `Ctrl-K` switcher ranks the names better, shows the letters that match, finds `malmö` with
  `malmo`, and takes more than one word in any order.

### Fixed

- A message with line breaks showed its lines glued together.
- A link card with only a title leaves no empty row in the links panel.
- An `Alt` key sometimes typed its letter into the input. This is fixed in terminals with the kitty
  keyboard protocol, such as foot and kitty.

## [0.4.0] - 2026-12-22

### Added

- `tls://` addresses, for a relay that WeeChat encrypts itself (`/relay add tls.weechat 9001`). No
  proxy is necessary.
- A self-signed certificate works, with `tls://` and `wss://`. The setup shows its fingerprint and
  asks. After a yes, `tls_fingerprint` in the config holds it, and no other certificate is good.
- The setup finds a relay with TLS of a WeeChat on the same machine.
- The `F1` page has sections: layout, sidebar, messages, previews, alerts, look, buffers and
  ignored nicks. New on the page are the theme, the widths, the space between speakers, the
  images in a row, the order of the panels and the ignored nicks. `Left` and `Right` change a
  value, the mouse works, and each row has a help text.
- Finer switches in `[ui]`: `notify_private` and `notify_mentions`, `preview_videos`, and
  `mention_glow`. All are on by default.

### Changed

- An error for a `tcp://` address of a relay with TLS names the fix, and the setup then offers the
  `tls://` address.
- The right corner of the footer shows the version of tjattui. The version of WeeChat is on the
  `F1` page.
- A change of the ignored nicks applies at once, also to the lines that are already there.
- The page and the chat fade in when you change them, and a notice sweeps in. `effects = false`
  turns this off too.
- A frame shows all at once in a terminal with synchronized updates, so images flicker less.
- A mention does not glow while the window has no focus, so a hidden window uses less CPU.
- `Ctrl-Left`, `Ctrl-Right`, `Alt-B` and `Alt-F` go over a word in the input, and `Alt-Backspace`
  deletes one.

### Fixed

- The search in all buffers lagged at each key with a long history.
- A message that was sent right after a reconnect was lost. Now it stays in the input.
- A lost connection, for example after the laptop slept, shows after 30 seconds, not 90.
- A mistake in a config that you edit while tjattui runs gives a message.
- A new topic that was sent right after a reconnect was lost. Now it stays in its field.
- An address without a port gives a clear error.
- `Ctrl-C` also exits while you edit a value on the `F1` page.
- The topic field knows `Ctrl-A`, `Ctrl-E` and `Ctrl-W`, as the input line does.
- The pointer no longer stays a hand where the tabs of a closed profile were.
- An animation over an image sent a sixel image again at each step, and hid the image in kitty.
- `Backspace`, `Delete` and the arrow keys take an emoji as one character in the input.

### Removed

- The code of the file transfer between clients. It was never turned on in a release.

### Security

- The password goes to the relay as a salted hash (PBKDF2 with SHA-512, or the strongest one that
  the relay allows). Before, it was plain text.

## [0.3.0] - 2026-12-22

### Added

- Replies. `Alt-R` answers the newest message, `Alt-R` again an older one, and a double click
  answers the message under the mouse. A reply shows the message that it answers, and a click on
  it jumps there. On a network with IRCv3 message tags the reply names the exact message
  (`+draft/reply`), so other modern clients show it too. On other networks it is `nick: text`.
- A reply to one of your messages is a mention, also without your nick in it.

### Changed

- The README is shorter. `docs/relay.md` has the ways to reach a relay, and
  `docs/troubleshooting.md` the errors.
- Notices, such as "copied the message", show in minimal mode too.

### Security

- ffmpeg and ffprobe reach only public addresses, also after a redirect. Before, a link to a
  video could make them open an address in your own network.

### Fixed

- When the other person in a private chat changes nick, the chat stays open. Before, tjattui went
  to a channel with your unsent text still in the input. When the open buffer closes, the text
  goes to the history, and `Up` brings it back.
- A paste with line breaks goes into the input as one line. Before, each line was sent at once.
- A WeeChat with much history (more than 64 MB) connects. The lines come buffer by buffer now, the
  open buffer first.
- The topic editor changes only the topic of its own channel, also when the text starts with
  `#`. An empty topic deletes it, and without a connection the text stays.
- The settings page does not crash when a buffer closes while the page is open.
- A closed buffer does not come back in the channel list, and the numbers of the others are right.
- The "new messages" line shows also in the first buffer after a start.
- An open popup takes all clicks and keys, also on the gallery and the profile pages.
- `Up` and then `Down` keeps the text that you did not send yet.
- An image that left the cache loads again when you go back to it.
- A video does not stop when ffmpeg writes many errors.
- Buffers such as `/fset` draw their rows in place, and a line that a script changes is updated.
- Mentions of nicks with signs, such as `ann_`, count for the right person.
- The daily page and large joins are fast in channels with thousands of nicks.
- A link in brackets loses the closing bracket.
- Copied text with wide characters has no extra spaces.
- A nick made of emoji does not stop the client, so another person cannot crash it. Two more
  crashes are gone: a window of 1 or 2 columns, and a search with some special letters.
- A line of emoji shows all of them, and the cursor is at the right place after an emoji.
- The channel list scrolls with the wheel and always shows the open buffer.
- After a reconnect, the chat stays where you scrolled to.
- `Enter` on a search hit that is a join or a part goes to it. The list of hits and the theme
  list scroll with the selection.
- The nick of a mention stays readable while it glows. Small text and yellow text have more
  contrast in light themes.
- A nick keeps its color when somebody joins.
- The links panel has labels for `Ctrl-O`. In the popup of a link, the keys `1` to `9` go to the
  post with that number.
- The keys in the footer do not run into the text at the right, and a long connection error does
  not cover the tabs. A long channel name leaves room for your text.
- The client is faster in a channel with thousands of links.
- A change on the `F1` page keeps the comment after the value, and `ui = { ... }` works.

## [0.2.1] - 2026-12-22

### Fixed

- A private message or a mention that comes while tjattui is closed counts as unread, also in a
  buffer that you never opened. Before, a message of a new nick was easy to miss.
- The scrolled back chat stays in place also when joins fold, a reaction comes or a link card
  loads.
- `Alt-A` opens the same private message that the header shows, the newest one.
- A buffer that is hidden in WeeChat gives no desktop notification.
- When you turn previews off, the downloads that run stop too.
- A right click on an open popup no longer copies the message behind it.

## [0.2.0] - 2026-12-21

### Added

- Private messages: in minimal mode the header shows a chip with the sender. A click on it or
  `Alt-A` opens the conversation. `Alt-A` now goes to private messages first.
- A desktop notification for each private message and mention (OSC 777). `[ui] notify` turns
  it off.
- A right click on a message copies the whole message.
- `[ui] previews = false` stops all previews, so tjattui connects only to your relay.
- A home-manager module: `programs.tjattui` with `settings` for `config.toml`.
- `nix flake check` runs clippy, the format checks and an end to end test against a real IRC
  server and WeeChat. CI runs it on x86_64 and aarch64, tests the install from source and looks
  for crates with known vulnerabilities.
- `Cargo.toml` names the oldest Rust that works, 1.90.
- `/demo_pm <nick> <text>` in the demo chat sends a private message, for tests.
- `/query <nick>` and `/join <channel>` open the buffer in tjattui, not only in WeeChat.
- `d` on the profile page of a nick opens a private conversation with that nick.
- The channel list shows the unread messages and mentions since your last visit at start,
  not only the ones that come while tjattui runs.

### Fixed

- The chat stays in place when new lines come while you are scrolled back.
- In the slack style, the time of a long server line no longer runs into its text.
- `--help` and `--version` print and exit. Before, they started the client, which panicked
  without a terminal. An unknown argument gives the usage line and exit code 2.
- After a failed try, `tjattui setup` offers the address of that try, so you do not type it
  again.
- The keys panel of `F1` is as wide as its longest row, so no description is cut.
- The `F1` label of minimal mode says what it shows: the chat and the sidebar.
- A row with an emoji such as ❤️ no longer moves one cell to the right when it is drawn again.
- The labels of `F1` fit their column, so the key after a label is in line with the others.
- The install commands use `--locked`. Without it, cargo took a newer rustls that gives a
  deprecation warning.

### Security

- Updated rustls-webpki, webpki-roots, webpki-root-certs, serde_json, url and rustix. The old
  versions have known vulnerabilities (RUSTSEC-2026-0381, 0382, 0383, 0486, 0592, 0649, 0650
  and 0659).

### Removed

- The awards panel of the daily stats page (`F7`).

## [0.1.0] - 2026-12-21

The first public release. tjattui is a terminal client for the WeeChat relay protocol.

### Added

#### Connection

- A client for the WeeChat relay protocol over `tcp://`, `ws://` and `wss://`, with zlib
  compression and plain password auth.
- `tjattui setup`. It asks for the relay address and the password, tests them, and saves
  `config.toml` and a `password` file (mode 600). It also runs at the first start, when there
  is no config.
- The setup accepts `host`, `host:port`, and `tcp://`, `ws://`, `wss://`, `http://` and
  `https://` addresses.
- The setup finds the relay of a WeeChat on the same machine. It reads the port from
  `relay.conf` and offers it as the default address.
- Connection errors that name the cause and the fix: an HTTP answer (a `tcp://` address that
  reaches a web server or a proxy), a relay with TLS, a handshake timeout, a wrong password, a
  relay without plain password auth, a relay with TOTP, and a refused connection.
- The sync gets each line that WeeChat keeps in memory.
- The client connects again 5 seconds after a disconnect. A ping each 30 seconds finds a dead
  connection. A message that you type while offline stays in the input.

#### Chat

- A Slack-like shell: a channel list with sections, the chat with its input, and a sidebar
  with the panels images, links, mentions, nicks and stats.
- Three message styles: `slack`, `rail` and `classic`.
- A minimal mode (`F4`) and a responsive layout for small windows.
- The colors and attributes of IRC messages.
- A "new messages" rule above the lines that came after your last visit. The marks stay
  between runs.
- Day rules with the messages and people of the day. Three or more events in a row fold into
  one row.
- Mentions with a bar, warm text and a soft glow. A mentions panel for all buffers or for the
  open buffer.
- Your own messages as soft pills in the slack style.
- Reactions in the fallback form `nick: 👍`, shown as chips under the message.
- A color of its own for each nick, with enough contrast on the background of the theme.
- A rainbow topic in the header. A click opens the full topic, its history and an editor.
- An input that grows to 6 rows and shows where IRC will split a long message.
- Tab completion of commands, `:emoji` names and nicks. Up and Down recall the sent lines.
- `[ui] hidden_buffers` and `[ui] ignored_nicks`.

#### Previews, images and video

- Link cards from the og tags of web pages.
- Image thumbnails in the chat, in three sizes (`[ui] image_size`).
- Video cards from yt-dlp for YouTube, Vimeo and other video sites, with oEmbed as the
  fallback for YouTube. A poster frame and the length for a video file, from ffmpeg and
  ffprobe.
- Images with sixel, the kitty graphics protocol or halfblocks. Images have rounded corners.
- An images grid in the sidebar, a gallery page (`Alt-G`) and a lightbox.
- Muted inline video with ffmpeg. mpv plays a video with sound.
- A popup for a link with its details and the discussion around it.
- Hint labels on links and images (`Ctrl-O`).
- A filter for the links of one nick (`Alt-U`).

#### Pages and navigation

- Daily stats of a buffer (`F7`): numbers, hours, a leaderboard, a heatmap of who talks when,
  awards, top words and the most mentioned nicks.
- A profile page for each nick: an identicon, the rank, number tiles, a week by hour heatmap,
  and its messages, links and images.
- A hover card for a nick.
- Page tabs in the header: chat, gallery, daily and an open profile.
- A fuzzy buffer switcher (`Ctrl-K`).
- Search in one buffer or in all buffers (`Ctrl-F`), with a jump to the line.
- A menu (`F10`).
- Mouse support: clicks, the wheel, a drag on the column edges, and a drag in the chat that
  selects and copies text (OSC 52).

#### Themes and look

- 17 built-in themes, a picker with a live preview (`F6`) and a random theme (`F8`).
- Your own colors in the `[theme]` table.
- Nerd Font icons, with plain glyphs as the fallback (`[ui] nerd_icons`).
- Short animations, which `[ui] effects` turns off.
- A name and an icon for the header (`[ui] app_name`, `[ui] app_icon`).

#### Configuration

- `config.toml` in `$XDG_CONFIG_HOME/tjattui`, and `config.example.toml` with all keys and
  their defaults.
- `password_command`, so the password is never in the config file.
- `TJATTUI_URL` and `TJATTUI_PASSWORD` override the config.
- A settings page (`F1`) that writes only the keys that it changes and keeps the comments of
  the file.
- The client reads the config again when the file changes.

#### Project

- A Nix flake with the package, a dev shell and the checks, for `x86_64-linux` and
  `aarch64-linux`. The package includes ffmpeg and yt-dlp.
- CI on each push and pull request: `cargo fmt --check`, clippy with `-D warnings` and
  `nix flake check`, which builds the package and runs the unit tests.
- `scripts/demo.sh`: a WeeChat sandbox with a made-up chat and a relay, for tests and for
  agents.
- `scripts/screens.sh`: makes the pictures and the animated demo of the README in a headless
  sway with foot.
- The README with pictures, an animated demo, the install steps and a troubleshooting table.
- `AGENTS.md` (the guide for coding agents and the design record), `CONTRIBUTING.md`,
  `SECURITY.md`, and templates for issues and pull requests.
- The MIT license.

### Fixed

- A `tcp://` address that reached a web server gave only `bad message length 1213486160`.
  The client now tells you that the server answered with HTTP, and what to do.
- The client stopped with a panic in very small windows.

### Security

- Previews do not go to private, loopback or link-local addresses, also not after a
  redirect.
- Downloads and image decodes have size limits. Only 4 previews load at the same time.
- ffmpeg and ffprobe accept only HTTP and known video formats.
- The relay decoder limits the frame size, the inflated size and the nesting depth.
- The config and the read marks are written atomically.

### Known limits

- Only Linux is tested.
- Only plain password auth. Use `wss://` behind a TLS proxy, or a private network.
- No TLS over `tcp://` and no TOTP.
- The file transfer between clients is in the code but turned off.

[Unreleased]: https://github.com/kalasbralla/tjattui/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/kalasbralla/tjattui/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/kalasbralla/tjattui/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/kalasbralla/tjattui/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/kalasbralla/tjattui/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/kalasbralla/tjattui/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/kalasbralla/tjattui/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/kalasbralla/tjattui/releases/tag/v0.1.0
