# Features

Everything that tjattui can do, with the keys. The [README](../README.md) has the short version,
and [config.example.toml](../config.example.toml) has each config key.

- [The window](#the-window)
- [Messages](#messages)
- [Writing](#writing)
- [Replies and reactions](#replies-and-reactions)
- [Private messages and alerts](#private-messages-and-alerts)
- [Finding things](#finding-things)
- [Links, images and video](#links-images-and-video)
- [Pages](#pages)
- [Settings](#settings)
- [Themes and look](#themes-and-look)
- [Mouse](#mouse)
- [Connection and security](#connection-and-security)
- [All keys](#all-keys)

`F10` or a click on `≡` opens a menu with a letter for each item.

## The window

| Part | Key | What it shows |
| --- | --- | --- |
| Channel list | `F3` | The buffers in sections, with the unread counts. Not in minimal mode. |
| Chat | | The open buffer. Its title has the name, the members and the lines. |
| Sidebar | `F2` | Up to five panels, see below. |
| Stat row | `F5` | The numbers of the open buffer. Not in minimal mode. |
| Minimal mode | `F4` | Only the chat and the sidebar. This is the default. |

The layout follows the size of the window. In a small window the sidebar gets narrower and then
hides, and the header shows icons in place of names.

The panels of the sidebar:

| Panel | What it shows |
| --- | --- |
| images | The newest images as tiles. `▦` opens the gallery. |
| links | A card for each link. A click opens its details. |
| mentions | The lines with your nick, of all buffers or only of the open one. |
| nicks | The people in the channel, with the operators first. |
| stats | People, messages in the last hour, active people and links. |

Drag the name of a panel to move it, and drag its title row to change its height. `×` hides a panel.
The wheel over a panel scrolls it. The `F1` page has the same choices.

The topic is in the header. A click opens the full text and the history of its changes. There, `e`
edits the topic and `Enter` sends it.

## Messages

- **Three styles.** `slack` has a header row for each speaker, `rail` has the nick beside a colored
  line, and `classic` looks like WeeChat.
- **Colors.** Each nick in a channel has a color of its own. The colors that bots send turn into colors
  of your theme.
- **New messages.** A red line shows where you stopped reading, also after a restart. The unread
  counts start from the same place.
- **Mentions.** They have a bar, warm text and a slow glow. The glow rests while the window has no
  focus.
- **Joins, parts and quits.** Three or more in a row are one row. You can hide them.
- **Days.** A rule between two days shows how many messages and people that day had.
- **A steady view.** The chat stays in place while you read old messages and new ones come.
- **Long history.** tjattui gets each line that WeeChat keeps in memory.
- **Ignored nicks.** The lines of these nicks do not show and do not count as unread. `somebot` is also
  `somebot_` and `` somebot` ``, and `*` is any text: `some*` or `*bot`.

`PgUp`, `PgDn` and the wheel scroll the chat.

## Writing

| Key | Action |
| --- | --- |
| `Enter` | Send |
| `Alt-Enter`, `Shift-Enter` | A line break, on a network with IRCv3 `draft/multiline` |
| `Tab` | Complete a nick, a command such as `/join`, or an emoji such as `:heart`. `Tab` again gives the next match. |
| `Up` / `Down` | The lines that you sent before |
| `Ctrl-Left` / `Ctrl-Right`, `Alt-B` / `Alt-F` | One word back / forward |
| `Home` / `End`, `Ctrl-A` / `Ctrl-E` | Start / end |
| `Ctrl-W`, `Alt-Backspace` | Delete a word |
| `Ctrl-U` | Delete to the start |

- `:heart:` turns into the emoji when you type the last `:`.
- The input grows for a long text. `✂` shows where WeeChat will split it, and a chip shows how many
  messages it makes.
- A message with line breaks goes out as one, on a network with IRCv3 `draft/multiline`. A network without
  it, such as Libera.Chat, gets no line breaks, and `Alt-Enter` says so. `Shift-Enter` needs a terminal with
  the kitty keyboard protocol.
- A paste never sends a message. It keeps its lines where the network takes them, else they turn into
  spaces.
- WeeChat loses the id of a message with line breaks. So a reply to one, or a reply with line breaks, is a
  text with the nick, and a reaction to one is a text too.
- When the connection is lost, the text stays in the input.
- A line that starts with `/` is a command for WeeChat. `/quit` closes tjattui, not WeeChat.
- The answer of a command, such as `/whois ann`, shows in the open buffer. So do errors, invites and
  notices of services such as NickServ. They are gone after a new connection, and stay in the buffer
  of the server.
- A password shows as `*`: after `/msg NickServ identify`, in the conversation with NickServ, and in
  `/oper`, `/secure` and `/set`. The history does not keep it.
- To log in to your account at each connect (SASL), as on Libera.Chat, send these once and then
  `/reconnect libera`. `libera` is the name of the server in WeeChat:

  ```
  /secure set libera <password>
  /set irc.server.libera.sasl_username <account>
  /set irc.server.libera.sasl_password "${sec.data.libera}"
  ```

## Replies and reactions

- `Alt-R` replies to the newest message, and `Alt-R` again to an older one. A double click on a
  message does the same. `Esc` stops.
- tjattui uses [IRCv3](ircv3.md) where the network has it.
- A reply uses the IRCv3 tags `msgid` and `+draft/reply` when the network has them. Other modern
  clients then show it as a reply too. In a channel the text also starts with the nick, for all
  other clients.
- To react, press `Alt-R` and send only emoji (`:+1:` works too), or click an emoji in the reply bar.
  A click on a chip under a message sends the same reaction, or takes yours back.
- A reaction uses the IRCv3 tags `+draft/react` and `+draft/unreact` when the network has them. On
  other networks (Libera.Chat blocks these tags) it is a text such as `ann: 👍`. It shows as a chip
  too. There a click only writes the text in your input, and `Enter` sends it.
- The row above the input shows who types now, if their client sends IRCv3 typing notices. Many
  clients do not, or need an option for it.
- `tell others when you type` in F1 (messages), or `send_typing = true`, sends your own typing notices.
  It is off by default. WeeChat waits 2 seconds between two messages to a server, so a notice can
  hold back your message for that time.
- WeeChat does not pass on the IRCv3 reactions and typing notices of others. tjattui needs two
  triggers in WeeChat for them: say yes in `tjattui setup`, or turn on `reactions and typing of others`
  in F1 (messages). See [Reactions and typing of others](relay.md#reactions-and-typing-of-others).

### What each network supports

tjattui uses what the network has, and falls back to text for the rest. This is what the networks said
in December 2026:

| Network | Replies | Reactions | Typing | Account and away | Line breaks |
| --- | --- | --- | --- | --- | --- |
| Libera.Chat | text | text | yes | yes | no |
| hackint | yes | text | yes | yes | no |
| Rizon | text | text | no | away only | no |
| OFTC, DALnet, EFnet, IRCnet, QuakeNet, Undernet | text | text | no | no | no |
| A server with Ergo | yes | yes | yes | yes | yes |

Text means `ann: yes` or `ann: 👍`, which each IRC client can read. tjattui still shows such a reaction as
a chip.

## Private messages and alerts

- A private message shows its sender in the header. `Alt-A` or a click opens it.
- `Alt-A` then goes to the mentions and to other new messages.
- `act 3 5` in the header names the buffers with new messages, as irssi does. `Esc` and then `3`, or a
  click, opens buffer 3. The channel list and `Ctrl-K` show the number of each buffer.
- `/query <nick>` starts a conversation. So does `d` on the profile of a nick.
- A private message or a mention gives a desktop notification (OSC 777), if the terminal supports it.
  foot shows it when its window has no focus. `notify = false` in `[ui]` stops them, and
  `notify_private` and `notify_mentions` stop one kind. The `F1` page has the same switches.

## Finding things

| Key | Action |
| --- | --- |
| `Ctrl-K` | Jump to a buffer. Type a part of its name: the letters that match light up, and `malmo` finds `malmö`. |
| `Ctrl-F` | Search the open buffer. `Tab` searches all buffers. `Enter` or a click jumps to the message. |
| `Alt-L`, or `Tab` twice in `Ctrl-F` | Search the links of all buffers, by a part of the title, the address or the nick. With no text it lists the newest links. `Enter` shows the details. |
| `Ctrl-O` | Put letters on the links, images and videos on the screen. Type the letters to open one, with a capital letter for the browser. `Enter` opens the newest link. |
| `Ctrl-N` / `Ctrl-P`, `Alt-Down` / `Alt-Up` | Next / previous buffer |
| `Esc` then `1` .. `0`, or `Alt-1` .. `Alt-0` | Buffer 1 to 10, with the numbers of WeeChat |
| `Alt-U` | Show only the links of the nick before the cursor. `Esc` shows all again. |
| `Alt-H` | Hide the open buffer. The `F1` page shows it again. |

![The search of the links](screens/search.png)

### Channels of a network

`/list` opens the channels of the network. A click joins one. Type a word to filter them, `s:users`
to put the largest at the bottom, or `*` to show all again.

On a large network, ask for less: `/list >100` gives only the channels with more than 100 users
(Libera.Chat and most others take this). WeeChat can stop for many seconds while it reads a list of
tens of thousands of channels.

## Links, images and video

tjattui downloads a preview for the newest links of the open buffer.

- **Web pages** get a card with the site, the title, the text and a picture.
- **Images** show in the chat in three sizes. The link itself is hidden.
- **Video sites** (YouTube, Vimeo, Twitch, Streamable, Dailymotion, TikTok and `v.redd.it`) get a card
  with the author, the length, the views and the date. They open in mpv.
- **Video files** play muted in the chat.

The previews stay on the disk for at most 30 days, so the next start does not download them again.

A click on a card in the links panel opens its details, with the messages that posted the link and
their replies:

| Key | Action |
| --- | --- |
| `o`, `Enter` | Open the link |
| `y` | Copy the link |
| `1` .. `5` | Jump to that message |

A click on an image opens it in full size:

| Key | Action |
| --- | --- |
| `Left` / `Right` | The other images of the buffer |
| `o` | Open it in the browser |
| `Esc` | Close |

A click on a video file plays it. A second click shows it full screen:

| Key | Action |
| --- | --- |
| `Alt-V` | Full screen |
| `Alt-P`, or `Space` in full screen | Pause |
| `m` in full screen | Open it in mpv, with sound |
| `Esc` | Leave the full screen, then stop |

Links come from other people, so previews never go to private addresses.
[Privacy](../README.md#privacy) tells you what the sites see, and how to stop all previews.

## Pages

A page takes the place of the chat. `Esc` goes back.

**Daily stats (`F7`).** The messages, people, words and links of a day, its hours, a leaderboard, who
talks when, the top words and the most mentioned nicks. `Left` and `Right` go to other days. A click
on a nick opens its profile.

![The daily stats of a channel](screens/daily.png)

**Profile (a click on a nick).** The rank of the nick, its numbers, when it talks in the week, who it
talks with, its top words and its buffers. Below are its messages, links and images. On a network with
IRCv3 it also shows the account that the nick is logged in to, and if it is away. So does the small card
of a nick under the mouse, and the nick list shows a nick that is away in gray.

| Key | Action |
| --- | --- |
| `Tab` | Messages, links or images |
| `l` | Show only its links in the sidebar |
| `m` | Put the nick in the input |
| `d` | Open a private conversation |

![The profile of a nick](screens/profile.png)

**Gallery (`Alt-G`).** All images of the buffer as tiles.

![The gallery of all images](screens/gallery.png)

## Settings

`F1` opens the settings and the list of keys. A change applies at once and goes to `config.toml`.

| Section | What you can change |
| --- | --- |
| layout | Minimal mode, the channel list and its width, the stat row |
| sidebar | The sidebar and its width, the panels and their order, the images in a row |
| messages | The style, the timestamps, joins and parts, the space between speakers, the nick column |
| previews | All previews, only those of videos, the image size, the links of images |
| alerts | Desktop notifications, each kind of them, the glow of mentions |
| look | The theme, the icons, the animations, the name and the icon in the header |
| buffers | Which buffers show |
| ignored | The nicks that do not show |

`Tab` goes to the next section, `Up` and `Down` to a row. `Left`, `Right` and `Enter` change it. The
mouse works too.

![The settings page](screens/settings.png)

When you edit `config.toml` by hand, tjattui reads it again at once.

## Themes and look

`F6` opens the picker with a live preview, and `F8` takes a random theme.

- Dark and soft: `catppuccin-macchiato`, `catppuccin-mocha`, `tokyo-night`, `rose-pine`, `gruvbox`,
  `nord`, `dracula`, `grafana`
- Pink: `tjattis` (the default), `bubblegum`
- Neon: `neonwire`, `ghostmesh`, `datahaven`, `koinull`, `synapse`
- Light: `catppuccin-latte`, `sakura`

The `[theme]` table of the config makes your own theme. It shows as `nixos` in the picker.

- New lines, pages and notices have short animations. `effects = false` turns them off.
- With no Nerd Font, `nerd_icons = false` gives plain signs.
- Small text keeps a good contrast in each theme.

## Mouse

| Do this | To |
| --- | --- |
| Click a buffer, link, image, video or nick | Open it |
| Click the topic | See its history and edit it |
| Rest on a nick | See a small card with its rank and its last message |
| Double click a message | Reply to it |
| Right click a message | Copy the whole message |
| Drag in the chat | Select text and copy it (OSC 52) |
| Drag the edge of a column | Change its width |
| `Shift` and drag | Use the selection of the terminal |

## Connection and security

- tjattui connects over `tcp://`, `tls://`, `ws://` and `wss://`. [Connect to a relay](relay.md) shows
  each way.
- `tjattui setup` finds a WeeChat on the same machine, tests the address and the password, and writes
  the config.
- A self-signed certificate works. The setup shows its fingerprint and asks you once.
- The password goes out as a salted hash, if the relay allows one. It is never in `config.toml`.
- After a lost connection, tjattui connects again by itself.
- An error names its cause. [Troubleshooting](troubleshooting.md) has each one.

What does not work yet: TOTP, and logs that are older than the memory of WeeChat.

## All keys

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
