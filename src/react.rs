use std::collections::{HashMap, HashSet};

use unicode_segmentation::UnicodeSegmentation;

use crate::model::{Buffer, Kind};

// WeeChat drops TAGMSG, so two triggers print the reactions and the typing notices in buffers of
// their own. It splits the commands before it puts the data in, so the text of others is never a
// command. A typing notice is old after some seconds, so its buffer keeps only the last one.
pub const BUFFER: &str = "core.tjattui";
pub const TYPING: &str = "core.tjattui_typing";
pub const ADD_TRIGGERS: [&str; 2] = [
    "/trigger addreplace tjattui signal \"*,irc_in2_tagmsg\" \
    \"${tg_signal_data} =~ [+]draft/(un)?react=\" \"\" \
    \"/buffer add tjattui;/buffer hide core.tjattui;\
    /print -buffer core.tjattui -tags no_log,notify_none ${tg_signal} ${tg_signal_data}\"",
    "/trigger addreplace tjattui_typing signal \"*,irc_in2_tagmsg\" \
    \"${tg_signal_data} =~ [+]typing=\" \"\" \
    \"/buffer add tjattui_typing;/buffer hide core.tjattui_typing;\
    /buffer clear core.tjattui_typing;\
    /print -buffer core.tjattui_typing -tags no_log,notify_none ${tg_signal} ${tg_signal_data}\"",
];
pub const DEL_TRIGGERS: [&str; 2] = ["/trigger del tjattui", "/trigger del tjattui_typing"];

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

// A reaction from a message tag (https://ircv3.net/specs/client-tags/react).
#[derive(Debug, Clone, PartialEq)]
pub struct React {
    // The msgid of the message.
    pub id: String,
    pub emoji: String,
    pub nick: String,
}

#[derive(Debug, PartialEq)]
pub struct Tagmsg {
    pub server: String,
    pub target: String,
    pub nick: String,
    // false takes the reaction away, or ends the typing.
    pub on: bool,
    // None is a typing notice.
    pub react: Option<React>,
}

// A line of a trigger: "<server>,irc_in2_TAGMSG @<tags> :<nick>!<host> TAGMSG <target>".
pub fn tagmsg(line: &str) -> Option<Tagmsg> {
    let mut words = line.split(' ').filter(|w| !w.is_empty());
    let (server, _) = words.next()?.rsplit_once(",irc_in2_")?;
    let tags = words.next()?.strip_prefix('@')?;
    let nick = words.next()?.strip_prefix(':')?.split('!').next()?;
    let target = words.nth(1)?.trim_start_matches(':');
    let tag = |key: &str| {
        tags.split(';')
            .filter_map(|t| t.split_once('='))
            .find(|(k, v)| *k == key && !v.is_empty())
            .map(|(_, v)| unescape_tag(v))
    };
    let react = |emoji: String| {
        emojis(&emoji)?;
        Some(React {
            // A line tag of WeeChat has ";" for ",", and Line::id comes from one.
            id: tag("+draft/reply")
                .or_else(|| tag("+reply"))?
                .replace(',', ";"),
            emoji,
            nick: nick.into(),
        })
    };
    let (on, react) = if let Some(e) = tag("+draft/react") {
        (true, Some(react(e)?))
    } else if let Some(e) = tag("+draft/unreact") {
        (false, Some(react(e)?))
    } else {
        // https://ircv3.net/specs/client-tags/typing
        (tag("+typing")? == "active", None)
    };
    Some(Tagmsg {
        server: server.into(),
        target: target.into(),
        nick: nick.into(),
        on,
        react,
    })
}

// If the CLIENTTAGDENY of a network blocks reactions. "*" is each tag, "-" an exception
// (https://ircv3.net/specs/extensions/message-tags#rpl_isupport-tokens).
pub fn denied(list: &str) -> bool {
    let has = |t: &str| list.split(',').any(|x| x == t);
    ["draft/react", "draft/reply"]
        .iter()
        .any(|t| has(t) || has("*") && !has(&format!("-{t}")))
}

// https://ircv3.net/specs/extensions/message-tags#escaping-values
fn unescape_tag(v: &str) -> String {
    let mut out = String::new();
    let mut it = v.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => out.extend(it.next().map(|c| match c {
                ':' => ';',
                's' => ' ',
                'r' => '\r',
                'n' => '\n',
                c => c,
            })),
            c => out.push(c),
        }
    }
    out
}

fn emoji_char(c: char) -> bool {
    matches!(c as u32,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2190..=0x21FF
        | 0x2300..=0x23FF | 0x200D | 0xFE0F | 0x20E3 | 0xE0020..=0xE007F)
}

// The emoji of a reaction text, or None.
pub fn emojis(text: &str) -> Option<Vec<String>> {
    // One emoji can be a long chain of joined ones, so the chars have a limit too.
    let signs = text.graphemes(true).filter(|g| *g != " ").count();
    if signs > 3 || text.chars().count() > 30 {
        return None;
    }
    let parts: Vec<&str> = text.split(' ').collect();
    parts
        .iter()
        .map(|p| {
            (!p.is_empty() && p.chars().all(emoji_char) && p.chars().any(|c| c as u32 >= 0x2190))
                .then(|| p.to_string())
        })
        .collect()
}

// The reactions of each line by its index, and the indexes of the reaction lines.
pub fn reactions(b: &Buffer) -> (HashMap<usize, Vec<Reaction>>, HashSet<usize>) {
    let lines = &b.lines;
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
                .find(|&j| lines[j].talk() && !hidden.contains(&j) && lines[j].by(target))
        });
        let Some(p) = parent else {
            continue;
        };
        hidden.insert(i);
        let who = l.nick.clone().unwrap_or_default();
        let chips = out.entry(p).or_default();
        for e in list {
            count(chips, e, &who, l.own);
        }
    }
    if !b.reacts.is_empty() {
        let ids: HashMap<&str, usize> = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.talk())
            .filter_map(|(i, l)| Some((l.id.as_deref()?, i)))
            .collect();
        for r in &b.reacts {
            if let Some(i) = ids.get(r.id.as_str()) {
                let mine = r.nick.eq_ignore_ascii_case(&b.me);
                count(out.entry(*i).or_default(), r.emoji.clone(), &r.nick, mine);
            }
        }
    }
    (out, hidden)
}

// A nick counts once for each emoji.
fn count(chips: &mut Vec<Reaction>, emoji: String, who: &str, mine: bool) {
    if let Some(r) = chips.iter_mut().find(|r| r.emoji == emoji) {
        if !r.nicks.iter().any(|n| n.eq_ignore_ascii_case(who)) {
            r.nicks.push(who.to_string());
        }
        r.mine |= mine;
    } else if chips.len() < 12 {
        chips.push(Reaction {
            emoji,
            nicks: vec![who.to_string()],
            mine,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Line;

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
        let mut b = Buffer {
            lines,
            me: "me".into(),
            ..Default::default()
        };
        let (r, hidden) = reactions(&b);
        assert_eq!(hidden, HashSet::from([1, 2]));
        let chips = &r[&0];
        assert_eq!(chips.len(), 2);
        assert_eq!(chips[0].emoji, "👍");
        assert_eq!(chips[0].nicks, vec!["bob", "me"]);
        assert!(chips[0].mine);
        assert_eq!(chips[1].emoji, "❤️");
        assert_eq!(emojis("©"), None);
        assert_eq!(emojis("👍👍 🎉"), Some(vec!["👍👍".into(), "🎉".into()]));
        assert_eq!(emojis("👍👍👍👍"), None);
        assert_eq!(emojis(&["👍"; 20].join("\u{200d}")), None);

        // The same nick with a tag counts once, and an unknown message drops the reaction.
        b.lines[0].id = Some("a1".into());
        b.reacts = [("a1", "bob"), ("a1", "zoe"), ("a1", "ME"), ("zz", "zoe")]
            .map(|(id, nick)| React {
                id: id.into(),
                emoji: "👍".into(),
                nick: nick.into(),
            })
            .into();
        let (r, _) = reactions(&b);
        assert_eq!(r.len(), 1);
        assert_eq!(r[&0][0].nicks, vec!["bob", "me", "zoe"]);
    }

    #[test]
    fn knows_a_network_that_blocks_reactions() {
        // The value of Libera.Chat on 2026-12-22.
        assert!(denied("*,-channel-context,-typing"));
        assert!(denied("draft/react"));
        assert!(denied("*,-draft/react"));
        assert!(!denied("*,-draft/react,-draft/reply"));
        assert!(!denied("typing"));
        assert!(!denied(""));
    }

    #[test]
    fn reads_a_line_of_the_trigger() {
        let line = |tags: &str| format!("v3,irc_in2_TAGMSG @{tags} :zoe!z@host TAGMSG #v3");
        let got = tagmsg(&line("msgid=x;+draft/react=👍;+draft/reply=a\\:b,c")).unwrap();
        assert_eq!(
            (got.server.as_str(), got.target.as_str(), got.on),
            ("v3", "#v3", true)
        );
        let react = got.react.unwrap();
        assert_eq!((got.nick.as_str(), react.nick.as_str()), ("zoe", "zoe"));
        assert_eq!((react.id.as_str(), react.emoji.as_str()), ("a;b;c", "👍"));
        for (value, on) in [("active", true), ("paused", false), ("done", false)] {
            let got = tagmsg(&line(&format!("+typing={value}"))).unwrap();
            assert_eq!((got.on, got.react), (on, None));
        }
        let off = tagmsg(&line("+draft/unreact=❤️;+reply=a")).unwrap();
        assert!(!off.on);
        for bad in [
            "+draft/react=👍",
            "+draft/react=;+draft/reply=a",
            "+draft/react=lol;+draft/reply=a",
            "+draft/react=👍\\s👍\\s👍\\s👍;+draft/reply=a",
            "+typing=",
        ] {
            assert_eq!(tagmsg(&line(bad)), None, "{bad}");
        }
        for bad in [
            "",
            "hello",
            "v3,irc_in2_TAGMSG",
            "v3,irc_in2_TAGMSG :zoe!z@h TAGMSG #v3",
        ] {
            assert_eq!(tagmsg(bad), None, "{bad}");
        }
    }
}
