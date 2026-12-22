# IRCv3 in tjattui

Status: all parts are done.

## Goal

A modern chat on IRC: real reactions, replies and typing, with no script in WeeChat. On a network
without IRCv3 tags all of today's functions stay the same.

## What WeeChat gives us

tjattui speaks to WeeChat and not to the IRC server, so WeeChat sets the limit. This was read in
the source of WeeChat 4.10.6 and tested with Ergo 2.19.1.

| IRCv3 | In WeeChat | For tjattui |
| --- | --- | --- |
| `message-tags`, `msgid` | Each tag of a message is a line tag: `irc_tag_msgid=...`, `irc_tag_+draft/reply=...`. A `,` in a value becomes `;`. | Read them from `tags_array`. |
| `TAGMSG` (reactions, typing) | Only `+typing` is read, for its own bar. The rest is dropped, and nothing goes to the relay. | A trigger hands them over, see below. |
| Send with tags | `/quote @<tags> TAGMSG #chan` works, also with emoji. | Send reactions, replies and typing. |
| `echo-message` | Supported. The own message comes back with its `msgid`. | We can react and reply to our own messages. |
| `draft/multiline`, `batch` | Supported. | One message for a long text, where the server has it. |
| `account-tag`, `away-notify`, `setname`, `chghost` | Supported. | The account and the away state on the profile page. |
| `chathistory`, `read-marker`, `message-redaction` | Not in WeeChat. | Not possible now. |

All of these are on by default (`irc.server_default.capabilities` is `*`).

## The trigger

WeeChat has the trigger plugin built in. One trigger on the signal `*,irc_in2_tagmsg` prints each
`TAGMSG` as a line in a buffer of its own, `tjattui`. The client reads the lines, hides the buffer
and never counts it as unread.

- WeeChat splits the commands of a trigger before it puts the data in (`trigger-callback.c`), so
  the text of other people cannot run a command.
- tjattui changes the WeeChat of the user only after a yes: a question in `tjattui setup`, and a row
  on the F1 page that also removes the trigger. The README shows the command for a user who wants
  to do it by hand.
- Without the trigger, tjattui still sends reactions and shows replies. It does not see the
  reactions of others and the typing.

## Parts, in this order

Each part is of use without the next one.

1. **Replies (done).** Read `msgid` and `+draft/reply`. A reply shows a quiet quote row with the nick and
   the start of the message; a click jumps to it. A key on a message starts a reply.
2. **Reactions (done).** The trigger, `+draft/react` and `+draft/unreact` as chips. A click on a chip or a
   small emoji picker sends a real reaction. On a network without tags the client sends the text
   form `nick: <emoji>` as today.
3. **Typing (done).** "kim is typing" in the line above the input. Sending our own typing is off by
   default, because it tells others when we write. At most one message each 3 s, as the spec says.
4. **People (done).** The account and the away state on the hover card and the profile page.
5. **Multiline (done).** A message with line breaks goes out as one, and shows in rows. The `✂` mark of a
   long line stays: WeeChat makes a batch only from a text with line breaks.

## Rules

- A `msgid` is for one buffer. An unknown `msgid` in a reply shows "an older message".
- A reaction for an unknown message is dropped. A nick counts once for each emoji.
- Tag values come from other people: take out control codes, and limit a reaction to one short
  text (at most 3 emoji), as `react.rs` does now.
- A tag is escaped when it is sent (`;`, space, `\`, CR and LF, see the message-tags spec).

## Tests

- Unit tests for the tags, the escape, the reactions and the reply rows.
- The end to end test uses ngircd, which has no message tags, and Ergo, which has them.

Specs: https://ircv3.net/specs/extensions/message-tags,
https://ircv3.net/specs/client-tags/reply, https://ircv3.net/specs/client-tags/react,
https://ircv3.net/specs/client-tags/typing
