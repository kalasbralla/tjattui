use std::collections::{HashMap, HashSet};

use chrono::{Local, NaiveDate, TimeZone, Timelike};

use crate::model::{Buffer, Kind, Line};

#[derive(Debug, Clone, Default)]
pub struct Talker {
    pub nick: String,
    pub msgs: usize,
    pub words: usize,
    pub hours: [u64; 24],
}

#[derive(Debug, Default)]
pub struct Day {
    pub msgs: usize,
    pub words: usize,
    pub links: usize,
    pub joins: usize,
    pub parts: usize,
    pub hours: [u64; 24],
    // The talkers with the most messages first.
    pub board: Vec<Talker>,
    pub words_top: Vec<(String, usize)>,
    pub mentioned: Vec<(String, usize)>,
}

impl Day {
    pub fn busiest(&self) -> Option<(usize, u64)> {
        let n = *self.hours.iter().max()?;
        let h = self.hours.iter().position(|x| *x == n)?;
        (n > 0).then_some((h, n))
    }
}

fn date(time: i64) -> Option<NaiveDate> {
    Local
        .timestamp_opt(time, 0)
        .single()
        .map(|t| t.date_naive())
}

fn talk(l: &Line) -> bool {
    matches!(l.kind, Kind::Msg | Kind::Action) && l.nick.is_some()
}

// The days that have messages, oldest first.
pub fn days(b: &Buffer) -> Vec<NaiveDate> {
    let mut out: Vec<NaiveDate> = Vec::new();
    for l in b.lines.iter().filter(|l| talk(l)) {
        if let Some(d) = date(l.time)
            && out.last() != Some(&d)
            && !out.contains(&d)
        {
            out.push(d);
        }
    }
    out.sort();
    out
}

// Short words and the words of links say little.
fn word_ok(w: &str) -> bool {
    w.chars().count() >= 4 && w.chars().all(char::is_alphabetic)
}

// The word in lower case. A nick keeps the signs that are a part of it, as in "ann_:".
pub fn nick_or_word(w: &str, is_nick: impl Fn(&str) -> bool) -> String {
    let nick = w.trim_end_matches([':', ',', '.', '!', '?', ';']);
    let nick = nick.to_lowercase();
    if is_nick(&nick) {
        return nick;
    }
    w.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

pub fn day(b: &Buffer, d: NaiveDate) -> Day {
    let mut out = Day::default();
    let mut talkers: HashMap<String, Talker> = HashMap::new();
    let mut words: HashMap<String, usize> = HashMap::new();
    let mut mentioned: HashMap<String, usize> = HashMap::new();
    let names: HashSet<String> = b.nicks.iter().map(|n| n.name.to_lowercase()).collect();
    for l in b.lines.iter().filter(|l| date(l.time) == Some(d)) {
        if l.kind == Kind::Event {
            match l.prefix.trim() {
                "-->" => out.joins += 1,
                "<--" => out.parts += 1,
                _ => {}
            }
            continue;
        }
        if !talk(l) {
            continue;
        }
        let nick = l.nick.clone().unwrap_or_default();
        let hour = Local
            .timestamp_opt(l.time, 0)
            .single()
            .map_or(0, |t| t.hour() as usize);
        let n = l.message.split_whitespace().count();
        let t = talkers
            .entry(nick.to_lowercase())
            .or_insert_with(|| Talker {
                nick: nick.clone(),
                ..Talker::default()
            });
        t.msgs += 1;
        t.words += n;
        t.hours[hour] += 1;
        out.msgs += 1;
        out.words += n;
        out.links += l.urls.len();
        out.hours[hour] += 1;
        for w in l.message.split_whitespace() {
            let w = nick_or_word(w, |n| names.contains(n));
            if names.contains(&w) && w != nick.to_lowercase() {
                *mentioned.entry(w).or_default() += 1;
            } else if word_ok(&w) {
                *words.entry(w).or_default() += 1;
            }
        }
    }
    out.board = talkers.into_values().collect();
    out.board
        .sort_by(|a, b| b.msgs.cmp(&a.msgs).then(a.nick.cmp(&b.nick)));
    let top = |m: HashMap<String, usize>| {
        let mut v: Vec<(String, usize)> = m.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.truncate(10);
        v
    };
    out.words_top = top(words);
    // A mention takes the spelling of the nick list.
    out.mentioned = top(mentioned)
        .into_iter()
        .map(|(n, c)| {
            let name = b
                .nicks
                .iter()
                .find(|x| x.name.to_lowercase() == n)
                .map_or(n, |x| x.name.clone());
            (name, c)
        })
        .collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Nick;

    fn line(time: i64, nick: &str, msg: &str) -> Line {
        Line {
            time,
            prefix: String::new(),
            nick: Some(nick.into()),
            message: msg.into(),
            urls: crate::proto::find_urls(msg),
            paint: Vec::new(),
            kind: Kind::Msg,
            highlight: false,
            own: false,
            ..Default::default()
        }
    }

    #[test]
    fn finds_nicks_with_signs() {
        let known = |n: &str| ["ann", "ann_", "[bo]"].contains(&n);
        let word = |w| nick_or_word(w, known);
        assert_eq!(word("Ann_:"), "ann_");
        assert_eq!(word("[bo],"), "[bo]");
        assert_eq!(word("(ann)"), "ann");
        assert_eq!(word("\"hello\"!"), "hello");
    }

    #[test]
    fn counts_a_day() {
        let base = Local
            .with_ymd_and_hms(2026, 12, 20, 9, 0, 0)
            .single()
            .unwrap()
            .timestamp();
        let mut b = Buffer {
            nicks: ["ann", "Bob"]
                .iter()
                .map(|n| Nick {
                    prefix: String::new(),
                    name: n.to_string(),
                })
                .collect(),
            ..Buffer::default()
        };
        b.lines = vec![
            line(base - 86400, "ann", "yesterday"),
            line(base, "ann", "morning bob, coffee coffee?"),
            line(base + 3600, "bob", "see http://h/x"),
            line(base + 7200, "ann", "coffee is good"),
        ];
        let mut join = line(base + 60, "", "carl has joined");
        join.kind = Kind::Event;
        join.prefix = "-->".into();
        b.lines.push(join);
        assert_eq!(days(&b).len(), 2);
        let d = day(&b, date(base).unwrap());
        assert_eq!((d.msgs, d.links, d.joins), (3, 1, 1));
        assert_eq!(d.board[0].nick, "ann");
        assert_eq!(d.board[0].msgs, 2);
        assert_eq!(d.words_top[0], ("coffee".to_string(), 3));
        assert_eq!(d.mentioned, vec![("Bob".to_string(), 1)]);
        assert_eq!(d.busiest().map(|(h, _)| h), Some(9));
    }
}
