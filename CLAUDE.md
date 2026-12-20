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
- `src/proto.rs` decodes the WeeChat binary messages. `src/model.rs` holds the buffers, lines
  and nicks.
- `src/app.rs` has the state and the keys. `src/ui.rs` draws the screen. `src/theme.rs` has the
  colors.
- `src/config.rs` reads the config and writes the `[ui]` table back.
- `src/preview.rs` downloads links, reads the og tags of web pages and holds the preview cache.

## Decisions

- The config is `$XDG_CONFIG_HOME/tjattui/config.toml`. `TJATTUI_URL` and `TJATTUI_PASSWORD`
  override it. The password comes from `password_command`, never from the file.
- Only plain password auth (`password_hash_algo=plain`). wss and the tailnet give the encryption.
- The `[theme]` keys are the `local.theme.color` tokens of the NixOS repo, so Nix can pass that
  attrset directly.
- The F1 settings page writes `[ui]` with `toml_edit` and keeps the comments of the file. If the
  file is read-only (from the Nix store), a change lasts until exit.
- Inline previews: the 30 newest links of the open buffer and the links on the screen are
  downloaded automatically. YouTube uses oEmbed, because it sends no og tags without a consent cookie. `text/html` gives a 3-row card under the message (og tags, read by a small
  scanner, no HTML crate). `image/*` gives a 160 px thumbnail, at most 6 rows high. kitty shows the true
  image through `ratatui-image`, other terminals show halfblocks. Specs in `docs/superpowers/specs/`.
- Minimal mode (F4) draws design 2d of the Claude Design project "Tjattui UI Design Request": the nick
  once per run of the same nick, a `▏` rail in the nick color and the time at the right edge. The
  full layout keeps the time and prefix gutter.
- The layout is responsive. Below 90 columns or 16 rows the client is minimal, also with
  `minimal = false`. From 170 columns a gallery column shows the newest images and the stats, in
  place of the stat row. A gallery thumbnail has the size of the chat thumbnail, so the protocol
  is not resized again.
- C-o puts hint labels on the menu button, the links and the images on the screen. A click does
  the same. An image opens a big view from a copy of at most 1024 px, kept in the cache. The
  menu (F10 or the `≡` button) has a letter for each item.
- A click on a nick, or M-u, shows only the links of that nick. Esc shows all again.
- The picker probes kitty for shared memory transmission (ratatui-image 12).
- `[ui] ignored_nicks` drops the lines of those nicks in the model, so they do not count as unread.
  On `elf` it holds `dubotnik`, the channel bot that posted link titles.
- Mouse capture is on for wheel scroll, so text selection needs Shift.
- `reqwest` uses `rustls-no-provider`, and `main` installs the ring provider. This keeps
  aws-lc-rs and its C build out of the package.

## Where it runs

- Only on `elf`. The NixOS repo installs it in `modules/elf/tjattui.nix`, as a niri scratchpad
  on Mod+I in a kitty window with the class `tjattui`.
- The relay is WeeChat on `fraktal`, behind Caddy at `wss://weechat.ganska.lat/weechat`
  (`modules/server/weechat-relay.nix` in the NixOS repo).
- `~/.config/tjattui/config.toml` on `elf` is written by hand. Nix does not make it.
- The repo is the private `kalasbralla/tjattui`. To update `elf`, push, then run
  `sudo nix flake update tjattui` in the NixOS repo.

## Test live

Run the client in tmux on its own socket (`tmux -L tjt`) and read the screen with
`capture-pane`. Set `XDG_CONFIG_HOME` to a copy of the config, because the settings page writes to
the file.
