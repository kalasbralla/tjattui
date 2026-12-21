# tjattui

A terminal client for [WeeChat](https://weechat.org), made with [ratatui](https://ratatui.rs).
It connects to the [WeeChat relay](https://weechat.org/files/doc/stable/weechat_relay_weechat.en.html)
of a running WeeChat and shows your IRC in a Slack-like layout: a channel list, the chat with
link cards and images, and a sidebar with images, links, mentions, nicks and stats. WeeChat
stays your IRC client, so you stay connected when tjattui is closed.

![tjattui with a channel, link cards, images, reactions and the sidebar](docs/screens/chat.png)

## Features

- **Link previews.** Cards from the og tags of web pages, image thumbnails, and video cards
  from yt-dlp. Images show with sixel (foot and others), the kitty protocol, or halfblocks.
- **Video.** Muted inline playback with ffmpeg, and mpv for sound.
- **Themes.** 17 built-in themes with a live picker (F6), and your own colors in the config.
  Three message styles: slack, rail and classic.
- **Stats and profiles.** Daily stats of a channel (F7), and a profile page for each nick.
- **Fast to move around.** A fuzzy buffer switcher (Ctrl-K), search in one or all buffers
  (Ctrl-F), hint labels for links and images (Ctrl-O), and the mouse.
- **Reactions** in the fallback form `nick: 👍`, shown as chips under the message.

| Theme picker (F6) | Daily stats (F7) |
| --- | --- |
| ![theme picker](docs/screens/themes.png) | ![daily stats](docs/screens/daily.png) |
| **Small window** | **Gallery (Alt-G)** |
| ![minimal layout in a small window](docs/screens/narrow.png) | ![image gallery](docs/screens/gallery.png) |

The pictures show a made-up chat (`scripts/screens.sh`). They show the images as halfblocks.
In a terminal with sixel or the kitty protocol, the images are sharp.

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

The Nix package includes ffmpeg and yt-dlp.

## Connect to WeeChat

1. In WeeChat, make a relay with a password:

   ```
   /secure set relay <password>
   /set relay.network.password "${sec.data.relay}"
   /relay add weechat 9000
   ```

2. Start `tjattui`. The first time, it asks for the relay address and the password, tests
   them, and saves them:

   ```
   Relay address [tcp://127.0.0.1:9000]: chat.example.org:9000
   Relay password:
   Connecting to tcp://chat.example.org:9000 ... connected to WeeChat 4.10.6.
   Saved ~/.config/tjattui/config.toml and ~/.config/tjattui/password.
   ```

   Run `tjattui setup` to change them later. The address can be `host`, `host:port`, or a
   `tcp://`, `ws://`, `wss://` or `https://` address.

tjattui sends the password as plain text. On a private network or over a VPN, a `tcp://`
address is fine. Over the internet, put the relay behind a TLS proxy (for example Caddy or
nginx) and use its `wss://` address. The relay option `relay.network.password_hash_algo` must
allow `plain`; the default `*` does.

For the best look, use a terminal with true color and a [Nerd Font](https://www.nerdfonts.com).
Without a Nerd Font, set `nerd_icons = false` (F1).

## Configuration

The file is `$XDG_CONFIG_HOME/tjattui/config.toml` (default `~/.config/tjattui/config.toml`).
`config.example.toml` has all keys with their defaults.

| Key | Meaning |
| --- | --- |
| `url` | Relay address. `TJATTUI_URL` overrides it. |
| `password_command` | Shell command that prints the relay password. `tjattui setup` sets it to read `password` next to the config (mode 600). `TJATTUI_PASSWORD` overrides it. |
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

## Development

```sh
nix develop -c cargo test
nix develop -c cargo clippy --all-targets
nix build
scripts/screens.sh    # make the pictures in docs/screens again
```

A flake build uses only the files that git tracks. Run `git add` on a new file before `nix run`.

## License

MIT
