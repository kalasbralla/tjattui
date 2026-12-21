# tjattui 0.1.0

The first public release of tjattui, a terminal client for the
[WeeChat](https://weechat.org) relay protocol, made with [ratatui](https://ratatui.rs).

WeeChat stays your IRC client and stays connected. tjattui shows the chat in a Slack-like
layout, with link cards, images and themes.

![tjattui: the chat, the theme picker, the buffer switcher, the daily stats and the gallery](https://raw.githubusercontent.com/kalasbralla/tjattui/v0.1.0/docs/screens/demo.gif)

## Highlights

- **Easy to connect.** `tjattui` asks for the relay address and the password at the first
  start, tests them and saves them. It finds the relay of a WeeChat on the same machine. A
  connection error tells you the cause and the fix.
- **Link previews.** Cards for web pages, image thumbnails and video cards. Images show with
  sixel, the kitty graphics protocol or halfblocks.
- **A Slack-like shell.** A channel list, the chat, and a sidebar with images, links,
  mentions, nicks and stats. Three message styles and a minimal mode for small windows.
- **17 themes** with a live picker (`F6`), and your own colors in the config.
- **Stats and profiles.** Daily stats of a channel (`F7`) and a profile page for each nick.
- **Fast to move around.** A fuzzy buffer switcher (`Ctrl-K`), search (`Ctrl-F`), hint labels
  (`Ctrl-O`) and the mouse.
- **Reactions, unread marks, folded joins and parts, and inline video.**

## Install

tjattui is made for Linux.

```sh
cargo install --git https://github.com/kalasbralla/tjattui --tag v0.1.0
```

You need a recent stable Rust (tested with 1.98) and a C compiler. `ffmpeg`, `yt-dlp`, `mpv`
and `xdg-open` are optional.

With Nix:

```sh
nix run github:kalasbralla/tjattui/v0.1.0
```

## Connect

In WeeChat, make a relay with a password:

```
/secure set relay <password>
/set relay.network.password "${sec.data.relay}"
/relay add weechat 9000
```

Then start `tjattui` and answer the two questions. Run `tjattui setup` to change the answers
later.

tjattui sends the password as plain text. Over the internet, put the relay behind a TLS proxy
and use its `wss://` address.

If the connection fails, see
[Troubleshooting](https://github.com/kalasbralla/tjattui#troubleshooting).

## Built with AI

AI coding agents wrote 100% of this project. A human directs the work, tests it and reviews
each change. The repo is made for agents:
[AGENTS.md](https://github.com/kalasbralla/tjattui/blob/v0.1.0/AGENTS.md) has the commands and
the design record, and `scripts/demo.sh` gives a relay with a made-up chat for tests.

## More

- The full list of changes: [CHANGELOG.md](https://github.com/kalasbralla/tjattui/blob/v0.1.0/CHANGELOG.md)
- Known limits: only Linux is tested, only plain password auth, no TLS over `tcp://`, no TOTP.
