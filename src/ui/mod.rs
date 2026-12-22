use std::collections::{HashMap, HashSet};
use std::ops::Range;

use chrono::Local;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Offset, Position, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, Padding, Paragraph, Scrollbar, ScrollbarOrientation,
    ScrollbarState, Shadow, Sparkline, Wrap,
};
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::{CropOptions, FilterType, FontSize, Resize, StatefulImage};
use tachyonfx::{CellFilter, Effect, Interpolation, Motion, fx};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::app::{
    App, Conn, Drag, InfoHit, MENU, PROFILE_TABS, Scope, Target, hint_label, panel_size,
};
use crate::config::{Air, MsgStyle, PANELS, UiConfig};
use crate::model::{self, Buffer, Kind};
use crate::preview::{self, Cache, Card, Preview, VIDEO_COLS};

mod chat;
mod chrome;
mod message;
mod pages;
mod popups;
mod sidebar;
mod widgets;

pub use chat::Anchor;
use chat::*;
use chrome::*;
use message::*;
use pages::*;
use popups::*;
use sidebar::*;
use widgets::*;

pub const KEYS: [(&str, &str); 44] = [
    ("C-k", "jump to a buffer, fuzzy"),
    ("C-f", "search, Tab: all buffers, links"),
    ("M-l", "search the links of all buffers"),
    ("C-n / C-p", "next / previous buffer"),
    ("M-Up / M-Down", "previous / next buffer"),
    ("Esc 1, M-1", "buffer 1, up to 0 for buffer 10"),
    ("M-a", "next private message or activity"),
    ("M-h", "hide the buffer"),
    ("M-r, 2x click", "reply, M-r again: an older one"),
    ("  only emoji", "a reaction, or click one in the reply bar"),
    ("click", "a buffer, link, image, video or nick"),
    ("drag", "select text in the chat, it is copied"),
    ("right click", "copy the message under the mouse"),
    ("PgUp / PgDn", "scroll, also the wheel"),
    ("M-Enter", "a line break, if the network has it"),
    ("Up / Down", "your earlier messages"),
    ("Tab", "complete a nick"),
    ("C-o", "hints on the links, images and videos"),
    ("  a-z / A-Z", "open / open in the browser"),
    ("  Enter", "open the newest link"),
    ("image", "Left/Right more, o browser, Esc close"),
    ("video site", "opens in mpv, with sound"),
    ("video file", "plays muted in the chat"),
    ("  M-v", "full screen, Space pause, m mpv"),
    ("  M-p / Esc", "pause / stop"),
    ("M-u", "links of the nick at the cursor"),
    ("click nick", "the page of the nick"),
    ("  Tab / l / m", "page: tabs / links / mention"),
    ("Esc", "all links again"),
    ("M-g, ▦", "gallery of all images, Esc back"),
    ("wheel", "over a panel scrolls the panel"),
    ("F1", "settings, panels and keys"),
    ("F2", "sidebar"),
    ("F3", "channel list"),
    ("F4", "minimal mode"),
    ("F5", "dashboard: stat row"),
    ("F6", "themes, with a live preview"),
    ("F7", "daily stats, ←/→ for other days"),
    ("F8", "a random theme"),
    ("F10, click ≡", "open the menu"),
    ("C-c, /quit", "quit"),
    ("", ""),
    ("style", "F1: slack, rail or classic"),
    ("panels", "F1: images, links, nicks, stats"),
];
use crate::daily;
use crate::settings::{self, Hit, Page, SECTIONS, Value};
use crate::theme::{self, NickLook, Theme};
use crate::video;

const RAIL: &str = "▎";
// The avatar chip and a space.
const AVATAR_W: usize = 4;
// Smaller windows are minimal.
const COMPACT_W: u16 = 90;
const COMPACT_H: u16 = 16;

fn t() -> &'static Theme {
    theme::get()
}

// The color of the nick in this frame: its own color in the open buffer, else from the theme.
fn nick_color(nick: &str) -> Color {
    NICKS
        .with_borrow(|m| m.get(&nick.to_lowercase()).copied())
        .unwrap_or_else(|| t().nick(nick))
}

// A nick in the look of the theme. Returns the spans and their width.
fn nick_spans(nick: &str, color: Color) -> Vec<Span<'static>> {
    match t().nick_look {
        NickLook::Bold => vec![bold(nick.to_string(), color)],
        NickLook::Underline => vec![bold(nick.to_string(), color).underlined()],
        NickLook::Brackets => vec![dim("‹"), bold(nick.to_string(), color), dim("›")],
        NickLook::Pill => {
            let (a, b) = caps();
            vec![Span::styled(
                format!("{a}{nick}{b}"),
                Style::new()
                    .fg(color)
                    .bg(theme::mix(color, t().bg, 0.16))
                    .bold(),
            )]
        }
    }
}

thread_local! {
    // The glow of mentions in this frame (App::pulse), for the classic and rail styles.
    static GLOW: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    // True while the sidebar is on screen, for the width of the nick column.
    static SIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    // The colors of the nicks of the open buffer, each one of its own (Theme::assign).
    static NICKS: std::cell::RefCell<HashMap<String, Color>> = std::cell::RefCell::new(HashMap::new());
    // The theme and the names that NICKS was made for. Theme::assign takes about 60 ms for a
    // channel of 650 nicks, so it runs only when they change.
    static NICKS_OF: std::cell::RefCell<(usize, Vec<String>)> = const { std::cell::RefCell::new((usize::MAX, Vec::new())) };
    // The images of this frame. A popup removes the ones under it, as a sixel would cover it.
    static DRAWN: std::cell::RefCell<Vec<Rect>> = const { std::cell::RefCell::new(Vec::new()) };
    // The area of the popup of this frame, for its sweep in.
    static POPUP: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
    // True while the sidebar draws its panels as sections of one box.
    static SECTION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn draw(f: &mut Frame, app: &mut App) {
    crate::icons::set_nerd(app.ui.nerd_icons);
    color_nicks(app);
    DRAWN.with_borrow_mut(Vec::clear);
    app.hits.clear();
    app.spots.clear();
    app.set_hits.clear();
    app.nick_hits.clear();
    app.buffer_hits.clear();
    app.tab_hits.clear();
    app.edges.clear();
    app.scroll_rects.clear();
    app.panel_rects.clear();
    app.closers.clear();
    app.menu_rect = None;
    app.menu_skip = 0;

    draw_main(f, app);
    app.hint_targets = hint_targets(&app.spots);
    draw_selection(f, app);
    draw_hints(f, app);
    draw_menu(f, app);
    draw_link_info(f, app);
    draw_topic(f, app);
    draw_picker(f, app);
    draw_switcher(f, app);
    draw_search(f, app);
    let toast = draw_toast(f, app);
    draw_viewer(f, app);
    hover(f, app);
    round_caps(f);
    effects(f, app, toast);
    fix_emoji(f.buffer_mut());
}

// Gives each nick of the open buffer its color, when the nicks or the theme changed.
fn color_nicks(app: &App) {
    let mut names: Vec<String> = Vec::new();
    if let Some(b) = app.buffer() {
        let mut seen: HashSet<&str> = HashSet::new();
        names.extend(b.nicks.iter().map(|n| n.name.clone()));
        let talkers = b.lines.iter().filter_map(|l| l.nick.as_deref());
        names.extend(talkers.filter(|n| seen.insert(n)).map(String::from));
    }
    let theme = theme::index();
    let (same_theme, same) = NICKS_OF.with_borrow(|k| (k.0 == theme, k.1 == names));
    if same_theme && same {
        return;
    }
    // The nicks that are still here keep their colors, unless the theme changed.
    let old = if same_theme {
        NICKS.take()
    } else {
        HashMap::new()
    };
    NICKS.set(t().assign(&names, &old));
    NICKS_OF.set((theme, names));
}

// What the hint labels open: the menu, then the links and the images from the bottom.
fn hint_targets(spots: &[(u16, u16, Target)]) -> Vec<Target> {
    let mut all: Vec<&(u16, u16, Target)> = spots.iter().collect();
    all.sort_by_key(|(_, y, t)| (*t != Target::Menu, std::cmp::Reverse(*y)));
    let mut out: Vec<Target> = Vec::new();
    for (_, _, t) in all {
        if !out.contains(t) {
            out.push(t.clone());
        }
    }
    out
}

// ratatui prints a blank after an emoji with U+FE0F and does not move the cursor before it, so
// the rest of the row shifts by one cell. A forced width leaves that blank out.
fn fix_emoji(buf: &mut ratatui::buffer::Buffer) {
    use ratatui::buffer::{CellDiffOption, CellWidth};
    for c in &mut buf.content {
        if c.diff_option == CellDiffOption::None && c.symbol().contains('\u{fe0f}') {
            let width = std::num::NonZeroU16::new(c.cell_width());
            c.diff_option = width.map_or(CellDiffOption::None, CellDiffOption::ForcedWidth);
        }
    }
}

// An image is out of each effect. One cell of a sixel holds the whole image, and kitty has the id
// of the image in the text color, so a change of the color sends the image again or hides it.
fn on_text(effect: Effect, area: Rect) -> Effect {
    use ratatui::buffer::CellDiffOption;
    let text = CellFilter::eval_cell(|c| c.diff_option == CellDiffOption::None);
    effect.with_filter(text).with_area(area)
}

// The animations of tachyonfx run over the drawn buffer, at the end of each frame.
fn effects(f: &mut Frame, app: &mut App, toast: Option<Rect>) {
    let now = std::time::Instant::now();
    let dt = (now - app.fx_last).min(std::time::Duration::from_millis(50));
    app.fx_last = now;
    let popup = POPUP.take();
    let page = if app.settings.is_some() {
        "settings"
    } else {
        app.view()
    };
    let now_at = Some((page, app.current.clone()));
    let from = std::mem::replace(&mut app.fx_at, now_at);
    if !app.ui.effects {
        app.fx_theme = None;
        return;
    }
    let area = f.area();
    if !app.fx_started {
        app.fx_started = true;
        let header = Rect { height: 1, ..area };
        let effect = fx::coalesce((900, Interpolation::QuadOut));
        app.fx.add_effect(on_text(effect, header));
    }
    if let Some(from) = from.filter(|p| Some(p) != app.fx_at.as_ref()) {
        // Another buffer changes the chat, another page all under the header.
        let r = if from.0 == page && page == "chat" {
            app.chat_rect
        } else {
            Rect {
                y: area.y + area.height.min(2),
                height: area.height.saturating_sub(2),
                ..area
            }
        };
        let effect = fx::fade_from_fg(t().bg, (180, Interpolation::QuadOut));
        app.fx.add_unique_effect("page", on_text(effect, r));
    }
    if let Some(r) = toast {
        let effect = fx::sweep_in(
            Motion::RightToLeft,
            8,
            0,
            t().bg,
            (240, Interpolation::QuadOut),
        );
        app.fx.add_unique_effect("toast", on_text(effect, r));
    }
    if let Some((fg, bg)) = app.fx_theme.take() {
        let effect = fx::fade_from(fg, bg, (450, Interpolation::QuadOut));
        app.fx.add_unique_effect("theme", on_text(effect, area));
    }
    if let Some(r) = popup
        && !app.fx_popup
    {
        let effect = fx::sweep_in(
            Motion::UpToDown,
            6,
            0,
            t().surface,
            (220, Interpolation::QuadOut),
        );
        app.fx.add_unique_effect("popup", on_text(effect, r));
    }
    app.fx_popup = popup.is_some();
    app.fx.process_effects(dt, f.buffer_mut(), area);
}

#[cfg(test)]
mod screen_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_query_that_lowercase_shortens() {
        let spans = marked("ßß", "ẞ", 10);
        assert_eq!(spans[1].content, "ß");
    }

    #[test]
    fn wraps_on_spaces() {
        let s = "hello there world";
        let rows: Vec<&str> = wrap(s, 11).into_iter().map(|r| &s[r]).collect();
        assert_eq!(rows, vec!["hello there", "world"]);
    }

    #[test]
    fn wraps_long_words() {
        let s = "abcdefghij";
        let rows: Vec<&str> = wrap(s, 4).into_iter().map(|r| &s[r]).collect();
        assert_eq!(rows, vec!["abcd", "efgh", "ij"]);
    }

    #[test]
    fn wraps_empty() {
        assert_eq!(wrap("", 5), vec![0..0]);
    }

    #[test]
    fn wraps_at_a_line_break() {
        let rows = |s: &'static str, w| wrap(s, w).into_iter().map(|r| &s[r]).collect::<Vec<_>>();
        assert_eq!(rows("ab\n\ncd\n", 9), ["ab", "", "cd"]);
        assert_eq!(rows("abc\nde fg", 3), ["abc", "de", "fg"]);
        assert_eq!(rows("abc \nde", 3), ["abc", "de"]);
        assert_eq!(fit_left("ab\ncd", 9), "ab cd");
    }

    #[test]
    fn fits_names() {
        assert_eq!(fit_left("stylesroom", 8), "stylesr+");
        assert_eq!(fit_left("ann", 8), "ann");
    }

    fn text(l: &Line) -> String {
        l.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    fn card() -> Preview {
        use crate::preview::Card;
        Preview::card(Card {
            site: "h".into(),
            title: "A page".into(),
            text: "About it".into(),
            ..Card::default()
        })
    }

    #[test]
    fn splits_long_input() {
        let text = "word ".repeat(200);
        let cuts = split_points(&text, "#chan", "me");
        assert!(!cuts.is_empty());
        // Each cut is after a space, and no part is longer than the limit.
        let chars: Vec<char> = text.chars().collect();
        let mut start = 0;
        for &c in &cuts {
            assert_eq!(chars[c - 1], ' ');
            assert!(c - start <= 512);
            start = c;
        }
        assert!(split_points("/join #x", "#chan", "me").is_empty());
        assert!(split_points("short", "#chan", "me").is_empty());
        // Each line of a text with line breaks has its own limit.
        let lines = "word ".repeat(60) + "\n" + &"word ".repeat(60);
        assert!(split_points(&lines, "#chan", "me").is_empty());
    }

    fn style(style: MsgStyle) -> UiConfig {
        UiConfig {
            style,
            air: Air::Speaker,
            ..UiConfig::default()
        }
    }

    #[test]
    fn adds_preview_rows() {
        use crate::preview::tests;
        let b = tests::buffer(&["see http://h/a", "http://h/i.png"]);
        let mut cache = Cache::default();
        cache.insert("http://h/a".into(), card());
        cache.insert("http://h/i.png".into(), tests::image());
        let ui = UiConfig {
            hide_image_urls: false,
            ..style(MsgStyle::Classic)
        };
        let chat = chat_rows(&b, 80, 20, 0, &ui, &cache, ChatOpts::default());
        let rows = chat.rows;
        assert_eq!(rows.len(), 20);
        assert!(text(&rows[9]).contains("see http://h/a"));
        assert!(text(&rows[10]).trim_end().ends_with("▎ \u{f0ac} h"));
        assert!(text(&rows[11]).trim_end().ends_with("▎ A page"));
        assert!(text(&rows[12]).trim_end().ends_with("▎ About it"));
        assert!(text(&rows[13]).contains("http://h/i.png"));
        let slot = |row| {
            (
                row,
                "http://h/i.png".to_string(),
                6,
                crate::preview::IMAGE_COLS,
                false,
                None,
            )
        };
        assert_eq!(chat.slots, vec![slot(14)]);
        assert_eq!(chat.urls, vec!["http://h/i.png", "http://h/a"]);
        let chat = chat_rows(&b, 80, 8, 0, &ui, &cache, ChatOpts::default());
        assert_eq!(chat.slots, vec![slot(2)]);
        let chat = chat_rows(&b, 80, 8, 1, &ui, &cache, ChatOpts::default());
        let (row, _, n, _, _, cut) = chat.slots[0].clone();
        assert_eq!((row, n, cut), (3, 5, Some(false)));
        let chat = chat_rows(&b, 80, 4, 0, &ui, &cache, ChatOpts::default());
        let (row, _, n, _, _, cut) = chat.slots[0].clone();
        assert_eq!((row, n, cut), (0, 4, Some(true)));
        let chat = chat_rows(&b, 80, 3, 0, &ui, &cache, ChatOpts::default());
        assert_eq!(chat.urls, vec!["http://h/i.png"]);
    }

    #[test]
    fn draws_nick_rail() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["hi", "see http://h/a", "yo"]);
        for (l, n) in b.lines.iter_mut().zip(["ann", "ann", "bob"]) {
            l.nick = Some(n.into());
        }
        let mut cache = Cache::default();
        cache.insert("http://h/a".into(), card());
        let ui = style(MsgStyle::Rail);
        let chat = chat_rows(&b, 60, 7, 0, &ui, &cache, ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert!(rows[0].starts_with("       ann ▎hi "));
        assert_eq!(rows[1], "           ▎see http://h/a");
        assert_eq!(rows[2].trim_end(), "           ▎▎ \u{f0ac} h");
        assert_eq!(rows[3].trim_end(), "           ▎▎ A page");
        assert_eq!(rows[4].trim_end(), "           ▎▎ About it");
        assert_eq!(rows[5], "");
        assert!(rows[6].starts_with("       bob ▎yo "));
        for r in [&rows[0], &rows[6]] {
            assert_eq!(r.width(), 60);
        }
        assert_eq!(
            chat.nicks,
            vec![(0, 7, 3, "ann".to_string()), (6, 7, 3, "bob".to_string())]
        );
        let ui = UiConfig {
            timestamps: false,
            ..ui
        };
        let chat = chat_rows(&b, 60, 7, 0, &ui, &cache, ChatOpts::default());
        assert_eq!(text(&chat.rows[6]), "       bob ▎yo");
    }

    #[test]
    fn draws_bubbles() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["hello there"]);
        b.lines[0].nick = Some("me".into());
        b.lines[0].own = true;
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let chat = chat_rows(&b, 60, 2, 0, &ui, &Cache::default(), ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert_eq!(rows[1], "  \u{e0b6} hello there \u{e0b4}");
    }

    #[test]
    fn draws_reactions() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["hi", "ann: 👍"]);
        for (l, n) in b.lines.iter_mut().zip(["ann", "bob"]) {
            l.nick = Some(n.into());
        }
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let chat = chat_rows(&b, 60, 4, 0, &ui, &Cache::default(), ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert!(!rows.iter().any(|r| r.contains("ann: 👍")));
        assert!(rows[3].contains("👍 1"), "{rows:?}");
        let to = Target::React(None, "ann".into(), "👍".into());
        assert_eq!(chat.reacts[0].3, to);
    }

    #[test]
    fn groups_like_slack() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["hi", "see http://h/a", "yo", "--> ann joined"]);
        for (l, n) in b.lines.iter_mut().zip(["ann", "ann", "bob", ""]) {
            l.nick = (!n.is_empty()).then(|| n.into());
        }
        b.lines[3].kind = Kind::Event;
        b.lines[3].prefix = "-->".into();
        let mut cache = Cache::default();
        cache.insert("http://h/a".into(), card());
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let chat = chat_rows(&b, 60, 10, 0, &ui, &cache, ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert_eq!(rows[0], " \u{f004}  \u{e0b6}ann\u{e0b4}");
        assert_eq!(rows[1], "    hi");
        assert_eq!(rows[2], "    see http://h/a");
        assert_eq!(rows[3].trim_end(), "    ▎ \u{f0ac} h");
        assert_eq!(rows[6], "");
        assert_eq!(rows[7], " \u{f004}  \u{e0b6}bob\u{e0b4}");
        assert_eq!(rows[8], "    yo");
        assert_eq!(rows[9], "  → --> ann joined");
        assert_eq!(
            chat.nicks,
            vec![(0, 0, 9, "ann".to_string()), (7, 0, 9, "bob".to_string())]
        );
        assert_eq!(chat.links[0].1.col, 8);
    }

    #[test]
    fn finds_link_cells() {
        use crate::preview::tests;
        let b = tests::buffer(&["see http://h/abcdefgh ok"]);
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Classic)
        };
        let chat = chat_rows(
            &b,
            12 + 1 + 16,
            3,
            0,
            &ui,
            &Cache::default(),
            ChatOpts::default(),
        );
        let url = "http://h/abcdefgh".to_string();
        let link = |col, width, start| Link {
            col,
            width,
            url: url.clone(),
            start,
        };
        assert_eq!(
            chat.links,
            vec![(1, link(12 + 1, 16, true)), (2, link(12 + 1, 1, false)),]
        );
    }

    #[test]
    fn hides_image_links() {
        use crate::preview::tests;
        let mut b = tests::buffer(&["look http://h/i.png wow", "http://h/i.png"]);
        for l in &mut b.lines {
            l.nick = Some("ann".into());
        }
        let mut cache = Cache::default();
        cache.insert("http://h/i.png".into(), tests::image());
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let chat = chat_rows(&b, 60, 14, 0, &ui, &cache, ChatOpts::default());
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert_eq!(rows[0], " \u{f004}  \u{e0b6}ann\u{e0b4}");
        assert_eq!(rows[1], "    look wow");
        assert!(!rows.iter().any(|r| r.contains("http://")));
        // The second line is only the image: no text row, just its slot.
        assert_eq!(chat.slots.len(), 2);
        assert_eq!(chat.slots[0].0, 2);
        assert_eq!(chat.slots[1].0, 8);
        assert!(chat.links.is_empty());
    }

    #[test]
    fn folds_events_and_marks_new() {
        use crate::preview::tests;
        let mut b = tests::buffer(&[
            "hi",
            "ann (a@h) has joined",
            "bob (b@h) has joined",
            "carl (c@h) has quit",
            "yo",
        ]);
        for (i, l) in b.lines.iter_mut().enumerate() {
            l.time = i as i64 * 60;
            l.nick = Some("dan".into());
            if (1..=3).contains(&i) {
                l.kind = Kind::Event;
                l.prefix = if i == 3 { "<--" } else { "-->" }.into();
                l.nick = None;
            }
        }
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Slack)
        };
        let opts = ChatOpts {
            marker: Some(180),
            ..ChatOpts::default()
        };
        let chat = chat_rows(&b, 60, 6, 0, &ui, &Cache::default(), opts);
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert_eq!(rows[0], " \u{f004}  \u{e0b6}dan\u{e0b4}");
        assert_eq!(rows[1], "    hi");
        assert_eq!(rows[2], "    ⇄ 2 joined, 1 left: ann, bob, carl");
        assert!(rows[3].contains("new messages"));
        assert_eq!(rows[4], " \u{f004}  \u{e0b6}dan\u{e0b4}");
        assert_eq!(rows[5], "    yo");
    }

    #[test]
    fn jumps_to_a_line() {
        use crate::preview::tests;
        let msgs: Vec<String> = (0..40).map(|i| format!("line {i}")).collect();
        let mut b = tests::buffer(&msgs.iter().map(String::as_str).collect::<Vec<_>>());
        for (i, l) in b.lines.iter_mut().enumerate() {
            l.time = i as i64;
        }
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Classic)
        };
        let opts = ChatOpts {
            jump: Some((5, "line 5")),
            flash: Some((5, "line 5")),
            ..ChatOpts::default()
        };
        let chat = chat_rows(&b, 40, 10, 0, &ui, &Cache::default(), opts);
        let rows: Vec<String> = chat.rows.iter().map(text).collect();
        assert!(chat.scroll > 0);
        let at = rows.iter().position(|r| r.ends_with("line 5")).unwrap();
        assert!((4..=6).contains(&at), "line 5 is at row {at}");
        assert_eq!(chat.rows[at].style.bg, Some(t().mention));
    }

    #[test]
    fn prints_no_blank_inside_an_emoji() {
        let area = Rect::new(0, 0, 8, 1);
        let mut old = ratatui::buffer::Buffer::empty(area);
        old.set_string(0, 0, "abcdefgh", Style::new());
        let mut new = ratatui::buffer::Buffer::empty(area);
        new.set_string(0, 0, "x\u{2764}\u{fe0f} 1", Style::new());
        fix_emoji(&mut new);
        let xs: Vec<u16> = old.diff_iter(&new).map(|(x, _, _)| x).collect();
        assert_eq!(xs, [0, 1, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn keys_panel_fits_each_row() {
        let w = keys_width();
        let area = Rect::new(0, 0, w, KEYS.len() as u16 + 2);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        ratatui::widgets::Widget::render(keys_panel(), area, &mut buf);
        for (i, (_, what)) in KEYS.iter().enumerate() {
            let row: String = (0..w)
                .map(|x| buf[(x, i as u16 + 1)].symbol().to_string())
                .collect();
            assert!(row.contains(what), "{row}");
        }
    }

    #[test]
    fn keeps_the_time_of_a_long_server_line_apart() {
        use crate::preview::tests;
        let msg = "word ".repeat(20);
        let mut b = tests::buffer(&[msg.trim_end()]);
        b.lines[0].kind = Kind::Other;
        let ui = UiConfig {
            timestamps: true,
            ..style(MsgStyle::Slack)
        };
        let chat = chat_rows(&b, 40, 10, 0, &ui, &Cache::default(), ChatOpts::default());
        let rows: Vec<String> = chat
            .rows
            .iter()
            .map(text)
            .filter(|r| !r.trim().is_empty())
            .collect();
        let clock = clock(b.lines[0].time);
        assert!(rows.iter().all(|r| r.width() <= 40), "{rows:?}");
        assert!(rows[0].ends_with(&format!(" {clock}")), "{rows:?}");
    }

    #[test]
    fn shows_the_message_above_a_reply() {
        let mut b = crate::preview::tests::buffer(&["shall we ship it?", "kim: yes", "kim: when?"]);
        for (l, nick) in b.lines.iter_mut().zip(["kim", "bo", "bo"]) {
            (l.nick, l.prefix, l.kind) = (Some(nick.into()), nick.into(), Kind::Msg);
        }
        b.lines[0].id = Some("m1".into());
        b.lines[1].reply = Some("m1".into());
        b.lines[2].reply = Some("gone".into());
        let ui = UiConfig {
            timestamps: false,
            ..style(MsgStyle::Classic)
        };
        let opts = ChatOpts::default();
        let chat = chat_rows(&b, 60, 6, 0, &ui, &Cache::default(), opts);
        let rows: Vec<String> = chat.rows.iter().map(|r| text(r).trim().into()).collect();
        assert_eq!(
            rows,
            [
                "kim shall we ship it?",
                "",
                "╭ kim shall we ship it?",
                "bo yes",
                "╭ an older message",
                "bo kim: when?"
            ]
        );
        let jumps: Vec<(usize, &str)> = chat.jumps.iter().map(|j| (j.0, j.2.as_str())).collect();
        assert_eq!(jumps, [(2, "shall we ship it?")]);
    }

    #[test]
    fn keeps_the_view_while_scrolled_back() {
        use crate::preview::tests;
        // Lines come one each second. The last two are joins, and line 37 has a link.
        let mut b = tests::buffer(&[]);
        let add = |b: &mut Buffer, message: &str, nick: &str, kind| {
            b.lines.push(crate::model::Line {
                time: b.pushed as i64,
                nick: Some(nick.into()),
                prefix: if kind == Kind::Event { "-->" } else { nick }.into(),
                kind,
                ..tests::buffer(&[message]).lines.remove(0)
            });
            b.pushed += 1;
        };
        for i in 0..40 {
            match i {
                37 => add(&mut b, "see https://a.example/x.png", "ann", Kind::Msg),
                38.. => add(&mut b, "x has joined", "x", Kind::Event),
                _ => add(&mut b, &format!("line {i}"), "bo", Kind::Msg),
            }
        }
        let ui = UiConfig {
            timestamps: false,
            hide_image_urls: false,
            ..style(MsgStyle::Classic)
        };
        let draw = |b: &Buffer, scroll, cache: &Cache, anchor| {
            let opts = ChatOpts {
                anchor,
                ..ChatOpts::default()
            };
            let chat = chat_rows(b, 60, 10, scroll, &ui, cache, opts);
            let rows: Vec<String> = chat.rows.iter().map(text).collect();
            (rows, chat.scroll, chat.anchor)
        };
        let mut cache = Cache::default();
        let (first, mut scroll, mut anchor) = draw(&b, 12, &cache, None);
        let mut check = |b: &Buffer, cache: &Cache, what: &str| {
            let (rows, s, a) = draw(b, scroll, cache, anchor);
            assert_eq!(rows, first, "{what}");
            (scroll, anchor) = (s, a);
        };
        add(&mut b, "hello", "bo", Kind::Msg);
        check(&b, &cache, "a message");
        add(&mut b, "ann: \u{1f44d}", "bo", Kind::Msg);
        check(&b, &cache, "a reaction");
        add(&mut b, "y has joined", "y", Kind::Event);
        add(&mut b, "z has joined", "z", Kind::Event);
        check(&b, &cache, "two joins");
        add(&mut b, "w has joined", "w", Kind::Event);
        check(&b, &cache, "joins that fold");
        cache.insert("https://a.example/x.png".into(), tests::image());
        check(&b, &cache, "a preview");
        b.lines.drain(..5);
        check(&b, &cache, "old lines that are dropped");
        // A step of the wheel moves the view by its rows only.
        add(&mut b, "one more", "bo", Kind::Msg);
        let (rows, ..) = draw(&b, scroll + 3, &cache, anchor);
        assert_eq!(rows[3..], first[..7]);
    }

    #[test]
    fn paints_colors_under_links() {
        use crate::proto::{Ink, Paint};
        let msg = "hi red http://h/x ok";
        let red = Paint {
            fg: Some(Ink::Std(4)),
            ..Paint::default()
        };
        let paint = vec![(3..6, red), (7..12, red)];
        let urls = crate::proto::find_urls(msg);
        let (spans, links) = styled_range(msg, 0..msg.len(), &urls, &paint, Style::new());
        let red_span = spans.iter().find(|s| s.content == "red").unwrap();
        assert_eq!(red_span.style.fg, Some(t().error));
        assert!(
            spans
                .iter()
                .filter(|s| s.content.starts_with("http") || s.content.starts_with("/x"))
                .all(|s| s.style.fg == Some(t().accent))
        );
        assert_eq!(links.len(), 1);
        assert_eq!((links[0].col, links[0].width), (7, 10));
        let text: String = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, msg);
    }

    #[test]
    fn formats_card_facts() {
        use crate::preview::Card;
        let c = Card {
            author: "Daniel".into(),
            duration: Some(3725),
            views: Some(12_400),
            date: "2026-12-18".into(),
            ..Card::default()
        };
        assert_eq!(
            card_meta(&c),
            vec!["Daniel", "▶ 1:02:05", "12.4k views", "2026-12-18"]
        );
        assert_eq!(duration(222), "3:42");
    }

    #[test]
    fn fits_image_cells() {
        let font = FontSize {
            width: 10,
            height: 20,
        };
        assert_eq!(fit_cells((1000, 500), (100, 50), font), (100, 25));
        assert_eq!(fit_cells((100, 1000), (100, 50), font), (10, 50));
        assert_eq!(fit_cells((1, 1), (0, 0), font), (0, 0));
    }

    #[test]
    fn ages() {
        assert_eq!(age(5), "5s");
        assert_eq!(age(125), "2m");
        assert_eq!(age(7200), "2h");
        assert_eq!(age(200000), "2d");
    }
}
