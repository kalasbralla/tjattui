# Made-up chat for the README pictures (scripts/screens.sh). Each name is made up.
import time

import weechat

weechat.register("tjattui_seed", "tjattui", "1.0", "MIT", "Made-up chat for the README pictures", "", "")

ME = "robin"
NOW = int(time.time())
OPS = {"ada", "cleo"}


def buffer(name, kind, title, nicks=()):
    b = weechat.buffer_new(name, "", "", "", "")
    weechat.buffer_set(b, "short_name", name)
    weechat.buffer_set(b, "title", title)
    weechat.buffer_set(b, "localvar_set_type", kind)
    weechat.buffer_set(b, "localvar_set_server", "demo")
    weechat.buffer_set(b, "localvar_set_nick", ME)
    weechat.buffer_set(b, "highlight_words", ME)
    if nicks:
        weechat.buffer_set(b, "nicklist", "1")
        for n in nicks:
            weechat.nicklist_add_nick(b, "", n, "", "@" if n in OPS else "", "lightgreen", 1)
    return b


def say(b, ago, nick, text):
    tags = "irc_privmsg,notify_message,nick_%s,log1" % nick
    if nick == ME:
        tags = "irc_privmsg,self_msg,no_highlight,notify_none,nick_%s,log1" % nick
    weechat.prnt_date_tags(b, NOW - ago * 60, tags, "%s\t%s" % (nick, text))


def event(b, ago, nick, tag, prefix, text):
    weechat.prnt_date_tags(b, NOW - ago * 60, "%s,nick_%s,log4" % (tag, nick), "%s\t%s" % (prefix, text))


ALL = ["ada", "bo", "cleo", "dax", "eli", "fern", "gus", "hana", "ivo", "juno", "kai", "lux", "mira", "nox", "otto", ME]

server = buffer("demo", "server", "demo IRC network")
weechat.prnt_date_tags(server, NOW - 300 * 60, "", "--\tWelcome to the demo network, %s" % ME)

t = buffer("#terminals", "channel", "terminal craft: sixel, kitty graphics, tiny fonts | be kind", ALL)
event(t, 300, "cleo", "irc_topic", "--", "cleo has changed topic for #terminals to \"terminal craft: sixel, kitty graphics, tiny fonts | be kind\"")
event(t, 260, "bo", "irc_join", "-->", "bo (~bo@demo) has joined #terminals")
event(t, 255, "eli", "irc_join", "-->", "eli (~eli@demo) has joined #terminals")
say(t, 240, "ada", "morning! anyone tried the new foot release?")
say(t, 238, "bo", "yes, sixel scrolling is so smooth now")
say(t, 237, "ada", "bo: 😍")
say(t, 200, "cleo", "my desk this morning https://picsum.photos/id/1015/800/500")
say(t, 199, "dax", "cleo: that view!")
say(t, 198, "eli", "cleo: 🔥")
say(t, 197, "fern", "cleo: 🔥")
say(t, 190, "kai", "mine from the weekend https://picsum.photos/id/1039/600/600")
say(t, 185, "lux", "the road up there https://picsum.photos/id/1018/600/600")
say(t, 170, "fern", "current mood https://picsum.photos/id/1025/600/600")
say(t, 160, "mira", "market day https://picsum.photos/id/1080/600/600")
say(t, 150, "gus", "wrote a tiny sparkline widget, the docs helped a lot https://ratatui.rs/")
say(t, 148, ME, "nice, the examples there are great")
say(t, 120, "hana", "is there a good guide for the weechat relay? https://weechat.org/")
say(t, 118, "cleo", "hana: /relay add weechat 9000, set a password, done")
say(t, 117, "hana", "cleo: 🙏")
event(t, 100, "otto", "irc_part", "<--", "otto (~otto@demo) has left #terminals")
say(t, 60, "ivo", "%s: can you look at the image previews in tmux?" % ME)
say(t, 58, ME, "ivo: on it, after lunch")
say(t, 30, "juno", "puppy break https://picsum.photos/id/237/600/600")
say(t, 29, "kai", "juno: 🐶")
say(t, 28, "lux", "juno: 🐶")
say(t, 27, ME, "juno: ❤️")
say(t, 12, "mira", "a new rust release is out https://www.rust-lang.org/")
say(t, 5, "nox", "anyone up for a code review later?")
say(t, 2, "otto", "sure, after lunch")

r = buffer("#rust-help", "channel", "ask your rust questions, paste code in a pastebin", ["ada", "gus", "mira", "nox", ME])
say(r, 90, "nox", "why does the borrow checker hate my linked list")
say(r, 88, "mira", "nox: it does not hate you, it hates shared mutable state")
say(r, 40, "gus", "this mountain has the same energy as a lifetime error https://picsum.photos/id/1043/800/500")

c = buffer("#coffee", "channel", "the place for everything else", ["bo", "fern", "kai", ME])
say(c, 70, "fern", "oat or regular?")
say(c, 69, "kai", "fern: regular, always")

k = buffer("kim", "private", "kim")
say(k, 20, "kim", "hey, are you at the meetup on friday?")
say(k, 18, ME, "yes! see you there")


# /demo_pm <nick> <text>: a private message from <nick>, as IRC gives it. Tests send it with the
# FIFO of WeeChat. A new nick opens a new private buffer.
def demo_pm(data, buf, args):
    nick, _, text = args.partition(" ")
    b = weechat.buffer_search("python", nick) or buffer(nick, "private", nick)
    weechat.prnt_date_tags(b, 0, "irc_privmsg,notify_private,nick_%s,log1" % nick, "%s\t%s" % (nick, text))
    return weechat.WEECHAT_RC_OK


weechat.hook_command("demo_pm", "A private message from a nick", "<nick> <text>", "", "", "demo_pm", "")
