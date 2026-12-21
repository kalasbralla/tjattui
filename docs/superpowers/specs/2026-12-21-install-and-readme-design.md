# tjattui for anyone on Linux: install, first run and README screenshots

Date: 2026-12-21. Status: approved.

## Goal

A Linux user who has never seen tjattui can install it from source or with Nix, connect it to
their WeeChat, and see from the README what it looks like.

## Scope

In scope: Linux, install from source (cargo) and with Nix. Not in scope: crates.io, release
binaries, macOS, Windows, AUR, nixpkgs, a `--demo` flag.

## 1. README

- From source: `cargo install --git https://github.com/kalasbralla/tjattui`. Give the Rust
  version of the dev shell and the optional tools on the `PATH`: `ffmpeg` and `ffprobe`,
  `yt-dlp`, `mpv`, `xdg-open`.
- Nix: `nix run github:kalasbralla/tjattui`, the flake as an input of a NixOS config, and the
  home-manager example that is in the README now.
- WeeChat side: the commands that add a `weechat` relay with a password and
  `relay.network.password_hash_algo` set to `plain`, and one line about wss behind a proxy.
- Screenshots from `docs/screens/` at the top and in a short tour.

## 2. First run

`src/config.rs`: when the config file does not exist, write `config.example.toml` (embedded
with `include_str!`) to the config path, print that path and "set `url` and
`password_command`", and exit with code 1. `TJATTUI_URL` and `TJATTUI_PASSWORD` still work
without a file: when both are set, no file is written. One unit test.

## 3. Screenshots

`scripts/screens.sh`, run by hand, not in CI. All tools come from `nix shell`: `weechat`
(`weechat-headless`), `tmux`, `charm-freeze`, `librsvg` (`rsvg-convert`).

1. Start `weechat-headless` with `--dir` in a temp folder. It loads a relay on `127.0.0.1` with
   a fixed test password and `password_hash_algo` `plain`.
2. A seed script (WeeChat Python) makes 3 or 4 made-up channels with topics, about 15 nicks in
   the nicklists, messages over the fixed day 2026-12-10, a mention of the own nick, reactions
   in the form `nick: emoji`, and a few links to public images so that cards and thumbnails
   show. All names are made up.
3. Build tjattui (`cargo build --release`) and run it in `tmux -L tjt-screens` with its own
   `XDG_CONFIG_HOME` and `XDG_STATE_HOME` in the temp folder. The config sets
   `effects = false`.
4. For each shot, send its keys and wait until the screen does not change: chat at 160x45
   (sidebar) and 100x30 (minimal), F6 theme picker, a profile, F7 daily stats, Alt-G gallery.
5. `tmux capture-pane -e`, then `freeze` to SVG with `-b` set to the theme bg, then
   `rsvg-convert` to `docs/screens/<name>.png`. The PNGs are committed.
6. Stop tmux and WeeChat and delete the temp folder.

`capture-pane` captures text only, so thumbnails show as halfblocks in the pictures. freeze
drops the color of bold text after a color code (see `CLAUDE.md`), which is accepted.

## Testing

- `nix develop -c cargo test` covers the first run.
- `scripts/screens.sh` makes all PNGs with no error, and a look at each PNG shows the made-up
  data, not an error screen.
- `nix flake check` passes.
