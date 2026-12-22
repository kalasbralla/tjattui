<p align="center">
  <img src="docs/logo.svg" width="112" alt="tjattui logo">
</p>

<h1 align="center">tjattui</h1>

<p align="center">
  <b>Your IRC in the terminal, with link cards, images and themes.</b><br>
  A <a href="https://ratatui.rs">ratatui</a> client for a running <a href="https://weechat.org">WeeChat</a>.
</p>

<p align="center">
  <a href="https://github.com/kalasbralla/tjattui/actions/workflows/ci.yml"><img src="https://github.com/kalasbralla/tjattui/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/kalasbralla/tjattui/releases/latest"><img src="https://img.shields.io/github/v/release/kalasbralla/tjattui?color=b36bff" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-ff4fa3" alt="License: MIT"></a>
  <img src="https://img.shields.io/badge/built_with-Rust-e6832b?logo=rust&logoColor=white" alt="Built with Rust">
  <a href="#install"><img src="https://img.shields.io/badge/nix-flake-5277c3?logo=nixos&logoColor=white" alt="Nix flake"></a>
  <img src="https://img.shields.io/badge/platform-linux-3ef0ff?logo=linux&logoColor=white" alt="Platform: Linux">
</p>

<p align="center">
  <img src="docs/screens/demo.gif" alt="tjattui: the chat, the theme picker, the buffer switcher, the daily stats and the gallery">
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> |
  <a href="docs/features.md">Features</a> |
  <a href="#install">Install</a> |
  <a href="#keys">Keys</a> |
  <a href="#configuration">Configuration</a> |
  <a href="docs/relay.md">Connect to a relay</a> |
  <a href="docs/troubleshooting.md">Troubleshooting</a> |
  <a href="CHANGELOG.md">Changelog</a>
</p>

WeeChat stays connected to IRC, on your machine or on a server. tjattui shows it: a chat with
pictures and link cards, a sidebar with images, links, mentions and nicks, and one key to jump
anywhere. Close tjattui when you like. You stay online, and your place in each channel is kept.

## Quick start

**1. In WeeChat**, make a relay with a password of your choice:

```
/secure set relay <password>
/set relay.network.password "${sec.data.relay}"
/relay add weechat 9000
```

**2. In your terminal**, start tjattui:

```sh
nix run github:kalasbralla/tjattui
```

**3. Give the address and the password.** tjattui asks for them once and tests them. When WeeChat
is on the same machine, press Enter at the address.

- No Nix? [Compile it from source](#from-source).
- WeeChat on a server? [Connect to a relay](docs/relay.md) shows the safe ways, such as TLS
  or an SSH tunnel.
- An error? [Troubleshooting](docs/troubleshooting.md) has each message and its fix.

## Features

| | |
| --- | --- |
| **Link cards and images.** Web pages, pictures and videos show in the chat, with sixel or kitty graphics, else with half blocks. | **17 themes.** A picker with a live preview (`F6`), or your own colors. Three message styles. |
| ![The chat with link cards, images, reactions and the sidebar](docs/screens/chat.png) | ![The theme picker with a live preview](docs/screens/themes.png) |
| **Stats and profiles.** Who talks when, the top words and a leaderboard for each day (`F7`). A click on a nick opens its profile. | **Gallery.** All images of a channel on one page (`Alt-G`). A click opens one in full size. |
| ![The daily stats of a channel](docs/screens/daily.png) | ![The gallery of all images](docs/screens/gallery.png) |
| **A page for each nick.** Its rank, its numbers, when it talks, who it talks with, and its messages, links and images. | **Settings with the mouse or the keys.** `F1` has nearly every option, with a help text for each. |
| ![The profile of a nick](docs/screens/profile.png) | ![The settings page](docs/screens/settings.png) |

[All features](docs/features.md) has the whole list, with the keys of each page.

**Never miss a message**
- A private message shows its sender in the header, and `Alt-A` opens it.
- Mentions and private messages give a desktop notification.
- A "new messages" line shows where you stopped, also after a restart.
- The unread counts include what came while tjattui was closed.

**Move fast**
- `Ctrl-K` jumps to a buffer from a few letters of its name. `Ctrl-F` searches one buffer or all.
- `Alt-L` finds a link that someone posted, from a few letters of its title, address or nick.
- `Ctrl-O` puts a letter on each link and image on the screen. Type it to open one.
- The mouse works everywhere: click, scroll, resize the columns, select text.

**Talk like today**
- `Alt-R` or a double click replies to a message. The reply shows what it answers.
- Replies use the IRCv3 message tags, so other modern clients show them too.
- See who is typing, on networks with IRCv3. Your own typing stays private until you turn it on.
- `Alt-Enter` makes a line break, and pasted code keeps its lines, on networks that take it.
- See who is away and which account a nick is logged in to, on its card and its profile.
- `/list` shows the channels of the network, and a click joins one. The answer of a command such as
  `/whois` shows where you are.
- `Tab` completes nicks, commands and `:emoji`. A long text shows where it will split.
- Videos play in the chat, or in mpv with sound.

**Read in peace**
- Joins and parts fold into one row, and an ignore list drops bots.
- Reactions show as chips under the message. `Alt-R` and an emoji sends one, with IRCv3 tags or as
  the text `nick: 👍`.
- The chat stays in place while you read old messages.

**Connect safely**
- `tls://` goes straight to WeeChat, also with a self-signed certificate that you accept once.
- The password goes out as a salted hash, and it is never in the config file.

<p align="center">
  <img src="docs/screens/narrow.png" width="60%" alt="The minimal layout in a small window"><br>
  A small window gets a small layout.
</p>

The pictures show a made-up chat in a real terminal, [foot](https://codeberg.org/dnkl/foot).

## Install

tjattui runs on Linux, on `x86_64` and `aarch64`. Nix is the supported way to install it.

### NixOS and home-manager

Add the flake as an input:

```nix
# flake.nix
inputs.tjattui = {
  url = "github:kalasbralla/tjattui";
  inputs.nixpkgs.follows = "nixpkgs";
};
```

With home-manager, use the module. It installs the package and writes `config.toml`:

```nix
imports = [ inputs.tjattui.homeModules.default ];

programs.tjattui = {
  enable = true;
  settings = {
    url = "wss://weechat.example.org/weechat";
    password_command = "cat /run/secrets/weechat-relay";
    ui.style = "classic";
  };
};
```

- `settings` takes each key of [config.example.toml](config.example.toml).
- The file is in the Nix store, which each user of the machine can read. Do not put a password
  in it. `password_command` reads the password from a different place.
- The file is read-only, so a change on the `F1` page lasts until exit.
- Leave `settings` out to use `tjattui setup` and a file that you can write.

Without home-manager, add the package to a NixOS module:

```nix
environment.systemPackages = [ inputs.tjattui.packages.${pkgs.stdenv.hostPlatform.system}.default ];
```

The Nix package includes ffmpeg and yt-dlp.

### From source

You need Rust 1.90 or newer and a C compiler.

```sh
cargo install --locked --git https://github.com/kalasbralla/tjattui
```

These tools are optional. When they are on the `PATH`, tjattui uses them:

| Tool | For |
| --- | --- |
| `ffmpeg`, `ffprobe` | video cards and inline video |
| `yt-dlp` | cards of YouTube, Vimeo and other video sites |
| `mpv` | video with sound |
| `xdg-open` | opening links |

### Terminal

| For | Use |
| --- | --- |
| Colors | a terminal with true color |
| Icons | a [Nerd Font](https://www.nerdfonts.com), or `nerd_icons = false` in `[ui]` |
| Sharp images | a terminal with sixel (foot, WezTerm) or the kitty graphics protocol |

## Keys

`F1` shows all keys and the settings. `F10` opens the menu. These are enough to start:

| Key | Action |
| --- | --- |
| `Ctrl-K` | Jump to a buffer |
| `Alt-A` | Open the newest private message, then mentions, then other activity |
| `Alt-R` | Reply to the newest message, again for an older one |
| `Ctrl-F` | Search, `Tab` for all buffers |
| `Ctrl-O` | Open a link or an image with a letter |
| `Tab` | Complete a nick, a command or an `:emoji` |
| `F6` | Pick a theme |
| `Ctrl-C` | Exit |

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
| `Ctrl-F` | Search this buffer, `Tab` for all buffers and links |
| `Alt-L` | Search the links of all buffers |
| `Ctrl-N` / `Ctrl-P`, `Alt-Down` / `Alt-Up` | Next / previous buffer |
| `Esc` then `1` .. `0`, or `Alt-1` .. `Alt-0` | Buffer 1 to 10, with the numbers of WeeChat |
| `Alt-A` | Next private message, then mention, then other activity |
| `Alt-R`, double click | Reply to a message, `Alt-R` again for an older one, `Esc` stops |
| `Alt-H` | Hide the current buffer |
| `Alt-G` | Gallery of all images |
| `Alt-U` | Show only the links of the nick typed before the cursor |
| `Ctrl-O` | Hint labels on links and images |
| `Alt-V` / `Alt-P` | Play the video full screen / pause it |
| `PgUp` / `PgDn`, mouse wheel | Scroll |
| `Alt-Enter`, `Shift-Enter` | A line break, on a network with IRCv3 `draft/multiline` |
| `Up` / `Down` | Sent lines |
| `Tab` | Complete a command, `:emoji` or a nick |
| `Ctrl-A` / `Ctrl-E` | Start / end of the input |
| `Ctrl-Left` / `Ctrl-Right`, `Alt-B` / `Alt-F` | One word back / forward |
| `Ctrl-U` / `Ctrl-W` or `Alt-Backspace` | Delete to the start / delete a word |
| `Esc` | Close, stop a video, clear a filter |
| `Ctrl-C` or `/quit` | Exit |

</details>

[Features](docs/features.md) has the keys of the pages, the lightbox and the video player.

The mouse works for most things: click a nick for its profile, the topic for its history, a card
for its details, an image for the lightbox. Drag the column edges to resize. Drag in the chat
to select and copy text (OSC 52). A right click on a message copies the whole message.
`Shift` and drag gives the selection of the terminal.

### Private messages

A private message opens its buffer under "direct messages" in the channel list. In minimal
mode, which has no channel list, the header shows a chip with the sender (and `+n` for more
senders). A click on the chip or `Alt-A` opens the conversation. To start one, type
`/query <nick>`, or press `d` on the profile page of the nick. `/query` and `/join` open the
buffer in tjattui too.

tjattui also asks the terminal for a desktop notification for each private message and
mention (OSC 777). foot shows it when its window has no focus. Set `notify = false` in `[ui]`
(or on the `F1` page) to stop it, or only `notify_private` or `notify_mentions`.

## Configuration

The file is `$XDG_CONFIG_HOME/tjattui/config.toml` (default `~/.config/tjattui/config.toml`).
[config.example.toml](config.example.toml) has all keys with their defaults.

| Key | Meaning |
| --- | --- |
| `url` | Relay address. `TJATTUI_URL` overrides it, and then `tls_fingerprint` is not used. |
| `tls_fingerprint` | The SHA-256 fingerprint of a self-signed certificate of the relay. `tjattui setup` sets it after your yes. |
| `password_command` | Shell command that prints the relay password. `tjattui setup` sets it to read the file `password` next to the config (mode 600). `TJATTUI_PASSWORD` overrides it. |
| `[theme]` | Your own colors as 6 hex digits. It shows as the theme `nixos` in the picker. |
| `[ui]` | Layout, style and filters. The `F1` settings page has nearly all of them and writes this table. |

The password is never in `config.toml`. You can change `password_command` to the command of
your password manager, for example `pass show weechat-relay`.

The client reads the file again when it changes, so an edit by hand applies at once. The
settings page writes only the keys that it changes and keeps your comments. A file from the
Nix store is read-only: changes on the settings page then last until exit.

The last read line of each buffer is kept in `$XDG_STATE_HOME/tjattui/marks.json` (default
`~/.local/state/tjattui/marks.json`). The previews of links are kept for at most 30 days in
`$XDG_CACHE_HOME/tjattui/previews` (default `~/.cache/tjattui/previews`). You can delete this folder.

## Privacy

Previews are downloaded automatically for the newest links of the open buffer. This means that
the sites of links that others post see your IP address. Video sites are queried with yt-dlp.
Previews do not go to private, loopback or link-local addresses.

To stop all previews, set `previews = false` in `[ui]` (or on the `F1` page). Then tjattui
connects only to your relay by itself. `preview_videos = false` stops only the cards of videos. [SECURITY.md](SECURITY.md)
has more.

## How it is built and tested

`nix flake check` is the only gate, and CI runs the same command on `x86_64` and `aarch64`. It
builds the package with the unit tests, runs clippy and the format checks, and tests the package
[end to end](tests/e2e.sh) against a real IRC server and a real WeeChat.

[CI](.github/workflows/ci.yml) also installs tjattui from source without Nix, and looks for crates
with known vulnerabilities, each week too. A version tag makes the
[release](.github/workflows/release.yml).

To try it without an IRC account, `scripts/demo.sh` starts a WeeChat with a made-up chat.
[CONTRIBUTING.md](CONTRIBUTING.md) has the rest.

## For AI agents

This repo is made for coding agents. Point your agent at it and let it read
[AGENTS.md](AGENTS.md) first. Most agent tools read this file by themselves.

| You need | Where |
| --- | --- |
| Setup, commands, rules, the shape of the code, each design decision | [AGENTS.md](AGENTS.md) |
| A relay to test against, with no account and no network | `scripts/demo.sh`, password `demo` |
| A way to see the screen without a window | Run the client in tmux and read it with `capture-pane`. AGENTS.md has the steps. |
| The checks that a change must pass | `nix flake check` |
| The design documents | `docs/superpowers/specs` and `docs/superpowers/plans` |

A change by an agent is welcome as a pull request. [CONTRIBUTING.md](CONTRIBUTING.md) has
the rules, which are the same for humans and agents.

## Changelog

[CHANGELOG.md](CHANGELOG.md) has each change of each release, in the
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format.

| Version | Date | Highlights |
| --- | --- | --- |
| [0.5.0](CHANGELOG.md#050---2026-12-22) | 2026-12-22 | IRCv3: reactions, typing notices, accounts, the away state and messages with line breaks. A fuzzy search of all links, and previews that stay after a restart. |
| [0.4.0](CHANGELOG.md#040---2026-12-22) | 2026-12-22 | `tls://` straight to WeeChat, also with a self-signed certificate. A hashed login, a settings page in sections, smoother animations and better editing. |
| [0.3.0](CHANGELOG.md#030---2026-12-22) | 2026-12-22 | Replies with IRCv3 message tags. Many fixes: private drafts stay private, a paste never sends, and a large history connects. |
| [0.2.1](CHANGELOG.md#021---2026-12-22) | 2026-12-22 | Fixes: private messages from the time without a client, a steady view while you scroll back, and `Alt-A` in the order of the header. |
| [0.2.0](CHANGELOG.md#020---2026-12-21) | 2026-12-21 | Private messages with notifications, `/query` and `/join` that open the buffer, a switch that stops all previews, a home-manager module, and updates of crates with known vulnerabilities. |
| [0.1.0](CHANGELOG.md#010---2026-12-21) | 2026-12-21 | The first public release: the relay client with the setup and clear connection errors, link previews with images and video, the Slack-like shell, 17 themes, daily stats and profiles, the Nix flake, CI, and the demo sandbox for tests and agents. |

## Help and license

- A bug or an idea: open an [issue](https://github.com/kalasbralla/tjattui/issues/new/choose).
- A security problem: [SECURITY.md](SECURITY.md) tells you how to report it in private.
- The license is [MIT](LICENSE).
