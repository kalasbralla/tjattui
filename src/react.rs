use std::collections::{HashMap, HashSet};

use crate::model::{Kind, Line};

// The fallback grammar of tjatt: "<nick>: <1 to 3 emoji>" with nothing else is a reaction on
// the newest message of <nick> in the 10 minutes and 500 lines before it
// (tjatt/src/addon/fallback.ts, react, and SHORT_REPLY_MS).
const WINDOW: i64 = 600;
const LOOKBACK: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub struct Reaction {
    pub emoji: String,
    pub nicks: Vec<String>,
    pub mine: bool,
}

fn emoji_char(c: char) -> bool {
    matches!(c as u32,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2190..=0x21FF
        | 0x2300..=0x23FF | 0x200D | 0xFE0F | 0x20E3 | 0xE0020..=0xE007F)
}

// The emoji of a reaction text, or None.
fn emojis(text: &str) -> Option<Vec<String>> {
    let parts: Vec<&str> = text.split(' ').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    parts
        .iter()
        .map(|p| {
            (!p.is_empty() && p.chars().all(emoji_char) && p.chars().any(|c| c as u32 >= 0x2190))
                .then(|| p.to_string())
        })
        .collect()
}

fn talk(l: &Line) -> bool {
    matches!(l.kind, Kind::Msg | Kind::Action) && l.nick.is_some()
}

// The reactions of each line by its index, and the indexes of the reaction lines.
pub fn reactions(lines: &[Line]) -> (HashMap<usize, Vec<Reaction>>, HashSet<usize>) {
    let mut out: HashMap<usize, Vec<Reaction>> = HashMap::new();
    let mut hidden = HashSet::new();
    for (i, l) in lines.iter().enumerate() {
        if l.kind != Kind::Msg {
            continue;
        }
        let Some((target, rest)) = l.message.split_once(": ") else {
            continue;
        };
        if target.is_empty() || target.contains(' ') {
            continue;
        }
        let Some(list) = emojis(rest.trim_end()) else {
            continue;
        };
        // A reply names its message. Else it is the newest one of the nick.
        let answered = l
            .reply
            .as_ref()
            .and_then(|id| lines[..i].iter().rposition(|p| p.id.as_ref() == Some(id)));
        let parent = answered.or_else(|| {
            (i.saturating_sub(LOOKBACK)..i)
                .rev()
                .take_while(|&j| l.time.saturating_sub(lines[j].time) <= WINDOW)
                .find(|&j| {
                    talk(&lines[j])
                        && !hidden.contains(&j)
                        && lines[j]
                            .nick
                            .as_deref()
                            .is_some_and(|n| n.eq_ignore_ascii_case(target))
                })
        });
        let Some(p) = parent else {
            continue;
        };
        hidden.insert(i);
        let who = l.nick.clone().unwrap_or_default();
        let chips = out.entry(p).or_default();
        for e in list {
            if let Some(r) = chips.iter_mut().find(|r| r.emoji == e) {
                if !r.nicks.iter().any(|n| n.eq_ignore_ascii_case(&who)) {
                    r.nicks.push(who.clone());
                }
                r.mine |= l.own;
            } else if chips.len() < 12 {
                chips.push(Reaction {
                    emoji: e,
                    nicks: vec![who.clone()],
                    mine: l.own,
                });
            }
        }
    }
    (out, hidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(time: i64, nick: &str, msg: &str) -> Line {
        Line {
            time,
            prefix: nick.into(),
            nick: Some(nick.into()),
            message: msg.into(),
            urls: Vec::new(),
            paint: Vec::new(),
            kind: Kind::Msg,
            highlight: false,
            own: nick == "me",
            ..Default::default()
        }
    }

    #[test]
    fn finds_reactions() {
        let lines = vec![
            line(0, "ann", "hi all"),
            line(10, "bob", "ann: 👍"),
            line(20, "me", "ann: 👍 ❤️"),
            line(30, "bob", "ann: 👍 yes"),
            line(40, "cid", "zed: 🎉"),
            line(2000, "bob", "ann: 😂"),
        ];
        let (r, hidden) = reactions(&lines);
        assert_eq!(hidden, HashSet::from([1, 2]));
        let chips = &r[&0];
        assert_eq!(chips.len(), 2);
        assert_eq!(chips[0].emoji, "👍");
        assert_eq!(chips[0].nicks, vec!["bob", "me"]);
        assert!(chips[0].mine);
        assert_eq!(chips[1].emoji, "❤️");
        assert_eq!(emojis("©"), None);
        assert_eq!(emojis("👍👍 🎉"), Some(vec!["👍👍".into(), "🎉".into()]));
    }
}
