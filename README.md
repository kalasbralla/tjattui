<p align="center">
  <img src="docs/logo.svg" width="96" alt="tjattui logo">
</p>

<h1 align="center">tjattui</h1>

<p align="center">
  <b>A modern terminal client for IRC, on top of WeeChat.</b><br>
  Link cards, inline images, replies, reactions and fuzzy search, written in Rust with <a href="https://ratatui.rs">ratatui</a>.
</p>

<p align="center">
  <a href="https://github.com/kalasbralla/tjattui/actions/workflows/ci.yml"><img src="https://github.com/kalasbralla/tjattui/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/kalasbralla/tjattui/releases/latest"><img src="https://img.shields.io/github/v/release/kalasbralla/tjattui" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="License: MIT"></a>
</p>

<p align="center">
  <img src="docs/screens/demo.gif" alt="tjattui: the chat, the theme picker, the buffer switcher, the daily stats and the gallery">
</p>

[WeeChat](https://weechat.org) stays connected to IRC, on your machine or on a server. tjattui connects to
its relay and shows the chat. Close it when you like: you stay online, and it remembers where you
stopped reading.

```
IRC networks  <-->  WeeChat, always on  <-- relay protocol -->  tjattui, in your terminal
```

[Try it](#try-it) | [Install](#install) | [Features](docs/features.md) | [Connect to a relay](docs/relay.md) | [Troubleshooting](docs/troubleshooting.md) | [Changelog](CHANGELOG.md)

## Try it

With [Nix](https://nixos.org/download), one command starts tjattui with a made-up chat. You need no
WeeChat and no IRC account, and it writes nothing to your home folder:

```sh
nix run github:kalasbralla/tjattui#demo
```

The first run compiles tjattui, which takes a few minutes. `F1` shows the keys and `Ctrl-C` exits. If Nix
says that `flakes` are disabled, add `--extra-experimental-features 'nix-command flakes'` after `nix`.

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

Without Nix, [install it with cargo](#from-source) and run `tjattui`.

**3. Give the address and the password.** tjattui asks once and tests them. If WeeChat runs on the same
machine, press Enter at the address.

If WeeChat runs on a server, use an SSH tunnel, TLS or a VPN. [Connect to a relay](docs/relay.md) shows each
of them.

## Features

| | |
| --- | --- |
| **Link cards and images.** Web pages, pictures and videos show in the chat, with sixel or kitty graphics, else with half blocks. | **17 themes.** A picker with a live preview (`F6`), or your own colors. Three message styles. |
| ![The chat with link cards, images, reactions and the sidebar](docs/screens/chat.png) | ![The theme picker with a live preview](docs/screens/themes.png) |
| **Stats and profiles.** Who talks when, the top words and a leaderboard for each day (`F7`). A click on a nick opens its profile. | **Gallery.** All images of a channel on one page (`Alt-G`). A click opens one in full size. |
| ![The daily stats of a channel](docs/screens/daily.png) | ![The gallery of all images](docs/screens/gallery.png) |
| **A page for each nick.** Its rank, its numbers, when it talks, who it talks with, and its messages, links and images. | **Settings with the mouse or the keys.** `F1` has nearly every option, with a help text for each. |
| ![The profile of a nick](docs/screens/profile.png) | ![The settings page](docs/screens/settings.png) |

- **Find anything.** `Ctrl-K` jumps to a buffer, `Ctrl-F` searches one buffer or all, and `Alt-L` finds a link
  from a few letters of its title, address or nick.
- **Replies, reactions and typing notices** with [IRCv3](docs/ircv3.md). Where a network blocks them, they go
  out as plain text that each client can read.
- **Your place is kept.** A line shows where you stopped, also after a restart, and the unread counts include
  what came while tjattui was closed.
- **Keyboard and mouse.** `Esc` and a number opens a buffer, `Ctrl-O` puts a letter on each link, and you can
  click, scroll and resize everything.
- **Quiet by default.** Joins and parts fold into one row, and an ignore list drops bots.

[Features](docs/features.md) has the whole list, with all keys and what
[each network](docs/features.md#what-each-network-supports) supports.

## Good to know

- **It needs WeeChat.** tjattui is not an IRC client by itself. It speaks the `weechat` relay protocol, not the
  newer `api`, and connects to one relay. It is tested with WeeChat 4.10.
- **It runs on Linux**, on `x86_64` and `aarch64`. There are no binary downloads.
- **It downloads previews by itself.** The sites of links that other people post see your IP address. One
  switch turns this off, see [Privacy](#privacy).
- **The history is what WeeChat has in memory.** tjattui does not read the log files.
- **A relay with TOTP does not work.**

## Install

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

`F1` shows all keys and the settings, and `F10` opens a menu. These are enough to start:

| Key | Action |
| --- | --- |
| `Ctrl-K` | Jump to a buffer |
| `Esc` then `1` .. `0` | Buffer 1 to 10, with the numbers of WeeChat |
| `Alt-A` | The next private message, mention or other activity |
| `Alt-R` | Reply to the newest message, again for an older one |
| `Ctrl-F` | Search, `Tab` for all buffers |
| `Ctrl-O` | Open a link or an image with a letter |
| `Tab` | Complete a nick, a command or an `:emoji` |
| `F6` | Pick a theme |
| `Ctrl-C` | Exit |

[All keys](docs/features.md#all-keys) are in the feature list.

## Configuration

`tjattui setup` writes `~/.config/tjattui/config.toml`, and the `F1` page changes it. An edit by hand
applies at once. [config.example.toml](config.example.toml) has all keys with their defaults.

| Key | Meaning |
| --- | --- |
| `url` | Relay address. `TJATTUI_URL` overrides it, and then `tls_fingerprint` is not used. |
| `tls_fingerprint` | The SHA-256 fingerprint of a self-signed certificate of the relay. `tjattui setup` sets it when you accept the certificate. |
| `password_command` | Shell command that prints the relay password. `tjattui setup` sets it to read the file `password` next to the config (mode 600). `TJATTUI_PASSWORD` overrides it. |
| `[theme]` | Your own colors as 6 hex digits. It shows as the theme `nixos` in the picker. |
| `[ui]` | Layout, style and filters. The `F1` settings page has nearly all of them and writes this table. |

- The password is never in `config.toml`. `password_command` can also ask your password manager, for example
  `pass show weechat-relay`.
- The read marks are in `~/.local/state/tjattui`, and the previews are in `~/.cache/tjattui`. You can delete
  both.

## Privacy

tjattui has no telemetry. It connects to your relay, and it downloads previews for the newest links of the
open buffer. So the sites of links that others post see your IP address, and links of video sites go to
yt-dlp. Previews never go to private, loopback or link-local addresses.

`previews = false` in `[ui]`, or the `F1` page, stops all previews. Then tjattui connects only to your relay
by itself. [SECURITY.md](SECURITY.md) has the limits of the downloads and how to report a problem.

## Development

```sh
nix develop -c cargo test    # the unit tests
scripts/demo.sh              # a WeeChat with a made-up chat, to test against
nix flake check              # all checks
```

`nix flake check` is the only gate. It runs the unit tests, clippy and the format checks, and tests the
package [end to end](tests/e2e.sh) in tmux, against real IRC servers and a real WeeChat.
[CI](.github/workflows/ci.yml) runs the same command on `x86_64` and `aarch64`, installs from source without
Nix, and looks for crates with known vulnerabilities each week. A version tag makes the
[release](.github/workflows/release.yml).

[CONTRIBUTING.md](CONTRIBUTING.md) tells you how to send a change. [AGENTS.md](AGENTS.md) has the shape of
the code and the reason for each design decision.

### For AI agents

Read [AGENTS.md](AGENTS.md) first. It has the setup, the commands, the rules and a way to see the screen
without a window. The rules for a pull request are the same for humans and agents.

## Changelog

[CHANGELOG.md](CHANGELOG.md) has each change. The newest releases:

| Version | Date | Highlights |
| --- | --- | --- |
| [0.6.0](CHANGELOG.md#060---2026-12-22) | 2026-12-22 | The answers of the server in the open buffer, `/list` with a click to join, `Esc` and a number for a buffer, hidden passwords, and a demo in one command. |
| [0.5.0](CHANGELOG.md#050---2026-12-22) | 2026-12-22 | IRCv3: reactions, typing notices, accounts, the away state and messages with line breaks. A fuzzy search of all links, and previews that stay after a restart. |
| [0.4.0](CHANGELOG.md#040---2026-12-22) | 2026-12-22 | `tls://` straight to WeeChat, also with a self-signed certificate. A hashed login, a settings page in sections, smoother animations and better editing. |

## License

[MIT](LICENSE)
