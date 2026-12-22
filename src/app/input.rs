// The input line: sending, replies, Tab, the history and pastes.
use super::*;
use crate::react::{React, Tagmsg};
use unicode_segmentation::UnicodeSegmentation;

impl App {
    // The relay task drops the commands of a lost connection, and a new one has no buffers before
    // the first answer. Until then a text stays in its field.
    pub(super) fn ready(&self) -> bool {
        matches!(self.conn, Conn::Up(_)) && self.buffer().is_some()
    }

    pub(super) fn submit(&mut self) {
        let secret = self.secret_from().is_some();
        let text = std::mem::take(&mut self.input);
        self.cursor = 0;
        self.scroll = 0;
        if text.trim().is_empty() {
            return;
        }
        if text.trim() == "/quit" {
            self.quit = true;
            return;
        }
        if !self.ready() {
            self.cursor = text.chars().count();
            self.input = text;
            self.toast("not connected, the message is not sent");
            return;
        }
        if !secret && self.history.last() != Some(&text) {
            self.history.push(text.clone());
        }
        self.hist = None;
        // The message ends the typing for the others.
        self.typed = None;
        // An answer of only emoji is a reaction.
        if let Some(r) = self.reply.clone()
            && crate::react::emojis(text.trim()).is_some()
        {
            self.react(r, text.trim().to_string(), true);
            return;
        }
        if let Some(b) = self.buffer() {
            let mut text = text.trim_matches('\n').to_string();
            if is_command(&text) || !b.multiline {
                text = text.replace('\n', " ");
            }
            let line = match &self.reply {
                Some(r) => answer(b, r, &text),
                None => text.clone(),
            };
            self.send(format!("input {} {line}", b.ptr));
            self.follow = opens(&text).map(|(server, name)| Follow {
                server: server.unwrap_or_else(|| b.server.clone()),
                name,
                sent: std::time::Instant::now(),
            });
            self.follow_opened();
            if is_command(&text) {
                self.state.asked = Some(std::time::Instant::now());
            } else {
                self.reply = None;
            }
        }
    }

    // Where a password starts in the input, as a byte index.
    pub fn secret_from(&self) -> Option<usize> {
        let service = self
            .buffer()
            .is_some_and(|b| b.kind == "private" && b.name().eq_ignore_ascii_case("nickserv"));
        secret_from(&self.input, service)
    }

    pub(super) fn line_break(&mut self) {
        if self.buffer().is_some_and(|b| b.multiline) {
            insert_text(&mut self.input, &mut self.cursor, "\n");
        } else {
            self.toast("this network has no messages with line breaks");
        }
    }

    // Tells the others that you type, if you want that. Only a network with message tags takes it,
    // and there each message has an id. An old notice ends after 6 s, so a new one goes out each 5 s.
    pub(super) fn tell_typing(&mut self) {
        let Some(b) = self.buffer() else { return };
        let tags = matches!(b.kind.as_str(), "channel" | "private")
            && b.lines.iter().rev().any(|l| l.id.is_some());
        if !self.ui.send_typing || !tags || !self.ready() {
            return;
        }
        let text = !self.input.trim().is_empty() && !is_command(&self.input);
        let last = self.typed.as_ref().filter(|(ptr, _)| *ptr == b.ptr);
        let state = match last {
            Some(_) if !text => "done",
            Some((_, at)) if at.elapsed().as_secs() < 5 => return,
            None if !text => return,
            _ => "active",
        };
        let ptr = b.ptr.clone();
        self.send(format!(
            "input {ptr} /quote @+typing={state} TAGMSG {}",
            b.channel
        ));
        self.typed = text.then(|| (ptr, std::time::Instant::now()));
    }

    // Opens the buffer of the last /query or /join, once WeeChat has made it.
    pub(super) fn follow_opened(&mut self) {
        let Some(Follow { server, name, sent }) = &self.follow else {
            return;
        };
        if sent.elapsed().as_secs() >= 15 {
            self.follow = None;
            return;
        }
        let full = self
            .state
            .buffers
            .iter()
            .filter(|b| b.server == *server)
            .find(|b| match b.kind.as_str() {
                "private" | "channel" => b.name().eq_ignore_ascii_case(name),
                kind => kind == "list" && name == "/list",
            })
            .map(|b| b.full_name.clone());
        if let Some(full) = full {
            self.select(full);
        }
    }

    // A click on a channel of the /list buffer.
    pub(super) fn join_from_list(&mut self, line: usize) {
        let Some(b) = self.buffer() else { return };
        let row = b.lines[line].message.split_whitespace().next();
        let Some(name) = row.filter(|n| n.starts_with(['#', '&', '+', '!'])) else {
            return;
        };
        let follow = Follow {
            server: b.server.clone(),
            name: name.to_string(),
            sent: std::time::Instant::now(),
        };
        self.send(format!("input {} /join -server {} {name}", b.ptr, b.server));
        self.follow = Some(follow);
        self.follow_opened();
    }

    // Tab: a command at the start, :name for an emoji, else a nick. Tab again gives the next
    // match in place of the last one.
    pub(super) fn complete(&mut self) {
        let end = byte_at(&self.input, self.cursor);
        if let Some(c) = self.comp.as_mut()
            && c.start + c.len == end
            && c.choices.len() > 1
        {
            c.idx = (c.idx + 1) % c.choices.len();
            let next = c.choices[c.idx].clone();
            let (start, len) = (c.start, c.len);
            c.len = next.len();
            self.input.replace_range(start..start + len, &next);
            self.cursor = self.input[..start + next.len()].chars().count();
            return;
        }
        let start = self.input[..end].rfind(' ').map_or(0, |i| i + 1);
        let word = self.input[start..end].to_lowercase();
        if word.is_empty() {
            return;
        }
        let choices: Vec<String> = if start == 0 && word.starts_with('/') {
            crate::emoji::COMMANDS
                .iter()
                .filter(|c| c.starts_with(&word))
                .map(|c| format!("{c} "))
                .collect()
        } else if let Some(name) = word.strip_prefix(':') {
            crate::emoji::starting(name)
                .into_iter()
                .map(String::from)
                .collect()
        } else {
            let suffix = if start == 0 { ": " } else { " " };
            self.buffer()
                .map(|b| {
                    b.nicks
                        .iter()
                        .filter(|n| n.name.to_lowercase().starts_with(&word))
                        .map(|n| format!("{}{suffix}", n.name))
                        .collect()
                })
                .unwrap_or_default()
        };
        let Some(first) = choices.first().cloned() else {
            return;
        };
        self.input.replace_range(start..end, &first);
        self.cursor = self.input[..start + first.len()].chars().count();
        self.comp = Some(Completion {
            start,
            len: first.len(),
            choices,
            idx: 0,
        });
    }

    // A typed ":name:" becomes its emoji.
    pub(super) fn emoji_code(&mut self) {
        let end = byte_at(&self.input, self.cursor);
        let start = self.input[..end].rfind(' ').map_or(0, |i| i + 1);
        let word = &self.input[start..end];
        if let Some(name) = word.strip_prefix(':').and_then(|w| w.strip_suffix(':'))
            && let Some(e) = crate::emoji::get(&name.to_lowercase())
        {
            self.input.replace_range(start..end, e);
            self.cursor = self.input[..start + e.len()].chars().count();
        }
    }

    // The word before the cursor selects the nick of the links panel. No word clears it.
    pub(super) fn filter_word(&mut self) {
        let end = byte_at(&self.input, self.cursor);
        let start = self.input[..end].trim_end().rfind(' ').map_or(0, |i| i + 1);
        let word = self.input[start..end].trim().trim_end_matches([':', ',']);
        self.nick_filter = (!word.is_empty()).then(|| {
            self.buffer()
                .and_then(|b| b.nicks.iter().find(|n| n.name.eq_ignore_ascii_case(word)))
                .map_or_else(|| word.to_string(), |n| n.name.clone())
        });
    }

    pub(super) fn recall(&mut self, older: bool) {
        let n = self.history.len();
        let next = match (self.hist, older) {
            (None, true) if n > 0 => Some(n - 1),
            (Some(i), true) => Some(i.saturating_sub(1)),
            (Some(i), false) if i + 1 < n => Some(i + 1),
            _ => None,
        };
        if next.is_none() && self.hist.is_none() {
            return;
        }
        if self.hist.is_none() {
            self.draft = self.input.clone();
        }
        self.hist = next;
        self.input = match next {
            Some(i) => self.history[i].clone(),
            None => std::mem::take(&mut self.draft),
        };
        self.cursor = self.input.chars().count();
    }

    // The topic becomes editable in its popup; Enter sends it as /topic.
    pub(super) fn start_topic_edit(&mut self) {
        let topic = self
            .buffer()
            .map(|b| b.title.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let n = topic.chars().count();
        self.topic_edit = Some((topic, n));
    }

    pub(super) fn send_topic(&mut self) {
        if !self.ready() {
            self.toast("not connected, the topic is not sent");
            return;
        }
        let text = self.topic_edit.take().map_or_else(String::new, |t| t.0);
        let topic = match text.trim() {
            "" => "-delete",
            t => t,
        };
        // The channel goes first, as a topic can start with the name of another.
        if let Some(b) = self.buffer() {
            self.send(format!("input {} /topic {} {topic}", b.ptr, b.channel));
        }
        self.toast("topic sent");
        self.topic_view = false;
    }

    pub(super) fn reply_to(&mut self, i: usize) {
        let Some(l) = self.buffer().and_then(|b| b.lines.get(i)) else {
            return;
        };
        if let (Kind::Msg | Kind::Action, Some(nick)) = (l.kind, l.nick.clone()) {
            self.reply = Some(Reply {
                nick,
                time: l.time,
                text: l.message.clone(),
                id: l.id.clone(),
            });
        }
    }

    // A reaction, from a click or typed as a reply. The network can block it and gives no error,
    // so WeeChat says first what the network denies.
    pub(super) fn react(&mut self, to: Reply, text: String, typed: bool) {
        let Some(b) = self.buffer() else { return };
        let same = |r: &Reply| r.id == to.id && r.nick == to.nick;
        let done = self.reply.as_ref().is_some_and(same);
        if to.id.is_none() || !echoes(b) {
            self.react_as_text(&to, &text, typed);
        } else if !self.ready() {
            self.toast("not connected, the reaction is not sent");
        } else {
            let ask = format!(
                "(tagdeny) info irc_server_isupport_value {},CLIENTTAGDENY",
                b.server
            );
            let buffer = b.ptr.clone();
            self.send(ask);
            self.pending.push_back(Pending {
                buffer,
                to,
                text,
                typed,
            });
        }
        if done {
            self.reply = None;
        }
    }

    // The answer to the question of the oldest reaction that waits.
    pub(super) fn on_tagdeny(&mut self, deny: &str) {
        let Some(p) = self.pending.pop_front() else {
            return;
        };
        // The user can be in a different buffer now, and a click there must not change its input.
        let here = self.buffer().is_some_and(|b| b.ptr == p.buffer);
        if crate::react::denied(deny) {
            if here {
                self.react_as_text(&p.to, &p.text, p.typed);
            } else {
                self.toast("this network blocks reactions, it is not sent");
            }
            return;
        }
        let Some((b, id)) = self.state.get(&p.buffer).zip(p.to.id) else {
            return;
        };
        let (ptr, server, target, me) = (
            b.ptr.clone(),
            b.server.clone(),
            b.channel.clone(),
            b.me.clone(),
        );
        for emoji in crate::react::emojis(&p.text).unwrap_or_default() {
            let react = React {
                id: id.clone(),
                emoji,
                nick: me.clone(),
            };
            let on = self
                .state
                .get(&ptr)
                .is_some_and(|b| !b.reacts.contains(&react));
            self.send(format!(
                "input {ptr} /quote @+draft/{}={};+draft/reply={} TAGMSG {target}",
                if on { "react" } else { "unreact" },
                escape_tag(&react.emoji),
                escape_tag(&id),
            ));
            // It shows at once. The echo of the server changes nothing.
            self.state.on_tagmsg(Tagmsg {
                server: server.clone(),
                target: target.clone(),
                nick: me.clone(),
                on,
                react: Some(react),
            });
        }
    }

    // A network without reactions gets the text "<nick>: <emoji>". A click only writes it.
    fn react_as_text(&mut self, to: &Reply, text: &str, typed: bool) {
        let Some(b) = self.buffer() else { return };
        if typed {
            self.send(format!("input {} {}", b.ptr, answer(b, to, text)));
        } else {
            self.comp = None;
            self.input = format!("{}: {text}", to.nick);
            self.cursor = self.input.chars().count();
        }
    }

    // Replies to the newest message of another nick, then to the one before it.
    pub(super) fn reply_older(&mut self) {
        let Some(b) = self.buffer() else { return };
        let (_, hidden) = crate::react::reactions(b);
        let from = self.reply.as_ref().and_then(|r| {
            let at = |l: &Line| l.time == r.time && l.message == r.text;
            b.lines.iter().rposition(at)
        });
        let older = (0..from.unwrap_or(b.lines.len())).rev().find(|i| {
            let l = &b.lines[*i];
            matches!(l.kind, Kind::Msg | Kind::Action) && !l.own && !hidden.contains(i)
        });
        if let Some(i) = older {
            self.reply_to(i);
            self.jump = self.reply.as_ref().map(|r| (r.time, r.text.clone()));
        }
    }

    // A paste is one text in the field that is open, and it never sends a message. Only the input
    // of a network with multiline messages keeps the line breaks.
    pub fn on_paste(&mut self, text: &str) {
        let lines: String = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\t', " ")
            .chars()
            .filter(|c| *c == '\n' || !c.is_control())
            .collect();
        let text = lines.replace('\n', " ");
        if let Some(s) = self.editing.as_mut().filter(|_| self.settings.is_some()) {
            s.push_str(&text);
        } else if let Some(s) = self.switcher.as_mut() {
            s.query.push_str(&text);
            s.sel = 0;
        } else if let Some(s) = self.search.as_mut() {
            s.query.push_str(&text);
            s.sel = 0;
        } else if let Some((s, cursor)) = self.topic_edit.as_mut() {
            insert_text(s, cursor, &text);
        } else if !self.popup_open()
            && self.settings.is_none()
            && self.viewer.is_none()
            && self.hint.is_none()
            && !self.video_full
            && self.view() == "chat"
        {
            self.comp = None;
            let text = match self.buffer() {
                Some(b) if b.multiline => lines.trim_end_matches('\n'),
                _ => &text,
            };
            insert_text(&mut self.input, &mut self.cursor, text);
        }
    }
}

// The byte of a cursor that counts chars.
fn byte_at(s: &str, cursor: usize) -> usize {
    s.char_indices().nth(cursor).map_or(s.len(), |(i, _)| i)
}

pub(super) fn insert_text(s: &mut String, cursor: &mut usize, text: &str) {
    s.insert_str(byte_at(s, *cursor), text);
    *cursor += text.chars().count();
}

// The keys that edit a text, for the input line and the topic.
pub(super) fn edit_text(s: &mut String, cursor: &mut usize, k: &KeyEvent) {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let at = byte_at(s, *cursor);
    let (before, after) = s.split_at(at);
    // An emoji can be more than one char, but it is one step.
    let left = at - before.graphemes(true).next_back().map_or(0, str::len);
    let right = at + after.graphemes(true).next().map_or(0, str::len);
    let word_left = before.trim_end().rfind(' ').map_or(0, |i| i + 1);
    let gap = after.len() - after.trim_start().len();
    let word_right = after[gap..].find(' ').map_or(s.len(), |i| at + gap + i);
    let (to, cut) = match k.code {
        KeyCode::Left if ctrl || alt => (word_left, false),
        KeyCode::Right if ctrl || alt => (word_right, false),
        KeyCode::Char('b') if alt => (word_left, false),
        KeyCode::Char('f') if alt => (word_right, false),
        KeyCode::Left => (left, false),
        KeyCode::Right => (right, false),
        KeyCode::Home => (0, false),
        KeyCode::End => (s.len(), false),
        KeyCode::Char('a') if ctrl => (0, false),
        KeyCode::Char('e') if ctrl => (s.len(), false),
        KeyCode::Char('u') if ctrl => (0, true),
        KeyCode::Char('w') if ctrl => (word_left, true),
        KeyCode::Backspace if ctrl || alt => (word_left, true),
        KeyCode::Backspace => (left, true),
        KeyCode::Delete => (right, true),
        KeyCode::Char(c) if !ctrl && !alt => {
            s.insert(at, c);
            *cursor += 1;
            return;
        }
        _ => return,
    };
    if cut {
        s.drain(to.min(at)..to.max(at));
    }
    let to = if cut { to.min(at) } else { to };
    *cursor = s[..to].chars().count();
}

// "//text" is the text "/text", as in WeeChat.
fn is_command(text: &str) -> bool {
    text.starts_with('/') && !text.starts_with("//")
}

// The commands that WeeChat also hides (its trigger cmd_pass), /set of a password, and what you type
// to NickServ in its own buffer.
pub(super) fn secret_from(text: &str, service: bool) -> Option<usize> {
    let low = text.to_ascii_lowercase();
    let words: Vec<&str> = low.split_whitespace().collect();
    let n = match words[..] {
        ["/oper", _, _, ..] | ["/quote", "pass", ..] => 2,
        ["/secure", "passphrase" | "decrypt", ..] => 2,
        ["/secure", "set", ..] => 3,
        ["/set", key, ..] if key.contains("pass") => 2,
        _ => {
            let to = match words[..] {
                [
                    "/msg" | "/m" | "/query" | "/q",
                    "-server",
                    _,
                    "nickserv",
                    ..,
                ] => 4,
                ["/msg" | "/m" | "/query" | "/q" | "/quote", "nickserv", ..] => 2,
                _ if service => 0,
                _ => return None,
            };
            to + match words[to..] {
                ["identify" | "id" | "register", ..] => 1,
                ["set", "password", ..] => 2,
                ["ghost" | "release" | "regain" | "recover" | "setpass", ..] => 2,
                _ => return None,
            }
        }
    };
    let word = words.get(n)?;
    // Both are slices of `low`, which has the same byte indexes as `text`.
    Some(word.as_ptr() as usize - low.as_ptr() as usize)
}

// The value of a message tag (https://ircv3.net/specs/extensions/message-tags#escaping-values).
fn escape_tag(v: &str) -> String {
    v.chars().fold(String::new(), |mut s, c| {
        match c {
            ';' => s.push_str("\\:"),
            ' ' => s.push_str("\\s"),
            '\\' => s.push_str("\\\\"),
            '\r' => s.push_str("\\r"),
            '\n' => s.push_str("\\n"),
            _ => s.push(c),
        }
        s
    })
}

// WeeChat shows what /quote sends only when the server echoes it. An echo has an id, but WeeChat
// loses the id of a message with line breaks (irc_batch_process_multiline).
fn echoes(b: &Buffer) -> bool {
    let plain = |l: &&Line| l.own && l.kind == Kind::Msg && !l.message.contains('\n');
    let mine = b.lines.iter().rev().find(plain);
    mine.is_none_or(|l| l.id.is_some()) && !b.channel.is_empty()
}

// The input for WeeChat that answers a message. In a channel the text names the nick, for the
// clients that do not show replies.
pub(super) fn answer(b: &Buffer, r: &Reply, text: &str) -> String {
    if is_command(text) {
        return text.to_string();
    }
    let named = b.kind != "private" && crate::model::strip_me(text, &r.nick) == text;
    let text = if named {
        format!("{}: {}", r.nick, text.strip_prefix('/').unwrap_or(text))
    } else {
        text.to_string()
    };
    match &r.id {
        // WeeChat puts the tag on each line, where the server drops it.
        Some(id) if echoes(b) && !text.contains('\n') => format!(
            // Both names of the tag, as some networks let only one through.
            "/quote @+draft/reply={0};+reply={0} PRIVMSG {1} :{2}",
            escape_tag(id),
            b.channel,
            if named {
                &text
            } else {
                text.strip_prefix('/').unwrap_or(&text)
            }
        ),
        _ => text,
    }
}

// The server (from -server) and the name of the buffer that a /query or a /join opens. /q and
// /j are the default aliases of WeeChat. Of a list of names, the first one opens.
pub(super) fn opens(text: &str) -> Option<(Option<String>, String)> {
    let mut words = text.split_whitespace();
    let cmd = words.next()?.to_lowercase();
    if !["/query", "/q", "/join", "/j", "/list"].contains(&cmd.as_str()) {
        return None;
    }
    let mut server = None;
    if cmd == "/list" {
        let args: Vec<&str> = words.collect();
        return match args[..] {
            ["-server", server, ..] => Some((Some(server.into()), cmd)),
            [a, ..] if a.starts_with('-') => None,
            _ => Some((None, cmd)),
        };
    }
    while let Some(w) = words.next() {
        match w {
            "-server" => server = Some(words.next()?.to_string()),
            "-noswitch" => return None,
            _ => {
                let name = w.split(',').next().filter(|n| !n.is_empty())?;
                let bare = cmd.starts_with("/j") && !name.starts_with(['#', '&', '+', '!']);
                let name = if bare {
                    format!("#{name}")
                } else {
                    name.to_string()
                };
                return Some((server, name));
            }
        }
    }
    None
}
