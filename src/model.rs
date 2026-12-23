use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, TimeZone};

use crate::proto::{self, Item, Message, Obj};
use crate::react::{self, React, Tagmsg};

const MAX_LINES: usize = 10_000;

pub fn local(time: i64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(time, 0).single()
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Msg,
    Action,
    Event,
    #[default]
    Other,
}

#[derive(Default, Debug, Clone)]
pub struct Line {
    pub time: i64,
    pub prefix: String,
    pub nick: Option<String>,
    pub message: String,
    pub urls: Vec<Range<usize>>,
    // The ranges of the message that have colors or attributes.
    pub paint: Vec<(Range<usize>, proto::Paint)>,
    pub kind: Kind,
    pub highlight: bool,
    pub own: bool,
    // A change of the topic (tag irc_topic).
    pub topic: bool,
    // The number of the line in WeeChat, or -1. In a buffer with free content it is the row.
    pub num: i64,
    // The IRCv3 message id, and the id of the message that this one replies to.
    pub id: Option<String>,
    pub reply: Option<String>,
    // The sender marks itself as a bot (https://ircv3.net/specs/extensions/bot-mode).
    pub bot: bool,
}

impl Line {
    // A message or a /me of a person.
    pub fn talk(&self) -> bool {
        matches!(self.kind, Kind::Msg | Kind::Action) && self.nick.is_some()
    }

    pub fn by(&self, nick: &str) -> bool {
        self.nick
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case(nick))
    }

    pub fn links(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.urls.iter().map(|r| &self.message[r.clone()])
    }
}

#[derive(Debug, Clone, Default)]
pub struct Nick {
    pub prefix: String,
    pub name: String,
    pub away: bool,
    // The answer to relay::account. Empty when it is not known or not logged in.
    pub account: String,
}

#[derive(Debug, Clone, Default)]
pub struct Buffer {
    pub ptr: String,
    // Your nick in this buffer (local variable "nick").
    pub me: String,
    // The IRC server (local variable "server").
    pub server: String,
    // The channel or the nick that a message goes to (local variable "channel").
    pub channel: String,
    pub number: i64,
    pub full_name: String,
    pub short_name: String,
    pub title: String,
    pub hidden: bool,
    pub kind: String,
    pub lines: Vec<Line>,
    pub nicks: Vec<Nick>,
    // The reactions from message tags, oldest first.
    pub reacts: Vec<React>,
    // Who types now, and until when that is true.
    pub typing: Vec<(String, Instant)>,
    // The network takes a message with line breaks. WeeChat sends only the first line elsewhere.
    pub multiline: bool,
    pub unread: usize,
    pub highlights: usize,
    // Lines pushed so far. The length stops at MAX_LINES, this does not.
    pub pushed: u64,
    // The lines are asked for, or the buffer is new and has none.
    pub asked: bool,
}

impl Buffer {
    // A line of a buffer that is not open: a mention or a private message (notify level 2)
    // is a highlight, a message (level 1) is unread.
    fn count(&mut self, line: &Line, level: i64) {
        if line.own {
            return;
        }
        if line.highlight || level >= 2 {
            self.highlights += 1;
        } else if level >= 1 {
            self.unread += 1;
        }
    }

    // Puts a line in the place of the line with its number.
    fn replace(&mut self, line: Line) -> bool {
        // A row of a /list is mostly at its own number, and a network has many thousands of them.
        if let Some(l) = self.lines.get_mut(line.num as usize)
            && l.num == line.num
        {
            *l = line;
            return true;
        }
        let old = self.lines.iter_mut().rev();
        match old.into_iter().find(|l| l.num >= 0 && l.num == line.num) {
            Some(l) => {
                *l = line;
                true
            }
            None => false,
        }
    }

    pub fn by_id(&self, id: &str) -> Option<&Line> {
        self.lines
            .iter()
            .rev()
            .find(|l| l.id.as_deref() == Some(id))
    }

    // A reply to one of your messages is a mention, also without your nick in it.
    fn answers_me(&self, line: &Line) -> bool {
        !line.own
            && line
                .reply
                .as_deref()
                .and_then(|id| self.by_id(id))
                .is_some_and(|p| p.own)
    }

    pub fn nick(&self, name: &str) -> Option<&Nick> {
        self.nicks
            .iter()
            .find(|n| n.name.eq_ignore_ascii_case(name))
    }

    // The topic in one line.
    pub fn topic(&self) -> String {
        self.title.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    pub fn name(&self) -> &str {
        if self.short_name.is_empty() {
            &self.full_name
        } else {
            &self.short_name
        }
    }

    fn push(&mut self, line: Line) {
        // In a buffer with free content (as /fset) a row is drawn again, or comes in between.
        if line.num >= 0 && self.lines.last().is_some_and(|l| l.num >= line.num) {
            if !self.replace(line.clone()) {
                let at = self.lines.partition_point(|l| l.num < line.num);
                self.lines.insert(at, line);
            }
            return;
        }
        self.lines.push(line);
        self.pushed += 1;
        // In steps, so a full buffer does not move all its lines for each new one.
        if self.lines.len() > MAX_LINES + 500 && self.kind != "list" {
            self.lines.drain(..self.lines.len() - MAX_LINES);
        }
    }

    fn sort_nicks(&mut self) {
        let rank = |p: &str| p.chars().next().and_then(|c| "~&@%+".find(c)).unwrap_or(5);
        self.nicks
            .sort_by_key(|n| (rank(&n.prefix), n.name.to_lowercase()));
    }
}

#[derive(Debug, Default)]
pub struct State {
    pub buffers: Vec<Buffer>,
    pub alerts: Vec<Alert>,
    // The old and the new full name of each renamed buffer.
    pub renames: Vec<(String, String)>,
    // The full name of the buffer that just got its lines of the sync.
    pub synced: Option<String>,
    // WeeChat has the triggers for the reactions and the typing notices.
    pub trigger: bool,
    // When the user sent the last command.
    pub asked: Option<Instant>,
}

// A new private message or mention, for a notification.
#[derive(Debug, PartialEq)]
pub struct Alert {
    // The full name of the buffer.
    pub buffer: String,
    pub title: String,
    pub text: String,
}

// The key in the read marks for the first start of the client. It is the mark of each buffer
// that was never open.
pub const FIRST_START: &str = "";

pub enum Effect {
    None,
    RefetchBuffers,
    // The pointers of the buffers that have no lines yet.
    FetchLines(Vec<String>),
    Resync,
}

impl State {
    pub fn get(&self, ptr: &str) -> Option<&Buffer> {
        self.buffers.iter().find(|b| b.ptr == ptr)
    }

    fn get_mut(&mut self, ptr: &str) -> Option<&mut Buffer> {
        self.buffers.iter_mut().find(|b| b.ptr == ptr)
    }

    pub fn visible(&self) -> impl Iterator<Item = &Buffer> {
        self.buffers.iter().filter(|b| !b.hidden)
    }

    // The read marks give the unread counts of the lines of the first sync.
    pub fn apply(
        &mut self,
        msg: &Message,
        current: Option<&str>,
        ignored: &[String],
        marks: &HashMap<String, i64>,
    ) -> Effect {
        let id = msg.id.as_str();
        match id {
            "_upgrade_ended" => return Effect::Resync,
            "trigger" => self.trigger = has_trigger(msg),
            _ if id.starts_with("account:") => self.on_account(&id["account:".len()..], msg),
            "_buffer_moved" | "_buffer_merged" | "_buffer_unmerged" => {
                return Effect::RefetchBuffers;
            }
            _ => {}
        }
        let Some(h) = msg.hdata() else {
            return Effect::None;
        };
        // The lines of the triggers are reactions and typing notices, not text.
        if matches!(id, "lines" | "_buffer_line_added")
            && let Some(ptr) = h.items.first().and_then(|i| i.str("buffer"))
            && let Some(name) = self.get(ptr).map(|b| b.full_name.as_str())
            && (name == react::BUFFER || name == react::TYPING)
        {
            if id == "lines" {
                // The typing of before the sync is over.
                if name == react::TYPING {
                    return Effect::None;
                }
                self.buffers.iter_mut().for_each(|b| b.reacts.clear());
            }
            let lines = h.items.iter().filter_map(parse_line);
            // With a tab in the data, WeeChat makes a prefix of the first part.
            for (_, line) in lines.filter(|(_, l)| l.prefix.is_empty()) {
                if let Some(m) = react::tagmsg(&line.message)
                    && !ignored.iter().any(|i| ignores(i, &m.nick))
                {
                    self.on_tagmsg(m);
                }
            }
            return Effect::None;
        }
        match id {
            "buffers"
            | "multiline"
            | "_buffer_opened"
            | "_buffer_renamed"
            | "_buffer_title_changed"
            | "_buffer_type_changed"
            | "_buffer_hidden"
            | "_buffer_unhidden"
            | "_buffer_localvar_added"
            | "_buffer_localvar_changed"
            | "_buffer_localvar_removed" => {
                for item in &h.items {
                    self.upsert(item, id);
                }
                self.buffers.sort_by_key(|b| b.number);
                if id == "buffers" {
                    let new = self.buffers.iter_mut().filter(|b| !b.asked);
                    return Effect::FetchLines(
                        new.map(|b| {
                            b.asked = true;
                            b.ptr.clone()
                        })
                        .collect(),
                    );
                }
                // One that is not the last moves the numbers of the others.
                let new = h.items.first().and_then(|i| i.pointers.first());
                if id == "_buffer_opened" && self.buffers.last().map(|b| &b.ptr) != new {
                    return Effect::RefetchBuffers;
                }
            }
            "_buffer_moved" | "_buffer_merged" | "_buffer_unmerged" => {
                return Effect::RefetchBuffers;
            }
            "_buffer_closing" => {
                for item in &h.items {
                    self.buffers
                        .retain(|b| Some(&b.ptr) != item.pointers.first());
                }
                // The buffers after it get new numbers, with no event for them.
                return Effect::RefetchBuffers;
            }
            "_buffer_cleared" => {
                for item in &h.items {
                    if let Some(b) = item.pointers.first().and_then(|p| self.get_mut(p)) {
                        b.lines.clear();
                    }
                }
            }
            "lines" => {
                // The lines of one buffer. Lines that came since the sync are in them too.
                let ptr = h.items.first().and_then(|i| i.str("buffer"));
                if let Some(b) = ptr.and_then(|p| self.get_mut(p)) {
                    b.lines.clear();
                    (b.unread, b.highlights) = (0, 0);
                    self.synced = Some(b.full_name.clone());
                }
                for item in &h.items {
                    if let Some((ptr, mut line)) = parse_line(item)
                        && !is_ignored(&line, ignored)
                        && let Some(b) = self.get_mut(&ptr)
                    {
                        line.highlight |= b.answers_me(&line);
                        let mark = marks.get(&b.full_name).or_else(|| marks.get(FIRST_START));
                        if current != Some(b.full_name.as_str())
                            && mark.is_some_and(|m| line.time > *m)
                        {
                            b.count(&line, item.int("notify_level").unwrap_or(0));
                        }
                        b.push(line);
                    }
                }
            }
            "_buffer_line_added" => {
                let asked = self.asked.is_some_and(|t| t.elapsed().as_secs() < 10);
                let talk = |b: &&Buffer| {
                    current == Some(&b.full_name) && ["channel", "private"].contains(&&*b.kind)
                };
                let here = self.buffers.iter().find(talk);
                let here = here.map(|b| (b.ptr.clone(), b.server.clone()));
                for item in &h.items {
                    let Some((ptr, mut line)) = parse_line(item) else {
                        continue;
                    };
                    if is_ignored(&line, ignored) {
                        continue;
                    }
                    let level = item.int("notify_level").unwrap_or(0);
                    let Some(b) = self.get_mut(&ptr) else {
                        continue;
                    };
                    if let Some(nick) = &line.nick {
                        b.typing.retain(|(n, _)| !n.eq_ignore_ascii_case(nick));
                    }
                    line.highlight |= b.answers_me(&line);
                    let copy = here.as_ref().filter(|(_, server)| {
                        (b.kind == "server" && b.server == *server
                            || b.full_name == "core.weechat" && !line.message.starts_with("relay:"))
                            && is_answer(&item.strs("tags_array"), &line, asked)
                    });
                    if current != Some(b.full_name.as_str()) && copy.is_none() {
                        b.count(&line, level);
                    }
                    let alert = (!line.own && (line.highlight || level >= 2)).then(|| {
                        let title = match &line.nick {
                            Some(n) if b.kind != "private" => format!("{n} in {}", b.name()),
                            _ => b.name().to_string(),
                        };
                        Alert {
                            buffer: b.full_name.clone(),
                            title,
                            text: line.message.clone(),
                        }
                    });
                    b.push(line.clone());
                    self.alerts.extend(alert);
                    if let Some(b) = copy.and_then(|(ptr, _)| self.get_mut(ptr)) {
                        b.push(Line {
                            num: -1,
                            highlight: false,
                            ..line
                        });
                    }
                }
            }
            "_buffer_line_data_changed" => {
                for item in &h.items {
                    if let Some((ptr, line)) = parse_line(item)
                        && let Some(b) = self.get_mut(&ptr)
                    {
                        b.replace(line);
                    }
                }
            }
            "nicklist" | "_nicklist" => {
                let mut seen: Vec<String> = Vec::new();
                for item in &h.items {
                    let Some(ptr) = item.pointers.first() else {
                        continue;
                    };
                    let Some(b) = self.get_mut(ptr) else { continue };
                    if !seen.contains(ptr) {
                        seen.push(ptr.clone());
                        b.nicks.clear();
                    }
                    if let Some(n) = parse_nick(item) {
                        b.nicks.push(n);
                    }
                }
                for ptr in seen {
                    if let Some(b) = self.get_mut(&ptr) {
                        b.sort_nicks();
                    }
                }
            }
            "_nicklist_diff" => {
                let mut changed: Vec<&String> = Vec::new();
                for item in &h.items {
                    let Some(ptr) = item.pointers.first() else {
                        continue;
                    };
                    let Some(b) = self.get_mut(ptr) else { continue };
                    if !changed.contains(&ptr) {
                        changed.push(ptr);
                    }
                    let Some(n) = parse_nick(item) else { continue };
                    match item.int("_diff").map(|d| d as u8 as char) {
                        Some('+') => b.nicks.push(n),
                        Some('-') => b.nicks.retain(|x| x.name != n.name),
                        Some('*') => {
                            if let Some(x) = b.nicks.iter_mut().find(|x| x.name == n.name) {
                                let account = std::mem::take(&mut x.account);
                                *x = Nick { account, ..n };
                            }
                        }
                        _ => {}
                    }
                }
                for ptr in changed {
                    if let Some(b) = self.get_mut(ptr) {
                        b.sort_nicks();
                    }
                }
            }
            _ => {}
        }
        Effect::None
    }

    // The answer to relay::account for the buffer `ptr`.
    fn on_account(&mut self, ptr: &str, msg: &Message) {
        let Some(Obj::Inl(items)) = msg.objects.first() else {
            return;
        };
        let get = |key: &str| {
            let (_, v) = items.first()?.iter().find(|(k, _)| k == key)?;
            v.as_str()
        };
        if let Some(name) = get("name")
            && let Some(b) = self.get_mut(ptr)
            && let Some(n) = b.nicks.iter_mut().find(|n| n.name == name)
        {
            n.account = get("account").unwrap_or("").to_string();
        }
    }

    pub fn on_tagmsg(&mut self, m: Tagmsg) {
        // To a channel, to you from the nick, or from you to the nick.
        let private = !m.target.starts_with(['#', '&', '+', '!']);
        let to = |b: &&mut Buffer| {
            b.server == m.server
                && (b.channel.eq_ignore_ascii_case(&m.target)
                    || private && b.channel.eq_ignore_ascii_case(&m.nick))
        };
        for b in self.buffers.iter_mut().filter(to) {
            let Some(react) = &m.react else {
                b.typing.retain(|(n, _)| !n.eq_ignore_ascii_case(&m.nick));
                if m.on && !m.nick.eq_ignore_ascii_case(&b.me) {
                    // The time of the spec for "active".
                    let until = Instant::now() + Duration::from_secs(6);
                    b.typing.push((m.nick.clone(), until));
                }
                continue;
            };
            b.reacts.retain(|r| r != react);
            if m.on {
                b.reacts.push(react.clone());
            }
            if b.reacts.len() > MAX_LINES {
                b.reacts.remove(0);
            }
        }
    }

    fn upsert(&mut self, item: &Item, id: &str) {
        let Some(ptr) = item.pointers.first().cloned() else {
            return;
        };
        if self.get(&ptr).is_none() {
            // WeeChat still sends changes of a buffer after _buffer_closing.
            if !matches!(id, "buffers" | "_buffer_opened") {
                return;
            }
            self.buffers.push(Buffer {
                ptr: ptr.clone(),
                asked: id == "_buffer_opened",
                ..Default::default()
            });
        }
        let mut renamed = None;
        let b = self.get_mut(&ptr).unwrap();
        if let Some(v) = item.int("number") {
            b.number = v;
        }
        if let Some(v) = item.int("input_multiline") {
            b.multiline = v != 0;
        }
        if let Some(v) = item.str("full_name") {
            let old = std::mem::replace(&mut b.full_name, proto::strip_colors(v));
            renamed = (!old.is_empty() && old != b.full_name).then(|| (old, b.full_name.clone()));
        }
        if let Some(v) = item.str("short_name") {
            b.short_name = proto::strip_colors(v);
        }
        if let Some(v) = item.str("title") {
            b.title = proto::strip_colors(v);
        }
        if let Some(v) = item.int("hidden") {
            b.hidden = v != 0;
        }
        match id {
            "_buffer_hidden" => b.hidden = true,
            "_buffer_unhidden" => b.hidden = false,
            _ => {}
        }
        b.hidden |= b.full_name == react::BUFFER || b.full_name == react::TYPING;
        if let Some(vars) = item.map("local_variables") {
            b.kind = vars.get("type").cloned().unwrap_or_default();
            if let Some(n) = vars.get("nick") {
                b.me = n.clone();
            }
            b.server = vars.get("server").cloned().unwrap_or_default();
            b.channel = vars.get("channel").cloned().unwrap_or_default();
        }
        self.renames.extend(renamed);
    }
}

// If a line of the server or the core buffer also shows in the open buffer: an error, an invite, a
// notice of a person or a service, and after a command each line. WeeChat gives the numeric of the
// server as a tag, as irc_401 (https://modern.ircdocs.horse/#numerics).
fn is_answer(tags: &[&str], line: &Line, asked: bool) -> bool {
    // The answer to /set of a password has the password in it.
    let mut words = line.message.split_whitespace();
    if line.message.contains('"') && words.any(|w| w.contains('.') && w.contains("pass")) {
        return false;
    }
    let has = |t: &str| tags.contains(&t);
    let mut numerics = tags
        .iter()
        .filter_map(|t| t.strip_prefix("irc_")?.parse().ok());
    match numerics.next() {
        // No MOTD.
        Some(422) => asked,
        // Errors, a person who takes messages only from some (caller-id), and a failed login.
        Some(400..=599 | 716..=718 | 902 | 904..=907) => true,
        Some(_) => asked,
        None => {
            asked
                || has("irc_invite") && line.highlight
                || has("irc_notify")
                || has("irc_notice") && line.nick.as_ref().is_some_and(|n| !n.contains('.'))
        }
    }
}

// The answer to relay::TRIGGER: each trigger is there and on.
pub fn has_trigger(msg: &Message) -> bool {
    let on = |(k, v): &(String, Obj)| k == "value" && v.as_str() == Some("on");
    let n = react::ADD_TRIGGERS.len();
    matches!(msg.objects.first(), Some(Obj::Inl(items)) if items.iter().flatten().filter(|v| on(v)).count() == n)
}

// The text after a leading "<me>:" or "<me>," (also "@<me>"), else the whole text.
pub fn strip_me<'a>(msg: &'a str, me: &str) -> &'a str {
    if me.is_empty() {
        return msg;
    }
    let s = msg.strip_prefix('@').unwrap_or(msg);
    match s.get(..me.len()) {
        Some(head) if head.eq_ignore_ascii_case(me) => {
            let rest = &s[me.len()..];
            match rest.strip_prefix([':', ',']) {
                Some(r) if !r.trim().is_empty() => r.trim_start(),
                _ => msg,
            }
        }
        _ => msg,
    }
}

fn is_ignored(line: &Line, ignored: &[String]) -> bool {
    line.nick
        .as_deref()
        .is_some_and(|n| ignored.iter().any(|i| ignores(i, n)))
}

// `*` is any text. Marks after the name are the same nick, as a client adds them when the nick is taken.
fn ignores(pattern: &str, nick: &str) -> bool {
    let mut rest = pattern.chars();
    match rest.next() {
        None => !nick.contains(char::is_alphanumeric),
        Some('*') => {
            let mut tails = nick.char_indices().map(|(i, _)| &nick[i..]);
            ignores(rest.as_str(), "") || tails.any(|n| ignores(rest.as_str(), n))
        }
        Some(c) => {
            let mut n = nick.chars();
            n.next().is_some_and(|d| d.eq_ignore_ascii_case(&c))
                && ignores(rest.as_str(), n.as_str())
        }
    }
}

fn parse_line(item: &Item) -> Option<(String, Line)> {
    let ptr = item.str("buffer")?.to_string();
    if item.int("displayed") == Some(0) {
        return None;
    }
    let tags = item.strs("tags_array");
    let has = |t: &str| tags.contains(&t);
    // WeeChat gives each IRCv3 tag as irc_tag_<key>=<value> (irc-protocol.c).
    let tag = |key: &str| {
        tags.iter()
            .filter_map(|t| {
                t.strip_prefix("irc_tag_")?
                    .strip_prefix(key)?
                    .strip_prefix('=')
            })
            .find(|v| !v.is_empty())
            .map(String::from)
    };
    let kind = if has("irc_action") {
        Kind::Action
    } else if has("irc_privmsg") {
        Kind::Msg
    } else if tags.iter().any(|t| {
        matches!(
            *t,
            "irc_join"
                | "irc_part"
                | "irc_quit"
                | "irc_nick"
                | "irc_mode"
                | "irc_topic"
                | "irc_kick"
        )
    }) {
        Kind::Event
    } else {
        Kind::Other
    };
    let (message, paint) = proto::parse_colors(item.str("message").unwrap_or(""));
    let line = Line {
        time: item.int("date").unwrap_or(0),
        prefix: proto::strip_colors(item.str("prefix").unwrap_or("")),
        nick: tags
            .iter()
            .find_map(|t| t.strip_prefix("nick_"))
            .map(String::from),
        urls: proto::find_urls(&message),
        message,
        paint,
        kind,
        highlight: item.int("highlight").unwrap_or(0) != 0,
        own: has("self_msg"),
        topic: has("irc_topic"),
        num: item.int("id").unwrap_or(-1),
        id: tag("msgid"),
        reply: tag("+draft/reply").or_else(|| tag("+reply")),
        bot: has("irc_tag_bot"),
    };
    Some((ptr, line))
}

fn parse_nick(item: &Item) -> Option<Nick> {
    if item.int("group").unwrap_or(0) != 0 || item.int("visible") == Some(0) {
        return None;
    }
    Some(Nick {
        prefix: item.str("prefix").unwrap_or("").trim().to_string(),
        name: item.str("name")?.to_string(),
        // WeeChat shows the away state only as this color (irc_nick_get_color_for_nicklist).
        away: item.str("color") == Some("weechat.color.nicklist_away"),
        account: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_my_nick() {
        assert_eq!(strip_me("ann: exakt!", "ann"), "exakt!");
        assert_eq!(strip_me("Ann, hej", "ann"), "hej");
        assert_eq!(strip_me("@ann: ok", "ann"), "ok");
        assert_eq!(strip_me("annika: ok", "ann"), "annika: ok");
        assert_eq!(strip_me("ann:", "ann"), "ann:");
        assert_eq!(strip_me("hej ann", "ann"), "hej ann");
        assert_eq!(strip_me("åäö", "annnn"), "åäö");
    }

    // A message of the relay with (buffer, date, notify level, highlight, tags) lines.
    fn lines(id: &str, rows: &[(&str, i64, i32, i8, &[&str])]) -> proto::Message {
        use proto::{Hdata, Item, Obj};
        let item = |&(ptr, date, level, highlight, tags): &(&str, i64, i32, i8, &[&str])| Item {
            pointers: vec![ptr.into()],
            values: [
                ("buffer", Obj::Ptr(ptr.into())),
                ("date", Obj::Tim(date)),
                ("message", Obj::Str(Some(format!("at {date}")))),
                ("notify_level", Obj::Int(level)),
                ("highlight", Obj::Chr(highlight)),
                (
                    "tags_array",
                    Obj::Arr(tags.iter().map(|t| Obj::Str(Some(t.to_string()))).collect()),
                ),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
        };
        proto::Message {
            id: id.into(),
            objects: vec![Obj::Hda(Hdata {
                path: vec!["buffer".into()],
                items: rows.iter().map(item).collect(),
            })],
        }
    }

    fn buffer(ptr: &str, full_name: &str, kind: &str) -> Buffer {
        Buffer {
            ptr: ptr.into(),
            full_name: full_name.into(),
            short_name: full_name.rsplit('.').next().unwrap().into(),
            kind: kind.into(),
            ..Default::default()
        }
    }

    #[test]
    fn counts_lines_after_the_read_mark() {
        let mut s = State {
            buffers: vec![
                buffer("0x1", "irc.x.#a", "channel"),
                buffer("0x2", "irc.x.kim", "private"),
                buffer("0x3", "irc.x.#c", "channel"),
            ],
            ..Default::default()
        };
        let msg = lines(
            "lines",
            &[
                ("0x1", 10, 1, 0, &[]),
                ("0x1", 20, 1, 0, &[]),
                ("0x1", 30, 1, 1, &[]),
                ("0x1", 40, 1, 0, &["self_msg"]),
                ("0x1", 50, 0, 0, &["irc_join"]),
                ("0x2", 5, 2, 0, &[]),
                ("0x2", 60, 2, 0, &[]),
                ("0x3", 70, 1, 0, &[]),
            ],
        );
        // kim was never open, so the lines after the first start count.
        let marks = [("irc.x.#a", 10), (FIRST_START, 8)].map(|(k, v)| (k.to_string(), v));
        s.apply(&msg, Some("irc.x.#c"), &[], &HashMap::from(marks));
        let counts: Vec<_> = s.buffers.iter().map(|b| (b.unread, b.highlights)).collect();
        assert_eq!(counts, [(1, 1), (0, 1), (0, 0)]);
    }

    #[test]
    fn alerts_on_private_messages_and_mentions() {
        let mut s = State {
            buffers: vec![
                buffer("0x1", "irc.x.kim", "private"),
                buffer("0x2", "irc.x.#a", "channel"),
            ],
            ..Default::default()
        };
        let msg = lines(
            "_buffer_line_added",
            &[
                ("0x1", 1, 2, 0, &["nick_kim"]),
                ("0x1", 2, 0, 0, &["nick_robin", "self_msg"]),
                ("0x2", 3, 1, 0, &["nick_ann"]),
                ("0x2", 4, 3, 1, &["nick_bo"]),
            ],
        );
        s.apply(&msg, Some("irc.x.kim"), &[], &HashMap::new());
        let alert = |buffer: &str, title: &str, text: &str| Alert {
            buffer: buffer.into(),
            title: title.into(),
            text: text.into(),
        };
        assert_eq!(
            s.alerts,
            [
                alert("irc.x.kim", "kim", "at 1"),
                alert("irc.x.#a", "bo in #a", "at 4")
            ]
        );
    }

    // A message about buffers with (pointer, full name).
    fn about(id: &str, rows: &[(&str, &str)]) -> proto::Message {
        use proto::{Hdata, Item, Obj};
        let item = |&(ptr, name): &(&str, &str)| Item {
            pointers: vec![ptr.into()],
            values: [("full_name".to_string(), Obj::Str(Some(name.into())))].into(),
        };
        proto::Message {
            id: id.into(),
            objects: vec![Obj::Hda(Hdata {
                path: vec!["buffer".into()],
                items: rows.iter().map(item).collect(),
            })],
        }
    }

    #[test]
    fn follows_the_changes_of_buffers() {
        let mut s = State::default();
        let mut apply = |m: &proto::Message| {
            let e = s.apply(m, None, &[], &HashMap::new());
            let names: Vec<String> = s.buffers.iter().map(|b| b.full_name.clone()).collect();
            (e, names, std::mem::take(&mut s.renames))
        };
        let two = about("buffers", &[("0x1", "irc.x.#a"), ("0x2", "irc.x.kim")]);
        let (e, ..) = apply(&two);
        assert!(matches!(e, Effect::FetchLines(p) if p == ["0x1", "0x2"]));
        let (e, ..) = apply(&two);
        assert!(matches!(e, Effect::FetchLines(p) if p.is_empty()));
        let (_, names, renames) = apply(&about("_buffer_renamed", &[("0x2", "irc.x.kim_")]));
        assert_eq!(names, ["irc.x.#a", "irc.x.kim_"]);
        assert_eq!(renames, [("irc.x.kim".into(), "irc.x.kim_".into())]);
        let (e, ..) = apply(&about("_buffer_moved", &[("0x1", "irc.x.#a")]));
        assert!(matches!(e, Effect::RefetchBuffers));
        let (e, ..) = apply(&about("_buffer_closing", &[("0x1", "irc.x.#a")]));
        assert!(matches!(e, Effect::RefetchBuffers));
        let (_, names, _) = apply(&about("_buffer_localvar_removed", &[("0x1", "irc.x.#a")]));
        assert_eq!(names, ["irc.x.kim_"]);
    }

    #[test]
    fn the_sync_replaces_the_lines_that_came_before_it() {
        let mut s = State {
            buffers: vec![buffer("0x1", "irc.x.#a", "channel")],
            ..Default::default()
        };
        let marks = HashMap::from([(FIRST_START.to_string(), 0)]);
        let new = lines("_buffer_line_added", &[("0x1", 2, 1, 0, &[])]);
        s.apply(&new, None, &[], &marks);
        let all = lines("lines", &[("0x1", 1, 1, 0, &[]), ("0x1", 2, 1, 0, &[])]);
        s.apply(&all, None, &[], &marks);
        assert_eq!((s.buffers[0].lines.len(), s.buffers[0].unread), (2, 2));
        assert_eq!(s.synced.as_deref(), Some("irc.x.#a"));
    }

    #[test]
    fn a_row_with_free_content_is_replaced() {
        let mut b = Buffer::default();
        for (num, text) in [(0, "a"), (2, "c"), (0, "A"), (1, "b"), (3, "d")] {
            b.push(Line {
                num,
                message: text.into(),
                ..Default::default()
            });
        }
        let text: Vec<&str> = b.lines.iter().map(|l| l.message.as_str()).collect();
        assert_eq!(text, ["A", "b", "c", "d"]);
    }

    #[test]
    fn knows_if_weechat_has_the_trigger() {
        let mut s = State::default();
        let mut ask = |items: Vec<Vec<(String, Obj)>>| {
            let msg = proto::Message {
                id: "trigger".into(),
                objects: vec![Obj::Inl(items)],
            };
            s.apply(&msg, None, &[], &HashMap::new());
            s.trigger
        };
        let value = |v: &str| vec![("value".to_string(), Obj::Str(Some(v.into())))];
        assert!(ask(vec![value("on"), value("on")]));
        assert!(!ask(vec![value("on"), value("off")]));
        assert!(!ask(vec![value("on")]));
        assert!(!ask(Vec::new()));
    }

    #[test]
    fn knows_who_is_away_and_the_account() {
        let mut s = State {
            buffers: vec![buffer("0x1", "irc.v3.#a", "channel")],
            ..Default::default()
        };
        let apply = |s: &mut State, id: &str, obj: Obj| {
            let msg = proto::Message {
                id: id.into(),
                objects: vec![obj],
            };
            s.apply(&msg, None, &[], &HashMap::new());
            let n = &s.buffers[0].nicks[0];
            (n.away, n.account.clone())
        };
        let text = |s: &str| Obj::Str(Some(s.into()));
        let nick = |diff: char, color: &str| {
            Obj::Hda(proto::Hdata {
                path: Vec::new(),
                items: vec![Item {
                    pointers: vec!["0x1".into(), "0x2".into()],
                    values: HashMap::from([
                        ("_diff".into(), Obj::Chr(diff as i8)),
                        ("name".into(), text("kim")),
                        ("color".into(), text(color)),
                    ]),
                }],
            })
        };
        let who = |account: Obj| {
            Obj::Inl(vec![vec![
                ("name".into(), text("kim")),
                ("account".into(), account),
            ]])
        };
        let (diff, away) = ("_nicklist_diff", "weechat.color.nicklist_away");
        assert_eq!(apply(&mut s, diff, nick('+', "cyan")), (false, "".into()));
        assert_eq!(
            apply(&mut s, "account:0x1", who(text("kimmy"))),
            (false, "kimmy".into())
        );
        assert_eq!(apply(&mut s, diff, nick('*', away)), (true, "kimmy".into()));
        assert_eq!(
            apply(&mut s, "account:0x1", Obj::Inl(Vec::new())),
            (true, "kimmy".into())
        );
        assert_eq!(
            apply(&mut s, "account:0x1", who(Obj::Str(None))),
            (true, "".into())
        );
        assert_eq!(apply(&mut s, diff, nick('*', "cyan")), (false, "".into()));
    }

    #[test]
    fn a_channel_list_keeps_each_row() {
        let mut b = buffer("0x1", "irc.list_x", "list");
        let row = |num, text: &str| Line {
            num,
            message: text.into(),
            ..Default::default()
        };
        let n = MAX_LINES as i64 * 2;
        (0..n).for_each(|i| b.push(row(i, "old")));
        (0..n).for_each(|i| b.push(row(i, "new")));
        assert_eq!(b.lines.len(), n as usize);
        assert!(
            b.lines
                .iter()
                .zip(0..)
                .all(|(l, i)| l.num == i && l.message == "new")
        );
    }

    #[test]
    fn answers_of_the_server_show_in_the_open_buffer() {
        let net = |ptr, name, kind| Buffer {
            server: "x".into(),
            ..buffer(ptr, name, kind)
        };
        let mut s = State {
            buffers: vec![
                net("0x1", "irc.x.#a", "channel"),
                net("0x2", "irc.server.x", "server"),
                Buffer {
                    server: "y".into(),
                    ..buffer("0x3", "irc.server.y", "server")
                },
                buffer("0x4", "core.weechat", ""),
            ],
            ..Default::default()
        };
        let whois = ["irc_311", "irc_numeric", "nick_a.example"];
        let mut n = 0;
        let mut shows = |s: &mut State, ptr, highlight, tags: &[&str]| {
            n += 1;
            let msg = lines("_buffer_line_added", &[(ptr, n, 0, highlight, tags)]);
            let before = s.buffers[0].lines.len();
            s.apply(&msg, Some("irc.x.#a"), &[], &HashMap::new());
            s.buffers[0].lines.len() > before
        };
        assert!(shows(&mut s, "0x2", 0, &["irc_401", "irc_numeric"]));
        assert!(shows(&mut s, "0x2", 1, &["irc_invite", "nick_kim"]));
        assert_eq!(s.buffers[1].highlights, 0);
        assert!(!shows(&mut s, "0x2", 0, &["irc_invite", "nick_kim"]));
        assert!(shows(&mut s, "0x2", 0, &["irc_notice", "nick_NickServ"]));
        assert!(!shows(&mut s, "0x2", 0, &["irc_notice", "nick_a.example"]));
        assert!(!shows(&mut s, "0x2", 0, &["irc_422", "irc_numeric"]));
        assert!(!shows(&mut s, "0x2", 0, &whois));
        assert!(!shows(&mut s, "0x4", 0, &[]));
        s.asked = Some(Instant::now());
        assert!(shows(&mut s, "0x2", 0, &whois));
        assert!(!shows(&mut s, "0x3", 0, &whois));
        assert!(shows(&mut s, "0x4", 0, &[]));
        for (message, shown) in [
            (
                r#"Option changed: irc.server.x.sasl_password = "pw""#,
                false,
            ),
            (r#"Option changed: irc.server.x.nicks = "ann""#, true),
            ("Password incorrect", true),
        ] {
            let message = message.to_string();
            let line = Line {
                message,
                ..Default::default()
            };
            assert_eq!(is_answer(&[], &line, true), shown);
        }
    }

    #[test]
    fn a_typing_notice_shows_until_the_message_comes() {
        let mut chan = buffer("0x1", "irc.v3.#a", "channel");
        (chan.server, chan.channel, chan.me) = ("v3".into(), "#a".into(), "me".into());
        let mut kim = chan.clone();
        (kim.ptr, kim.kind, kim.channel) = ("0x3".into(), "private".into(), "kim".into());
        let mut s = State {
            buffers: vec![chan, kim, buffer("0x9", react::TYPING, "")],
            ..Default::default()
        };
        let say = |s: &mut State, id: &str, nick: &str, target: &str, state: &str| {
            let mut msg = lines(id, &[("0x9", 1, 1, 0, &[])]);
            let Some(Obj::Hda(h)) = msg.objects.first_mut() else {
                panic!("hdata")
            };
            let text = format!("v3,irc_in2_TAGMSG @+typing={state} :{nick}!k@h TAGMSG {target}");
            let values = &mut h.items[0].values;
            values.insert("message".into(), Obj::Str(Some(text)));
            s.apply(&msg, None, &["spam".into()], &HashMap::new());
            assert!(s.buffers.iter().all(|b| b.lines.is_empty()));
            (s.buffers[0].typing.len(), s.buffers[1].typing.len())
        };
        let new = "_buffer_line_added";
        assert_eq!(say(&mut s, "lines", "kim", "#a", "active"), (0, 0));
        assert_eq!(say(&mut s, new, "me", "#a", "active"), (0, 0));
        assert_eq!(say(&mut s, new, "spam", "#a", "active"), (0, 0));
        assert_eq!(say(&mut s, new, "kim", "#a", "active"), (1, 0));
        assert_eq!(say(&mut s, new, "kim", "#a", "active"), (1, 0));
        assert_eq!(say(&mut s, new, "kim", "me", "active"), (1, 1));
        assert_eq!(say(&mut s, new, "kim", "me", "done"), (1, 0));
        let msg = lines(new, &[("0x1", 2, 1, 0, &["irc_privmsg", "nick_Kim"])]);
        s.apply(&msg, None, &[], &HashMap::new());
        assert!(s.buffers[0].typing.is_empty());
    }

    #[test]
    fn the_trigger_buffer_gives_reactions_and_no_lines() {
        let mut chan = buffer("0x1", "irc.v3.#a", "channel");
        (chan.server, chan.channel) = ("v3".into(), "#a".into());
        let mut other = chan.clone();
        (other.ptr, other.server) = ("0x2".into(), "x".into());
        let mut kim = chan.clone();
        (kim.ptr, kim.kind, kim.channel) = ("0x3".into(), "private".into(), "kim".into());
        let mut s = State {
            buffers: vec![chan, other, kim, buffer("0x9", react::BUFFER, "")],
            ..Default::default()
        };
        let mut apply = |id: &str, prefix: &str, texts: &[&str]| {
            let rows: Vec<_> = texts.iter().map(|_| ("0x9", 1, 1, 1, &[][..])).collect();
            let mut msg = lines(id, &rows);
            let Some(proto::Obj::Hda(h)) = msg.objects.first_mut() else {
                panic!("hdata")
            };
            for (item, text) in h.items.iter_mut().zip(texts) {
                let text = proto::Obj::Str(Some(text.to_string()));
                item.values.insert("message".into(), text);
                let prefix = proto::Obj::Str(Some(prefix.into()));
                item.values.insert("prefix".into(), prefix);
            }
            s.apply(&msg, None, &["spam".into()], &HashMap::new());
            assert!(s.alerts.is_empty() && s.synced.is_none());
            assert!(s.buffers.iter().all(|b| b.lines.is_empty()));
            let n = |i: usize| s.buffers[i].reacts.len();
            assert_eq!((n(1), n(3)), (0, 0));
            (n(0), n(2))
        };
        let on = "v3,irc_in2_TAGMSG @+draft/react=👍;+draft/reply=m1 :kim!k@h TAGMSG #A";
        let off = on.replace("/react", "/unreact");
        let spam = on.replace("kim", "spam");
        let private = on.replace("#A", "me");
        let new = "_buffer_line_added";
        assert_eq!(apply(new, "", &[on, on, &spam, "hello"]), (1, 0));
        assert_eq!(apply(new, "", &[&off]), (0, 0));
        assert_eq!(apply(new, "", &[&private]), (0, 1));
        assert_eq!(apply(new, "forged", &[on]), (0, 1));
        assert_eq!(apply("lines", "", &[on]), (1, 0));
    }

    #[test]
    fn a_reply_to_you_is_a_mention() {
        let mut s = State {
            buffers: vec![buffer("0x1", "irc.x.#a", "channel")],
            ..Default::default()
        };
        let msg = lines(
            "_buffer_line_added",
            &[
                (
                    "0x1",
                    1,
                    1,
                    0,
                    &["irc_privmsg", "nick_me", "self_msg", "irc_tag_msgid=m1"],
                ),
                (
                    "0x1",
                    2,
                    1,
                    0,
                    &["irc_privmsg", "nick_kim", "irc_tag_+draft/reply=m1"],
                ),
                (
                    "0x1",
                    3,
                    1,
                    0,
                    &["irc_privmsg", "nick_bo", "irc_tag_+draft/reply=m9"],
                ),
            ],
        );
        s.apply(&msg, None, &[], &HashMap::new());
        let b = &s.buffers[0];
        assert_eq!(b.lines[0].id.as_deref(), Some("m1"));
        assert_eq!(b.lines[1].reply.as_deref(), Some("m1"));
        let marked: Vec<bool> = b.lines.iter().map(|l| l.highlight).collect();
        assert_eq!(marked, [false, true, false]);
        assert_eq!((b.unread, b.highlights), (1, 1));
        assert_eq!(s.alerts.len(), 1);
    }

    #[test]
    fn ignores_nicks() {
        let line = |nick: Option<&str>| Line {
            time: 0,
            prefix: String::new(),
            nick: nick.map(String::from),
            message: String::new(),
            urls: Vec::new(),
            paint: Vec::new(),
            kind: Kind::Msg,
            highlight: false,
            own: false,
            ..Default::default()
        };
        let ignored = vec!["linkbot".to_string()];
        assert!(is_ignored(&line(Some("LinkBot")), &ignored));
        assert!(!is_ignored(&line(Some("ann")), &ignored));
        assert!(!is_ignored(&line(None), &ignored));
        for nick in ["linkbot_", "LinkBot´", "linkbot`^"] {
            assert!(ignores("linkbot", nick), "{nick}");
        }
        for nick in [
            "linkbot2",
            "linkboté",
            "linkbo",
            "mylinkbot",
            "linkbot|away",
        ] {
            assert!(!ignores("linkbot", nick), "{nick}");
        }
        for (pattern, nick) in [
            ("link*", "LinkBot2"),
            ("*bot", "botbot_"),
            ("l*b*t", "linkbot"),
        ] {
            assert!(ignores(pattern, nick), "{pattern} {nick}");
        }
        assert!(!ignores("*bot", "botany"));
    }
}
