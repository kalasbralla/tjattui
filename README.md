# tjattui

A terminal client for the WeeChat relay, made with ratatui. It connects over
`tcp://`, `ws://` or `wss://` and shows the buffers, lines and nicklist of a
running WeeChat. Closing tjattui does not stop WeeChat.

## Run

```sh
cp config.example.toml ~/.config/tjattui/config.toml   # then set url and password_command
nix run
```

A flake build uses only the files that git tracks. Run `git add` on a new
file before `nix run`.

## Configuration

The file is `$XDG_CONFIG_HOME/tjattui/config.toml` (default
`~/.config/tjattui/config.toml`). See `config.example.toml` for all keys.

| Key | Meaning |
| --- | --- |
| `url` | Relay address. `TJATTUI_URL` overrides it. |
| `password_command` | Shell command that prints the relay password. `TJATTUI_PASSWORD` overrides it. |
| `[theme]` | Colors as 6 hex digits. The keys are the `local.theme.color` tokens of the nixos repo. Without it, the Grafana dark palette. |
| `[ui]` | Layout toggles, `hidden_buffers` and `ignored_nicks`. The F1 settings page writes this table. |

## Keys

| Key | Action |
| --- | --- |
| `F1` | Settings page |
| `F2` / `F3` / `F4` | Nicks and links panels / buffer list / minimal mode |
| `Ctrl-N` / `Ctrl-P`, `Alt-Up` / `Alt-Down` | Next / previous buffer |
| `Alt-1..0` | Go to buffer 1 to 10 |
| `Alt-A` | Go to the next buffer with activity |
| `Alt-H` | Hide the current buffer |
| `PgUp` / `PgDn`, mouse wheel | Scroll |
| `Tab` | Complete a nick |
| `Ctrl-O` | Open the newest link with `xdg-open` |
| `Ctrl-C` or `/quit` | Exit |

Under each message with a link, tjattui shows a preview. A web page gets a
card with the site, the title and one row of text. An image gets a small
thumbnail. kitty shows the real image, other terminals show halfblocks.

Mouse capture is on for the wheel. Use `Shift` and drag to select text.

On the settings page: `Up`/`Down` or `j`/`k` to move, `Space` or `Enter` to
toggle, `Esc` to close.

## Nix

All settings are keys in `config.toml`, so Nix can make the file. A
home-manager example:

```nix
xdg.configFile."tjattui/config.toml".source = (pkgs.formats.toml { }).generate "tjattui.toml" {
  url = "wss://weechat.ganska.lat/weechat";
  password_command = "sed -n 's/^WEECHAT_RELAY_PASSWORD=//p' /run/agenix/weechat-env";
  theme = config.local.theme.color;
  ui = {
    minimal = true;
    hidden_buffers = [ "core.weechat" ];
  };
};
```

A file from the Nix store is read-only. Changes on the settings page then last
until exit, and the page shows `config is read-only`. Put the change into the
Nix config to keep it.
