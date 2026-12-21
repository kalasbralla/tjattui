# tjattui for anyone on Linux: install, first run and README screenshots

Date: 2026-12-21. Status: approved.

## Goal

A Linux user who has never seen tjattui can install it from source or with Nix, connect it to
their WeeChat, and see from the README what it looks like.

## Scope

In scope: Linux, install from source (cargo) and with Nix, and an easy way to connect a relay.
A macOS user can try to build it alone; the README says that it is not tested. Not in scope:
crates.io, release binaries, macOS, Windows, AUR, nixpkgs, a `--demo` flag.

## 1. README

- From source: `cargo install --git https://github.com/kalasbralla/tjattui`. Give the Rust
  version of the dev shell and the optional tools on the `PATH`: `ffmpeg` and `ffprobe`,
  `yt-dlp`, `mpv`, `xdg-open`.
- Nix: `nix run github:kalasbralla/tjattui`, the flake as an input of a NixOS config, and the
  home-manager example that is in the README now.
- WeeChat side: the commands that add a `weechat` relay with a password, a note that
  `relay.network.password_hash_algo` must allow `plain` (the default `*` does), one line about
  wss behind a proxy, and `tjattui setup`.
- Screenshots from `docs/screens/` at the top and in a short tour.

## 2. Connect a relay: `tjattui setup`

A new user must not have to write a config by hand.

- `tjattui setup` asks for the relay address and the password, tests them, and saves them.
  It runs by itself at start when there is no config file, `TJATTUI_URL` and
  `TJATTUI_PASSWORD` are not both set, and stdin is a terminal.
- Before the questions it prints the WeeChat commands that make a relay:
  `/secure set relay <password>`, `/set relay.network.password "${sec.data.relay}"`,
  `/relay add weechat 9000`.
- The address can be `host`, `host:port`, `tcp://`, `ws://`, `wss://`, `http://` or
  `https://` (`relay_url` in `src/setup.rs`). A bare host gets port 9000; `http` becomes `ws`
  and `https` becomes `wss`.
- The password is read with the echo off (`stty -echo`).
- The test is the real login of `src/relay.rs` (`relay::check`: connect, handshake, init, `info
  version`). On success it prints the WeeChat version. On failure it prints the error and asks
  again.
- The password goes to `$XDG_CONFIG_HOME/tjattui/password` with mode 600. The config gets `url`
  and `password_command = "cat '<that file>'"`, so the password is still never in
  `config.toml`. A new config starts from `config.example.toml`; an existing one keeps its
  other keys and comments (`toml_edit`).
- Unit tests: `relay_url`, the config for a new and for an existing file, the mode of the
  password file.

## 3. Screenshots

`scripts/screens.sh`, run by hand, not in CI. All tools come from `nix shell`: `weechat`
(`weechat-headless`), `tmux`, `python3`, `chromium`.

1. Start `weechat-headless` with `--dir` in a temp folder. It loads a relay on `127.0.0.1` with
   a fixed test password. The default `password_hash_algo` `*` accepts plain.
2. A seed script (WeeChat Python) makes 3 or 4 made-up channels with topics, about 15 nicks in
   the nicklists, messages of the last 5 hours (F7 shows today), a mention of the own nick, reactions
   in the form `nick: emoji`, and a few links to public images so that cards and thumbnails
   show. All names are made up.
3. Build tjattui (`cargo build --release`) and run it in `tmux -L tjt-screens` with its own
   `XDG_CONFIG_HOME` and `XDG_STATE_HOME` in the temp folder. The config sets
   `effects = false`.
4. For each shot, send its keys and wait until the screen does not change: chat at 160x45
   (sidebar) and 100x30 (minimal), F6 theme picker, F7 daily stats, Alt-G gallery. A profile
   needs a mouse click, so it has no picture.
5. `tmux capture-pane -p -e`, then `scripts/ansi2html.py` draws each cell as HTML (halfblocks
   as two exact halves), and a headless Chromium makes `docs/screens/<name>.png` at 2x. The
   PNGs are committed. charm-freeze and rsvg-convert were tried first: freeze cuts the last
   cell of a chip, and neither draws color emoji.
6. Stop tmux and WeeChat and delete the temp folder.

`capture-pane` captures text only, so thumbnails show as halfblocks in the pictures.

## Testing

- `nix develop -c cargo test` covers `relay_url` and the files that the setup writes.
- `tjattui setup` against the WeeChat of the screenshot run connects and writes both files.
- `scripts/screens.sh` makes all PNGs with no error, and a look at each PNG shows the made-up
  data, not an error screen.
- `nix flake check` passes.
