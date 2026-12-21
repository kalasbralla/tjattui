use std::collections::HashMap;
use std::ops::Range;

use crate::proto::{self, Item, Message};

const MAX_LINES: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Msg,
    Action,
    Event,
    Other,
}

#[derive(Debug, Clone)]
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
}

#[derive(Debug, Clone)]
pub struct Nick {
    pub prefix: String,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct Buffer {
    pub ptr: String,
    // Your nick in this buffer (local variable "nick").
    pub me: String,
    // The IRC server (local variable "server").
    pub server: String,
    pub number: i64,
    pub full_name: String,
    pub short_name: String,
    pub title: String,
    pub hidden: bool,
    pub kind: String,
    pub lines: Vec<Line>,
    pub nicks: Vec<Nick>,
    pub unread: usize,
    pub highlights: usize,
    // Lines pushed so far. The length stops at MAX_LINES, this does not.
    pub pushed: u64,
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

    pub fn name(&self) -> &str {
        if self.short_name.is_empty() {
            &self.full_name
        } else {
            &self.short_name
        }
    }

    fn push(&mut self, line: Line) {
        self.lines.push(line);
        self.pushed += 1;
        // In steps, so a full buffer does not move all its lines for each new one.
        if self.lines.len() > MAX_LINES + 500 {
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
    // The full name of the buffer, the title and the text of each new private message or
    // mention, for a notification.
    pub alerts: Vec<(String, String, String)>,
}

pub enum Effect {
    None,
    RefetchBuffers,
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
            "_buffer_moved" | "_buffer_merged" | "_buffer_unmerged" => {
                return Effect::RefetchBuffers;
            }
            _ => {}
        }
        let Some(h) = msg.hdata() else {
            return Effect::None;
        };
        match id {
            "buffers"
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
            }
            "_buffer_closing" => {
                for item in &h.items {
                    self.buffers
                        .retain(|b| Some(&b.ptr) != item.pointers.first());
                }
            }
            "_buffer_cleared" => {
                for item in &h.items {
                    if let Some(b) = item.pointers.first().and_then(|p| self.get_mut(p)) {
                        b.lines.clear();
                    }
                }
            }
            "lines" => {
                for item in &h.items {
                    if let Some((ptr, line)) = parse_line(item)
                        && !is_ignored(&line, ignored)
                        && let Some(b) = self.get_mut(&ptr)
                    {
                        if current != Some(b.full_name.as_str())
                            && marks.get(&b.full_name).is_some_and(|m| line.time > *m)
                        {
                            b.count(&line, item.int("notify_level").unwrap_or(0));
                        }
                        b.push(line);
                    }
                }
            }
            "_buffer_line_added" => {
                for item in &h.items {
                    let Some((ptr, line)) = parse_line(item) else {
                        continue;
                    };
                    if is_ignored(&line, ignored) {
                        continue;
                    }
                    let level = item.int("notify_level").unwrap_or(0);
                    let Some(b) = self.get_mut(&ptr) else {
                        continue;
                    };
                    if current != Some(b.full_name.as_str()) {
                        b.count(&line, level);
                    }
                    let alert = (!line.own && (line.highlight || level >= 2)).then(|| {
                        let title = match &line.nick {
                            Some(n) if b.kind != "private" => format!("{n} in {}", b.name()),
                            _ => b.name().to_string(),
                        };
                        (b.full_name.clone(), title, line.message.clone())
                    });
                    b.push(line);
                    self.alerts.extend(alert);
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
                for item in &h.items {
                    let Some(b) = item.pointers.first().and_then(|p| self.get_mut(p)) else {
                        continue;
                    };
                    let Some(n) = parse_nick(item) else { continue };
                    match item.int("_diff").map(|d| d as u8 as char) {
                        Some('+') => b.nicks.push(n),
                        Some('-') => b.nicks.retain(|x| x.name != n.name),
                        Some('*') => {
                            if let Some(x) = b.nicks.iter_mut().find(|x| x.name == n.name) {
                                *x = n;
                            }
                        }
                        _ => {}
                    }
                    b.sort_nicks();
                }
            }
            _ => {}
        }
        Effect::None
    }

    fn upsert(&mut self, item: &Item, id: &str) {
        let Some(ptr) = item.pointers.first().cloned() else {
            return;
        };
        if self.get(&ptr).is_none() {
            self.buffers.push(Buffer {
                ptr: ptr.clone(),
                ..Default::default()
            });
        }
        let b = self.get_mut(&ptr).unwrap();
        if let Some(v) = item.int("number") {
            b.number = v;
        }
        if let Some(v) = item.str("full_name") {
            b.full_name = proto::strip_colors(v);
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
        if let Some(vars) = item.map("local_variables") {
            b.kind = vars.get("type").cloned().unwrap_or_default();
            if let Some(n) = vars.get("nick") {
                b.me = n.clone();
            }
            b.server = vars.get("server").cloned().unwrap_or_default();
        }
    }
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
        .is_some_and(|n| ignored.iter().any(|i| i.eq_ignore_ascii_case(n)))
}

fn parse_line(item: &Item) -> Option<(String, Line)> {
    let ptr = item.str("buffer")?.to_string();
    if item.int("displayed") == Some(0) {
        return None;
    }
    let tags = item.strs("tags_array");
    let has = |t: &str| tags.contains(&t);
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

    #[test]
    fn counts_lines_after_the_read_mark() {
        use proto::{Hdata, Item, Message, Obj};
        let mut s = State::default();
        for (ptr, name) in [
            ("0x1", "irc.x.#a"),
            ("0x2", "irc.x.#b"),
            ("0x3", "irc.x.#c"),
        ] {
            s.buffers.push(Buffer {
                ptr: ptr.into(),
                full_name: name.into(),
                ..Default::default()
            });
        }
        let item = |ptr: &str, date: i64, level: i32, highlight: i8, tags: &[&str]| Item {
            pointers: vec![ptr.into()],
            values: [
                ("buffer", Obj::Ptr(ptr.into())),
                ("date", Obj::Tim(date)),
                ("message", Obj::Str(Some("hi".into()))),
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
        let msg = Message {
            id: "lines".into(),
            objects: vec![Obj::Hda(Hdata {
                path: vec!["buffer".into()],
                items: vec![
                    item("0x1", 10, 1, 0, &["irc_privmsg"]),
                    item("0x1", 20, 1, 0, &["irc_privmsg"]),
                    item("0x1", 30, 1, 1, &["irc_privmsg"]),
                    item("0x1", 40, 1, 0, &["irc_privmsg", "self_msg"]),
                    item("0x1", 50, 0, 0, &["irc_join"]),
                    item("0x2", 60, 1, 0, &["irc_privmsg"]),
                    item("0x3", 70, 1, 0, &["irc_privmsg"]),
                ],
            })],
        };
        let marks = HashMap::from([("irc.x.#a".to_string(), 10), ("irc.x.#c".to_string(), 70)]);
        s.apply(&msg, Some("irc.x.#c"), &[], &marks);
        let counts: Vec<_> = s.buffers.iter().map(|b| (b.unread, b.highlights)).collect();
        assert_eq!(counts, [(1, 1), (0, 0), (0, 0)]);
    }

    #[test]
    fn alerts_on_private_messages_and_mentions() {
        use proto::{Hdata, Item, Message, Obj};
        let mut s = State::default();
        for (ptr, name, kind) in [
            ("0x1", "irc.x.kim", "private"),
            ("0x2", "irc.x.#a", "channel"),
        ] {
            s.buffers.push(Buffer {
                ptr: ptr.into(),
                full_name: name.into(),
                short_name: name.rsplit('.').next().unwrap().into(),
                kind: kind.into(),
                ..Default::default()
            });
        }
        let item = |ptr: &str, nick: &str, level: i32, highlight: i8, own: bool| {
            let mut tags = vec!["irc_privmsg".to_string(), format!("nick_{nick}")];
            if own {
                tags.push("self_msg".into());
            }
            Item {
                pointers: vec![ptr.into()],
                values: [
                    ("buffer", Obj::Ptr(ptr.into())),
                    ("message", Obj::Str(Some(format!("from {nick}")))),
                    ("notify_level", Obj::Int(level)),
                    ("highlight", Obj::Chr(highlight)),
                    (
                        "tags_array",
                        Obj::Arr(tags.into_iter().map(|t| Obj::Str(Some(t))).collect()),
                    ),
                ]
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            }
        };
        let msg = Message {
            id: "_buffer_line_added".into(),
            objects: vec![Obj::Hda(Hdata {
                path: vec!["line_data".into()],
                items: vec![
                    item("0x1", "kim", 2, 0, false),
                    item("0x1", "robin", 0, 0, true),
                    item("0x2", "ann", 1, 0, false),
                    item("0x2", "bo", 3, 1, false),
                ],
            })],
        };
        s.apply(&msg, Some("irc.x.kim"), &[], &HashMap::new());
        assert_eq!(
            s.alerts,
            [
                ("irc.x.kim", "kim", "from kim"),
                ("irc.x.#a", "bo in #a", "from bo")
            ]
            .map(|(b, t, m)| (b.to_string(), t.to_string(), m.to_string()))
        );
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
            topic: false,
        };
        let ignored = vec!["linkbot".to_string()];
        assert!(is_ignored(&line(Some("LinkBot")), &ignored));
        assert!(!is_ignored(&line(Some("ann")), &ignored));
        assert!(!is_ignored(&line(None), &ignored));
    }
}
