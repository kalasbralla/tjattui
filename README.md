<p align="center">
  <img src="docs/logo.svg" width="112" alt="tjattui logo">
</p>

<h1 align="center">tjattui</h1>

<p align="center">
  <b>Your IRC in the terminal, with link cards, images and themes.</b><br>
  A <a href="https://ratatui.rs">ratatui</a> client for the
  <a href="https://weechat.org">WeeChat</a> relay protocol.
</p>

<p align="center">
  <a href="https://github.com/kalasbralla/tjattui/actions/workflows/ci.yml"><img src="https://github.com/kalasbralla/tjattui/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-ff4fa3" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/built_with-Rust-e6832b?logo=rust&logoColor=white" alt="Built with Rust">
  <a href="#with-nix"><img src="https://img.shields.io/badge/nix-flake-5277c3?logo=nixos&logoColor=white" alt="Nix flake"></a>
  <img src="https://img.shields.io/badge/platform-linux-3ef0ff?logo=linux&logoColor=white" alt="Platform: Linux">
  <a href="#built-with-ai"><img src="https://img.shields.io/badge/code-100%25_written_by_AI-8a5cf6" alt="Code: 100% written by AI"></a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> |
  <a href="#features">Features</a> |
  <a href="#install">Install</a> |
  <a href="#connect-to-weechat">Connect</a> |
  <a href="#troubleshooting">Troubleshooting</a> |
  <a href="#configuration">Configuration</a> |
  <a href="#keys">Keys</a> |
  <a href="#how-it-is-built-and-tested">Pipeline</a> |
  <a href="#for-ai-agents">For AI agents</a> |
  <a href="#changelog">Changelog</a>
</p>

<p align="center">
  <img src="docs/screens/demo.gif" alt="tjattui: the chat, the theme picker, the buffer switcher, the daily stats and the gallery">
</p>

tjattui connects to the
[relay](https://weechat.org/files/doc/stable/weechat_relay_weechat.en.html) of a running
WeeChat. It shows your IRC in a Slack-like layout: a channel list, the chat with link cards and
images, and a sidebar with images, links, mentions, nicks and stats. WeeChat stays your IRC
client. Thus you stay connected when you close tjattui.

## Built with AI

**AI coding agents wrote 100% of this project.** This includes the code, the tests, the
scripts, the pictures and this documentation.

A human directs the work, tests each build in daily use and reviews each change. The human
does not write the code.

This has two results for you:

- The repo is made for agents. [AGENTS.md](AGENTS.md) has the commands, the shape of the code
  and the record of each design decision. Your agent can read it and start. See
  [For AI agents](#for-ai-agents).
- Read the code before you trust it. The [pipeline](#how-it-is-built-and-tested) checks the
  format, the lints and the unit tests on each change, and [SECURITY.md](SECURITY.md) tells
  you what the client does with links and passwords.

## Quick start

1. In WeeChat, make a relay with a password:

   ```
   /secure set relay <password>
   /set relay.network.password "${sec.data.relay}"
   /relay add weechat 9000
   ```

2. Install tjattui (see [Install](#install) for the details):

   ```sh
   cargo install --git https://github.com/kalasbralla/tjattui
   ```

   With Nix, you do not install it: `nix run github:kalasbralla/tjattui`.

3. Start it:

   ```sh
   tjattui
   ```

   The first time, tjattui asks for the relay address and the password. It tests them and
   saves them. Then the client starts.

If the connection fails, see [Troubleshooting](#troubleshooting).

## Features

| | |
| --- | --- |
| **Link previews.** Cards from the og tags of web pages, image thumbnails, and video cards from yt-dlp. Images show with sixel, the kitty protocol, or halfblocks. | **Themes.** 17 built-in themes with a live picker (`F6`), and your own colors in the config. Three message styles: slack, rail and classic. |
| ![The chat with link cards, images, reactions and the sidebar](docs/screens/chat.png) | ![The theme picker with a live preview](docs/screens/themes.png) |
| **Stats and profiles.** Daily stats of a channel (`F7`) with a leaderboard, a heatmap and the top words. A profile page for each nick. | **Gallery.** All images of a channel on one page (`Alt-G`). An image opens in a lightbox. |
| ![The daily stats of a channel](docs/screens/daily.png) | ![The gallery of all images](docs/screens/gallery.png) |

<p align="center">
  <img src="docs/screens/narrow.png" width="60%" alt="The minimal layout in a small window"><br>
  <b>Responsive.</b> A small window gets the minimal layout.
</p>

More:

- **Fast to move around.** A fuzzy buffer switcher (`Ctrl-K`), search in one or all buffers
  (`Ctrl-F`), hint labels for links and images (`Ctrl-O`), and the mouse.
- **Reactions** in the fallback form `nick: 👍`, shown as chips under the message.
- **Video.** Muted inline playback with ffmpeg, and mpv for sound.
- **Unread marks.** A "new messages" rule shows where you stopped. The marks stay between runs.
- **A calm chat.** Three or more joins and parts in a row fold into one row. An ignore list
  drops the lines of bots.
- **Input help.** `Tab` completes commands, `:emoji` names and nicks. A long message shows
  where IRC will split it.
- **Reconnect.** The client connects again 5 seconds after a disconnect.

The pictures show a made-up chat in a real terminal ([foot](https://codeberg.org/dnkl/foot),
with sixel images). `scripts/screens.sh` makes them. See
[How it is built and tested](#how-it-is-built-and-tested).

## Install

tjattui is made for Linux. It is not tested on macOS, but you can try to build it there.

### From source

You need a recent stable Rust (tested with 1.98, from [rustup](https://rustup.rs) or your
distribution) and a C compiler.

```sh
cargo install --git https://github.com/kalasbralla/tjattui
```

These tools are optional. When they are on the `PATH`, tjattui uses them:

| Tool | For |
| --- | --- |
| `ffmpeg`, `ffprobe` | video cards and inline video |
| `yt-dlp` | cards of YouTube, Vimeo and other video sites |
| `mpv` | video with sound |
| `xdg-open` | opening links |

### With Nix

Try it:

```sh
nix run github:kalasbralla/tjattui
```

To install it, add the flake as an input of your NixOS or home-manager config:

```nix
# flake.nix
inputs.tjattui.url = "github:kalasbralla/tjattui";

# a NixOS module
environment.systemPackages = [ inputs.tjattui.packages.${pkgs.stdenv.hostPlatform.system}.default ];

# or a home-manager module
home.packages = [ inputs.tjattui.packages.${pkgs.stdenv.hostPlatform.system}.default ];
```

The Nix package includes ffmpeg and yt-dlp. The flake has packages for `x86_64-linux` and
`aarch64-linux`.

### Terminal

For the best look, use a terminal with true color and a
[Nerd Font](https://www.nerdfonts.com). For sharp images, use a terminal with sixel (for
example foot or WezTerm) or the kitty graphics protocol (kitty). Other terminals show images
as halfblocks.

## Connect to WeeChat

### 1. Make the relay

Give these commands in WeeChat:

```
/secure set relay <password>
/set relay.network.password "${sec.data.relay}"
/relay add weechat 9000
```

The first command keeps the password in the secured data of WeeChat. The third command opens
a relay of the type `weechat` on port 9000. tjattui does not work with a relay of the type
`api` or `irc`.

### 2. Run the setup

Start `tjattui`. When there is no config file, it runs the setup first:

```
Relay address [tcp://127.0.0.1:9000]: chat.example.org:9000
Relay password:
Connecting to tcp://chat.example.org:9000 ... connected to WeeChat 4.10.6.
Saved ~/.config/tjattui/config.toml and ~/.config/tjattui/password.
```

The setup tests the address and the password before it saves them. If the test fails, it
tells you why and asks again.

If WeeChat is on the same machine, you only press Enter at the address. The setup reads the
port of the `weechat` relay from the `relay.conf` of WeeChat (`~/.config/weechat/relay.conf`
or `~/.weechat/relay.conf`) and offers it as the default address.

Run `tjattui setup` to change the address or the password later.

### Address forms

| You type | tjattui uses |
| --- | --- |
| `chat.example.org` | `tcp://chat.example.org:9000` |
| `chat.example.org:9001` | `tcp://chat.example.org:9001` |
| `tcp://...`, `ws://...`, `wss://...` | the same address |
| `http://...` | `ws://...` |
| `https://...` | `wss://...` |

Use `tcp://` for a relay port that you reach directly. Use `ws://` or `wss://` when a web
server or a proxy is in front of the relay.

### Encryption

tjattui sends the password as plain text (plain password auth).

- On a private network or over a VPN, a `tcp://` address is fine.
- Over the internet, put the relay behind a TLS proxy (for example Caddy or nginx) and use
  its `wss://` address. tjattui has no TLS over `tcp://`.
- The relay option `relay.network.password_hash_algo` must allow `plain`. The default `*`
  does.
- TOTP (`relay.network.totp_secret`) is not supported.

## Troubleshooting

The setup prints the error after `failed:`. The running client shows it in the header after
`down:`, and tries again each 5 seconds.

### Connection

| Message | Cause | Fix |
| --- | --- | --- |
| `the server answered with HTTP, not the weechat relay protocol` | A `tcp://` address reached a web server or a proxy. Or the relay is not of the type `weechat`. Older builds showed this as `bad message length 1213486160`, which is the bytes `HTTP` read as a number. | Use the `ws://` or `wss://` address of the proxy. Make the relay with `/relay add weechat <port>`, not `api`. |
| `the relay uses TLS: tjattui has no TLS over tcp://` | The relay was made with TLS (`/relay add tls.weechat ...`). | Put the relay behind a TLS proxy and use `wss://`. Or make a relay without `tls` on a private network. |
| `handshake timed out: is it a weechat relay?` | The port is open, but no WeeChat relay answers there in 10 seconds. | Give the port of a `weechat` relay. Look at `/relay listrelay` in WeeChat. |
| `relay closed the connection after init (wrong password?)` | The password is not correct. | Run `tjattui setup` and give the password of `relay.network.password`. |
| `relay does not accept plain password auth` | `relay.network.password_hash_algo` does not allow `plain`. | `/set relay.network.password_hash_algo "*"` in WeeChat. |
| `relay asks for TOTP, which tjattui does not support` | The relay has a TOTP secret. | `/unset relay.network.totp_secret` in WeeChat, or use a relay without TOTP. |
| `connect to tcp://...: Connection refused` | No program listens on this address and port. | Make sure that WeeChat runs and that `/relay listrelay` shows the port. Look at `relay.network.bind_address` and at your firewall. |
| `connect timed out` | The host did not answer in 10 seconds. | Make sure that the host name and the port are correct and that a firewall does not drop the connection. |
| `no relay url` or `no password` | The config has no `url` or no `password_command`. Or there is no config and tjattui did not start in a terminal. | Run `tjattui setup`, or set `TJATTUI_URL` and `TJATTUI_PASSWORD`. |
| `relay url must start with tcp://, ws:// or wss://` | `url` in the config has a different form. | Run `tjattui setup`, which changes `http://` and `https://` addresses for you. |

### Look

| Problem | Cause | Fix |
| --- | --- | --- |
| Images show as coarse blocks. | The terminal has no sixel and no kitty graphics protocol. | Use a terminal with one of them, for example foot, kitty or WezTerm. |
| Icons show as boxes or wrong signs. | The font of the terminal is not a Nerd Font. | Install a [Nerd Font](https://www.nerdfonts.com), or set `nerd_icons = false` in `[ui]` (also on the `F1` page). |
| Colors look flat or wrong. | The terminal has no true color. | Use a terminal with 24-bit color. |
| A change on the `F1` page is gone after a restart. | The config file is read-only, for example from the Nix store. | Set the key in the source of the file. |
| YouTube links have no card or do not play. | `yt-dlp` or `mpv` is not on the `PATH`. | Install the tools of the table in [Install](#from-source). |

If your problem is not here, open an
[issue](https://github.com/kalasbralla/tjattui/issues/new/choose). Do not put your relay
password in it.

## Configuration

The file is `$XDG_CONFIG_HOME/tjattui/config.toml` (default `~/.config/tjattui/config.toml`).
[config.example.toml](config.example.toml) has all keys with their defaults.

| Key | Meaning |
| --- | --- |
| `url` | Relay address. `TJATTUI_URL` overrides it. |
| `password_command` | Shell command that prints the relay password. `tjattui setup` sets it to read the file `password` next to the config (mode 600). `TJATTUI_PASSWORD` overrides it. |
| `[theme]` | Your own colors as 6 hex digits. It shows as the theme `nixos` in the picker. |
| `[ui]` | Layout, style and filters. The `F1` settings page writes this table. |

The password is never in `config.toml`. You can change `password_command` to the command of
your password manager, for example `pass show weechat-relay`.

The client reads the file again when it changes, so an edit by hand applies at once. The
settings page writes only the keys that it changes and keeps your comments. A file from the
Nix store is read-only: changes on the settings page then last until exit.

The last read line of each buffer is kept in `$XDG_STATE_HOME/tjattui/marks.json` (default
`~/.local/state/tjattui/marks.json`).

## Keys

`F1` in the client shows the settings and the keys. `F10` opens the menu.

<details>
<summary>The full table of keys</summary>

| Key | Action |
| --- | --- |
| `F1` | Settings |
| `F2` / `F3` / `F4` / `F5` | Sidebar / channel list / minimal mode / stat row |
| `F6` / `F8` | Theme picker / random theme |
| `F7` | Daily stats of the buffer, `Left` / `Right` for other days |
| `F10` | Menu |
| `Ctrl-K` | Buffer switcher |
| `Ctrl-F` | Search this buffer, `Tab` for all buffers |
| `Ctrl-N` / `Ctrl-P`, `Alt-Down` / `Alt-Up` | Next / previous buffer |
| `Alt-1` .. `Alt-0` | Buffer 1 to 10 |
| `Alt-A` | Next buffer with activity |
| `Alt-H` | Hide the current buffer |
| `Alt-G` | Gallery of all images |
| `Alt-U` | Show only the links of the nick typed before the cursor |
| `Ctrl-O` | Hint labels on links and images |
| `Alt-V` / `Alt-P` | Play the video full screen / pause it |
| `PgUp` / `PgDn`, mouse wheel | Scroll |
| `Up` / `Down` | Sent lines |
| `Tab` | Complete a command, `:emoji` or a nick |
| `Ctrl-A` / `Ctrl-E` | Start / end of the input |
| `Ctrl-U` / `Ctrl-W` | Delete to the start / delete a word |
| `Esc` | Close, stop a video, clear a filter |
| `Ctrl-C` or `/quit` | Exit |

</details>

The mouse works for most things: click a nick for its profile, the topic for its history, a card
for its details, an image for the lightbox. Drag the column edges to resize. Drag in the chat
to select and copy text (OSC 52). `Shift` and drag gives the selection of the terminal.

## Privacy

Previews are downloaded automatically for the newest links of the open buffer. This means that
the sites of links that others post see your IP address. Video sites are queried with yt-dlp.
Previews do not go to private, loopback or link-local addresses. [SECURITY.md](SECURITY.md)
has more.

## Configure with Nix

All settings are keys in `config.toml`, so Nix can make the file. A home-manager example:

```nix
xdg.configFile."tjattui/config.toml".source = (pkgs.formats.toml { }).generate "tjattui.toml" {
  url = "wss://weechat.example.org/weechat";
  password_command = "cat /run/secrets/weechat-relay";
  ui = {
    style = "classic";
    hidden_buffers = [ "core.weechat" ];
  };
};
```

## How it is built and tested

### Pipeline

Each push to `main` and each pull request runs [.github/workflows/ci.yml](.github/workflows/ci.yml):

| Step | Command | It checks |
| --- | --- | --- |
| Format | `nix develop -c cargo fmt --check` | The Rust code has the standard format. |
| Lint | `nix develop -c cargo clippy --all-targets -- -D warnings` | clippy has no warning. |
| Build and test | `nix flake check` | The Nix package builds. The build runs the unit tests (`cargo test`), so a test that fails stops it. |

Run the same three commands before you open a pull request.

### Scripts

| Script | It does |
| --- | --- |
| [scripts/demo.sh](scripts/demo.sh) | Starts a WeeChat sandbox with a made-up chat (`scripts/seed.py`) and a relay on `127.0.0.1:9411`. It prints the command that connects tjattui to it. `Ctrl-C` stops WeeChat and deletes its temp folder. |
| [scripts/screens.sh](scripts/screens.sh) | Makes the pictures and the demo of this README in `docs/screens`. It runs tjattui in foot in a headless sway against the sandbox, so no window opens. |

Both scripts get their tools with `nix shell`, so they need Nix.

```sh
nix develop -c cargo test      # the unit tests
nix build                      # the package, with the tests
scripts/demo.sh                # a relay with a made-up chat
scripts/screens.sh             # make the pictures again
```

A flake build uses only the files that git tracks. Run `git add` on a new file before
`nix build` or `nix run`.

## For AI agents

This repo is made for coding agents. Point your agent at it and let it read
[AGENTS.md](AGENTS.md) first. Most agent tools read this file by themselves.

| You need | Where |
| --- | --- |
| Setup, commands, rules, the shape of the code, each design decision | [AGENTS.md](AGENTS.md) |
| A relay to test against, with no account and no network | `scripts/demo.sh`, password `demo` |
| A way to see the screen without a window | Run the client in tmux and read it with `capture-pane`. AGENTS.md has the steps. |
| The checks that a change must pass | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `nix flake check` |
| The design documents | `docs/superpowers/specs` and `docs/superpowers/plans` |

A change by an agent is welcome as a pull request. [CONTRIBUTING.md](CONTRIBUTING.md) has
the rules, which are the same for humans and agents.

## Changelog

[CHANGELOG.md](CHANGELOG.md) has each change of each release, in the
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format.

| Version | Date | Highlights |
| --- | --- | --- |
| [0.1.0](CHANGELOG.md#010---2026-12-21) | 2026-12-21 | The first public release: the relay client with the setup and clear connection errors, link previews with images and video, the Slack-like shell, 17 themes, daily stats and profiles, the Nix flake, CI, and the demo sandbox for tests and agents. |

## Project

- [CHANGELOG.md](CHANGELOG.md): what changed in each release.
- [CONTRIBUTING.md](CONTRIBUTING.md): how to build, test and send a change.
- [SECURITY.md](SECURITY.md): how to report a security problem.
- [AGENTS.md](AGENTS.md): the guide for agents and the design record.

## License

[MIT](LICENSE)
