// The shortcodes of the input, with the names of GitHub and Slack. The codepoints come from the
// Unicode names (Python unicodedata.lookup).
pub const EMOJI: &[(&str, &str)] = &[
    ("+1", "\u{1f44d}"),
    ("-1", "\u{1f44e}"),
    ("100", "\u{1f4af}"),
    ("angry", "\u{1f620}"),
    ("beer", "\u{1f37a}"),
    ("blush", "\u{1f60a}"),
    ("bug", "\u{1f41b}"),
    ("cat", "\u{1f431}"),
    ("check", "\u{2705}"),
    ("chess", "\u{265f}"),
    ("clap", "\u{1f44f}"),
    ("coffee", "\u{2615}"),
    ("computer", "\u{1f4bb}"),
    ("crab", "\u{1f980}"),
    ("cry", "\u{1f622}"),
    ("dog", "\u{1f436}"),
    ("eyes", "\u{1f440}"),
    ("fire", "\u{1f525}"),
    ("grin", "\u{1f601}"),
    ("heart", "\u{2764}"),
    ("heart_eyes", "\u{1f60d}"),
    ("joy", "\u{1f602}"),
    ("kiss", "\u{1f618}"),
    ("moon", "\u{1f319}"),
    ("muscle", "\u{1f4aa}"),
    ("nerd", "\u{1f913}"),
    ("ok", "\u{1f44c}"),
    ("party", "\u{1f973}"),
    ("penguin", "\u{1f427}"),
    ("pizza", "\u{1f355}"),
    ("pray", "\u{1f64f}"),
    ("rainbow", "\u{1f308}"),
    ("rocket", "\u{1f680}"),
    ("see_no_evil", "\u{1f648}"),
    ("shrug", "\u{1f937}"),
    ("skull", "\u{1f480}"),
    ("smile", "\u{1f604}"),
    ("sob", "\u{1f62d}"),
    ("sparkles", "\u{2728}"),
    ("sparkling_heart", "\u{1f496}"),
    ("star", "\u{2b50}"),
    ("sun", "\u{2600}"),
    ("sunglasses", "\u{1f60e}"),
    ("tada", "\u{1f389}"),
    ("thinking", "\u{1f914}"),
    ("unicorn", "\u{1f984}"),
    ("warning", "\u{26a0}"),
    ("wave", "\u{1f44b}"),
    ("wink", "\u{1f609}"),
    ("x", "\u{274c}"),
    ("zap", "\u{26a1}"),
];

// The common commands of WeeChat and IRC, for Tab at the start of the input.
pub const COMMANDS: &[&str] = &[
    "/away", "/ban", "/buffer", "/close", "/ctcp", "/deop", "/devoice", "/ignore", "/invite",
    "/join", "/kick", "/kickban", "/knock", "/list", "/me", "/mode", "/msg", "/names", "/nick",
    "/notice", "/notify", "/op", "/part", "/query", "/quiet", "/quit", "/save", "/set", "/setname",
    "/topic", "/unban", "/unquiet", "/voice", "/whois", "/whowas",
];

pub fn get(name: &str) -> Option<&'static str> {
    EMOJI.iter().find(|(n, _)| *n == name).map(|(_, e)| *e)
}

// The emoji whose names start with prefix.
pub fn starting(prefix: &str) -> Vec<&'static str> {
    EMOJI
        .iter()
        .filter(|(n, _)| n.starts_with(prefix))
        .map(|(_, e)| *e)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_emoji() {
        assert_eq!(get("heart"), Some("\u{2764}"));
        assert_eq!(get("nope"), None);
        assert_eq!(starting("he"), vec!["\u{2764}", "\u{1f60d}"]);
        assert!(EMOJI.windows(2).all(|w| w[0].0 < w[1].0));
    }
}
