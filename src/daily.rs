use std::collections::HashMap;

use chrono::{Local, NaiveDate, TimeZone, Timelike};

use crate::model::{Buffer, Kind, Line};

#[derive(Debug, Clone, Default)]
pub struct Talker {
    pub nick: String,
    pub msgs: usize,
    pub words: usize,
    pub links: usize,
    pub questions: usize,
    pub first: i64,
    pub last: i64,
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
    // The nick and the text of the longest message.
    pub longest: Option<(String, String)>,
}

impl Day {
    pub fn busiest(&self) -> Option<(usize, u64)> {
        let n = *self.hours.iter().max()?;
        let h = self.hours.iter().position(|x| *x == n)?;
        (n > 0).then_some((h, n))
    }

    // The first and the last talker of the day.
    pub fn early(&self) -> Option<&Talker> {
        self.board.iter().min_by_key(|t| t.first)
    }

    pub fn late(&self) -> Option<&Talker> {
        self.board.iter().max_by_key(|t| t.last)
    }

    pub fn most<F: Fn(&Talker) -> usize>(&self, f: F) -> Option<&Talker> {
        self.board.iter().filter(|t| f(t) > 0).max_by_key(|t| f(t))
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

pub fn day(b: &Buffer, d: NaiveDate) -> Day {
    let mut out = Day::default();
    let mut talkers: HashMap<String, Talker> = HashMap::new();
    let mut words: HashMap<String, usize> = HashMap::new();
    let mut mentioned: HashMap<String, usize> = HashMap::new();
    let names: Vec<String> = b.nicks.iter().map(|n| n.name.to_lowercase()).collect();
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
                first: l.time,
                ..Talker::default()
            });
        t.msgs += 1;
        t.words += n;
        t.links += l.urls.len();
        t.questions += usize::from(l.message.trim_end().ends_with('?'));
        t.first = t.first.min(l.time);
        t.last = t.last.max(l.time);
        t.hours[hour] += 1;
        out.msgs += 1;
        out.words += n;
        out.links += l.urls.len();
        out.hours[hour] += 1;
        if out
            .longest
            .as_ref()
            .is_none_or(|(_, m)| l.message.chars().count() > m.chars().count())
            && l.urls.is_empty()
        {
            out.longest = Some((nick.clone(), l.message.clone()));
        }
        for w in l.message.split_whitespace() {
            let w = w
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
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
            topic: false,
        }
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
        assert_eq!(d.board[0].questions, 1);
        assert_eq!(d.early().unwrap().nick, "ann");
        assert_eq!(d.late().unwrap().nick, "ann");
        assert_eq!(d.most(|t| t.links).unwrap().nick, "bob");
        assert_eq!(d.words_top[0], ("coffee".to_string(), 3));
        assert_eq!(d.mentioned, vec![("Bob".to_string(), 1)]);
        assert_eq!(d.busiest().map(|(h, _)| h), Some(9));
        assert_eq!(d.longest.unwrap().1, "morning bob, coffee coffee?");
    }
}
