# tjattui

A terminal client for the [WeeChat relay](https://weechat.org/files/doc/stable/weechat_relay_weechat.en.html),
made with [ratatui](https://ratatui.rs). It connects to a running WeeChat over `tcp://`, `ws://`
or `wss://` and shows its buffers, lines and nicks in a Slack-like layout: a channel list, the
chat, and a sidebar with images, links, mentions, nicks and stats. Closing tjattui does not stop
WeeChat.

- Inline link previews: cards from the og tags of web pages, thumbnails of images, video cards
  from yt-dlp. Images show with sixel (foot and others), the kitty protocol, or halfblocks.
- Muted inline video playback with ffmpeg, and mpv for sound.
- Themes with a live picker, three message styles, a profile page per nick, daily stats, search
  and a fuzzy buffer switcher.
- Reactions in the fallback form `nick: 👍`.

## Requirements

- A WeeChat relay with the `weechat` protocol and `password_hash_algo` set to `plain`. Use TLS
  (`wss://` through a proxy) or a private network, because the password is sent as is.
- A terminal with true color. A [Nerd Font](https://www.nerdfonts.com) for the icons, or set
  `nerd_icons = false`.
- Optional on the `PATH`: `ffmpeg` and `ffprobe` (video cards and playback), `yt-dlp` (video
  sites), `mpv` (video with sound), `xdg-open` (links). The Nix package adds ffmpeg and yt-dlp.

## Run

With Nix:

```sh
mkdir -p ~/.config/tjattui
cp config.example.toml ~/.config/tjattui/config.toml   # then set url and password_command
nix run github:kalasbralla/tjattui
```

With cargo:

```sh
cargo install --git https://github.com/kalasbralla/tjattui
```

## Configuration

The file is `$XDG_CONFIG_HOME/tjattui/config.toml` (default `~/.config/tjattui/config.toml`).
`config.example.toml` has all keys with their defaults.

| Key | Meaning |
| --- | --- |
| `url` | Relay address. `TJATTUI_URL` overrides it. |
| `password_command` | Shell command that prints the relay password. `TJATTUI_PASSWORD` overrides it. |
| `[theme]` | Your own colors as 6 hex digits. It shows as the theme `nixos` in the picker. |
| `[ui]` | Layout, style and filters. The F1 settings page writes this table. |

The client reads the file again when it changes, so an edit by hand applies at once. A file
from the Nix store is read-only: changes on the settings page then last until exit.

The last read line of each buffer is kept in `$XDG_STATE_HOME/tjattui/marks.json`.

## Keys

| Key | Action |
| --- | --- |
| `F1` | Settings |
| `F2` / `F3` / `F4` / `F5` | Sidebar / channel list / minimal mode / stat row |
| `F6` / `F8` | Theme picker / random theme |
| `F7` | Daily stats of the buffer |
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
| `Esc` | Close, stop a video, clear a filter |
| `Ctrl-C` or `/quit` | Exit |

The mouse works for most things: click a nick for its profile, the topic for its history, a card
for its details, an image for the lightbox. Drag the column edges to resize. Drag in the chat
to select and copy text (OSC 52). `Shift` and drag gives the selection of the terminal.

## Privacy

Previews are downloaded automatically for the newest links of the open buffer. This means that
the sites of links that others post see your IP address. Video sites are queried with yt-dlp.

## Nix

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

## Development

```sh
nix develop -c cargo test
nix develop -c cargo clippy --all-targets
nix build
```

A flake build uses only the files that git tracks. Run `git add` on a new file before `nix run`.

## License

MIT
