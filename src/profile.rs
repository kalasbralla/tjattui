use std::collections::HashMap;

use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike};

use crate::model::{Buffer, Kind, Line};

// What the backlog tells of one nick, for its profile page.
#[derive(Debug, Default)]
pub struct Facts {
    pub msgs: usize,
    pub words: usize,
    pub links: usize,
    pub questions: usize,
    // The percent of the messages of the buffer.
    pub share: usize,
    // The place among the talkers of the buffer (1 is the most messages), and their count.
    pub rank: usize,
    pub talkers: usize,
    pub first: Option<i64>,
    pub last: Option<i64>,
    pub days: usize,
    // The days in a row up to the last day with a message.
    pub streak: usize,
    pub hours: [u64; 24],
    // Monday first, then the hours.
    pub week: [[u64; 24]; 7],
    pub words_top: Vec<(String, usize)>,
    // The nicks that this nick names, and the nicks that name it.
    pub talks_to: Vec<(String, usize)>,
    pub named_by: Vec<(String, usize)>,
    // The talk of the nick in each buffer.
    pub buffers: Vec<(String, usize)>,
    pub longest: Option<String>,
}

impl Facts {
    pub fn avg_words(&self) -> usize {
        self.words.checked_div(self.msgs).unwrap_or(0)
    }

    // Badges with a short reason, from the facts.
    pub fn badges(&self) -> Vec<(&'static str, &'static str)> {
        let mut v = Vec::new();
        let pct = |n: usize| n * 100 / self.msgs.max(1);
        let night: u64 = self.hours[0..5].iter().sum();
        let morning: u64 = self.hours[5..9].iter().sum();
        if self.rank == 1 && self.msgs >= 5 {
            v.push(("chatterbox", "the most messages"));
        }
        if self.msgs >= 5 && pct(night as usize) >= 30 {
            v.push(("night owl", "talks after midnight"));
        }
        if self.msgs >= 5 && pct(morning as usize) >= 30 {
            v.push(("early bird", "talks in the morning"));
        }
        if self.msgs >= 5 && pct(self.links) >= 20 {
            v.push(("link dropper", "shares many links"));
        }
        if self.msgs >= 5 && pct(self.questions) >= 20 {
            v.push(("curious", "asks many questions"));
        }
        if self.msgs >= 5 && self.avg_words() >= 15 {
            v.push(("novelist", "writes long messages"));
        }
        if self.days >= 5 {
            v.push(("regular", "here on many days"));
        }
        if self.msgs > 0 && self.msgs <= 3 {
            v.push(("lurker", "mostly reads"));
        }
        v
    }
}

fn talk(l: &Line) -> bool {
    matches!(l.kind, Kind::Msg | Kind::Action) && l.nick.is_some()
}

fn is(l: &Line, nick: &str) -> bool {
    l.nick
        .as_deref()
        .is_some_and(|n| n.eq_ignore_ascii_case(nick))
}

fn top(m: HashMap<String, usize>, n: usize) -> Vec<(String, usize)> {
    let mut v: Vec<(String, usize)> = m.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v.truncate(n);
    v
}

fn local(time: i64) -> Option<chrono::DateTime<Local>> {
    Local.timestamp_opt(time, 0).single()
}

pub fn facts(b: &Buffer, all: &[&Buffer], nick: &str) -> Facts {
    let mut f = Facts::default();
    let names: HashMap<String, String> = b
        .nicks
        .iter()
        .map(|n| (n.name.to_lowercase(), n.name.clone()))
        .collect();
    let me = nick.to_lowercase();
    let mut per: HashMap<String, usize> = HashMap::new();
    let mut words: HashMap<String, usize> = HashMap::new();
    let mut talks_to: HashMap<String, usize> = HashMap::new();
    let mut named_by: HashMap<String, usize> = HashMap::new();
    let mut dates: Vec<NaiveDate> = Vec::new();
    let mut total = 0;
    for l in b.lines.iter().filter(|l| talk(l)) {
        total += 1;
        let who = l.nick.as_deref().unwrap_or_default();
        *per.entry(who.to_lowercase()).or_default() += 1;
        let mine = is(l, nick);
        for w in l.message.split_whitespace() {
            let w = w
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            if let Some(name) = names.get(&w) {
                if mine && w != me {
                    *talks_to.entry(name.clone()).or_default() += 1;
                } else if !mine && w == me {
                    *named_by.entry(who.to_string()).or_default() += 1;
                }
            } else if mine && w.chars().count() >= 4 && w.chars().all(char::is_alphabetic) {
                *words.entry(w).or_default() += 1;
            }
        }
        if !mine {
            continue;
        }
        f.msgs += 1;
        f.words += l.message.split_whitespace().count();
        f.links += l.urls.len();
        f.questions += usize::from(l.message.trim_end().ends_with('?'));
        f.first = Some(f.first.map_or(l.time, |t| t.min(l.time)));
        f.last = Some(f.last.map_or(l.time, |t| t.max(l.time)));
        if let Some(t) = local(l.time) {
            f.hours[t.hour() as usize] += 1;
            f.week[t.weekday().num_days_from_monday() as usize][t.hour() as usize] += 1;
            if !dates.contains(&t.date_naive()) {
                dates.push(t.date_naive());
            }
        }
        if l.urls.is_empty()
            && f.longest
                .as_ref()
                .is_none_or(|m| l.message.chars().count() > m.chars().count())
        {
            f.longest = Some(l.message.clone());
        }
    }
    f.share = (f.msgs * 100).checked_div(total).unwrap_or(0);
    f.talkers = per.len();
    if f.msgs > 0 {
        f.rank = 1 + per.values().filter(|&&n| n > f.msgs).count();
    }
    dates.sort();
    f.days = dates.len();
    f.streak = dates
        .iter()
        .rev()
        .zip(dates.iter().rev().skip(1))
        .take_while(|(a, b)| (**a - **b).num_days() == 1)
        .count()
        + usize::from(!dates.is_empty());
    f.words_top = top(words, 12);
    f.talks_to = top(talks_to, 5);
    f.named_by = top(named_by, 5);
    let mut bufs: Vec<(String, usize)> = all
        .iter()
        .map(|x| {
            (
                x.name().to_string(),
                x.lines.iter().filter(|l| talk(l) && is(l, nick)).count(),
            )
        })
        .filter(|(_, n)| *n > 0)
        .collect();
    bufs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    bufs.truncate(6);
    f.buffers = bufs;
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Nick;

    fn line(time: i64, nick: &str, msg: &str) -> Line {
        Line {
            time,
            prefix: nick.into(),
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
    fn counts_a_nick() {
        let mut b = Buffer::default();
        for n in ["ann", "bob"] {
            b.nicks.push(Nick {
                prefix: String::new(),
                name: n.into(),
            });
        }
        let day = 86_400;
        b.lines = vec![
            line(0, "ann", "hello bob, look http://x.y/z"),
            line(10, "bob", "ann: nice thing"),
            line(day, "ann", "what is happening today?"),
            line(day + 5, "ann", "something wonderful"),
        ];
        let f = facts(&b, &[&b], "ann");
        assert_eq!(
            (f.msgs, f.links, f.questions, f.share, f.rank),
            (3, 1, 1, 75, 1)
        );
        assert_eq!((f.days, f.streak, f.talkers), (2, 2, 2));
        assert_eq!(f.talks_to, vec![("bob".to_string(), 1)]);
        assert_eq!(f.named_by, vec![("bob".to_string(), 1)]);
        assert!(f.words_top.iter().any(|(w, _)| w == "wonderful"));
        assert_eq!(f.longest.as_deref(), Some("what is happening today?"));
        assert_eq!(f.week.iter().flatten().sum::<u64>(), 3);
        assert!(f.badges().iter().any(|(b, _)| *b == "lurker"));
    }
}
