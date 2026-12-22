# IRCv3 in tjattui

tjattui has replies, reactions, typing notices, accounts, away states and messages with line breaks, with
no script in WeeChat. Where a network has no tags for replies and reactions, it sends plain text. The table of
[what each network supports](features.md#what-each-network-supports) shows where you get what.

## What WeeChat gives us

tjattui speaks to WeeChat and not to the IRC server, so WeeChat sets the limit. The table is from the
source of WeeChat 4.10.6, and tested with Ergo 2.19.1 and Solanum.

| IRCv3 | In WeeChat | For tjattui |
| --- | --- | --- |
| `message-tags`, `msgid` | Each tag of a message is a line tag: `irc_tag_msgid=...`, `irc_tag_+draft/reply=...`. A `,` in a value becomes `;`. | Read them from `tags_array`. |
| `TAGMSG` (reactions, typing) | Only `+typing` is read, for its own bar. The rest is dropped, and nothing goes to the relay. | Two triggers hand them over, see below. |
| Send with tags | `/quote @<tags> TAGMSG #chan` works, also with emoji. | Send reactions, replies and typing. |
| `echo-message` | Supported. The own message comes back with its `msgid`. | Reactions and replies to your own messages work. |
| `draft/multiline`, `batch` | Supported. | A message with line breaks goes out as one. |
| `account-tag`, `away-notify`, `setname`, `chghost` | Supported. | The account and the away state on the card and the profile of a nick. |
| `chathistory`, `read-marker`, `message-redaction` | Not in WeeChat. | Not possible now. |

All of these are on by default (`irc.server_default.capabilities` is `*`).

## The triggers

WeeChat has the trigger plugin built in. Two triggers on the signal `*,irc_in2_tagmsg` print each
`TAGMSG` as a line in the hidden buffers `tjattui` (reactions) and `tjattui_typing`. The client reads the
lines and never counts them as unread.

- WeeChat splits the commands of a trigger before it puts the data in (`trigger-callback.c`), so
  the text of other people cannot run a command.
- tjattui changes the WeeChat of the user only after a yes: a question in `tjattui setup`, and a row
  on the F1 page that also removes the triggers. [Connect to a relay](relay.md#reactions-and-typing-of-others)
  has the commands for a user who wants to add them by hand.
- Without the triggers, tjattui still sends reactions and shows replies. It does not see the
  reactions of others and the typing.

## Features

- **Replies.** `msgid` and `+draft/reply`. A quiet row above the message shows the nick and the start of the
  message that it answers, and a click jumps there. The text also starts with the nick, for other clients.
- **Reactions.** `+draft/react` and `+draft/unreact`, as chips under the message. Where the server blocks them
  (`CLIENTTAGDENY`), the text `nick: <emoji>` goes out, and shows as a chip too.
- **Typing.** `+typing`. Your own typing is private until you turn it on. Then a notice goes out at most each
  5 seconds, because WeeChat waits between two messages to a server.
- **People.** The account and the away state, on the card and the profile of a nick.
- **Line breaks.** `draft/multiline`. WeeChat makes a batch only from a text with line breaks, so one very long
  line still goes out as more than one message.

## Rules

- A `msgid` is for one buffer. An unknown `msgid` in a reply shows "an older message".
- A reaction for an unknown message is dropped. A nick counts once for each emoji.
- Tag values come from other people: take out control codes, and limit a reaction to one short
  text (at most 3 emoji).
- A tag is escaped when it is sent (`;`, space, `\`, CR and LF, see the message-tags spec).

The end to end test runs against ngircd, which has no message tags, and Ergo, which has them.

## Specs

- [Message tags](https://ircv3.net/specs/extensions/message-tags)
- [Reply](https://ircv3.net/specs/client-tags/reply)
- [React](https://ircv3.net/specs/client-tags/react)
- [Typing](https://ircv3.net/specs/client-tags/typing)
- [Multiline](https://ircv3.net/specs/extensions/multiline)
