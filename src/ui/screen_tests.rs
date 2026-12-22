// Tests that draw the whole screen into a buffer.
use super::*;
use crate::app::{Profile, Search, Switcher};
use crate::model::{Kind, Line as Msg, Nick};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::layout::Position;
use ratatui::{Terminal, backend::TestBackend};
use tokio::sync::mpsc::unbounded_channel;

const HEART: &str = "\u{2764}\u{fe0f}";

fn now() -> i64 {
    Local::now().timestamp()
}

fn line(time: i64, nick: &str, text: &str, kind: Kind) -> Msg {
    Msg {
        time,
        prefix: if kind == Kind::Event { "-->" } else { nick }.into(),
        nick: Some(nick.into()),
        message: text.into(),
        urls: crate::proto::find_urls(text),
        kind,
        ..Default::default()
    }
}

fn talk(n: i64) -> Vec<Msg> {
    (0..n)
        .map(|i| {
            line(
                now() - 5000 + i,
                ["ann", "bob"][i as usize % 2],
                &format!("text {i}"),
                Kind::Msg,
            )
        })
        .collect()
}

fn buf(name: &str, lines: Vec<Msg>) -> Buffer {
    Buffer {
        ptr: name.into(),
        full_name: format!("irc.x.{name}"),
        short_name: name.into(),
        kind: "channel".into(),
        me: "me".into(),
        pushed: lines.len() as u64,
        lines,
        ..Default::default()
    }
}

fn app(buffers: Vec<Buffer>) -> App {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut a = App::new(
        unbounded_channel().0,
        UiConfig::default(),
        "/dev/null/config.toml".into(),
        ratatui_image::picker::Picker::halfblocks(),
        crate::preview::client().unwrap(),
        unbounded_channel().0,
        unbounded_channel().0,
    );
    a.ui.effects = false;
    a.current = buffers.first().map(|b| b.full_name.clone());
    a.state.buffers = buffers;
    a
}

fn render(app: &mut App, w: u16, h: u16) -> Vec<String> {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    let f = t.draw(|f| draw(f, app)).unwrap();
    (0..h)
        .map(|y| (0..w).map(|x| f.buffer[(x, y)].symbol()).collect())
        .collect()
}

fn channels(n: usize) -> App {
    let mut a = app((0..n).map(|i| buf(&format!("#c{i}"), vec![])).collect());
    a.ui.minimal = false;
    a.ui.stats = false;
    a
}

#[test]
fn draws_each_page_at_each_size() {
    let mut lines = talk(30);
    let texts = [HEART.repeat(30), "日本 e\u{301} ".repeat(20), String::new()];
    for (i, text) in texts.iter().enumerate() {
        let mut l = line(now() - 100 + i as i64, &HEART.repeat(8), text, Kind::Msg);
        l.highlight = true;
        lines.push(l);
    }
    lines.push(line(
        now(),
        &"1\u{fe0f}\u{20e3}".repeat(9),
        "x",
        Kind::Event,
    ));
    for style in MsgStyle::ALL {
        for page in 0..11 {
            let mut a = app(vec![buf("#a", lines.clone()), buf("#b", vec![])]);
            a.ui.style = style;
            a.ui.minimal = page % 2 == 0;
            match page {
                1 => a.settings = Some(Page { tab: 1, row: 7 }),
                2 => a.daily = Some(0),
                3 => a.gallery = true,
                4 => {
                    a.profile = Some(Profile {
                        nick: "ann".into(),
                        tab: 0,
                        scroll: 0,
                    })
                }
                5 => a.menu = true,
                6 => a.topic_view = true,
                7 => a.theme_picker = Some(0),
                8 => a.switcher = Some(Switcher::default()),
                9 => {
                    a.input = "日本 word ".repeat(60);
                    a.cursor = 40;
                }
                10 => a.hint = Some(String::new()),
                _ => {}
            }
            for w in [1, 2, 3, 5, 9, 20, 47, 90, 130] {
                for h in [1, 2, 5, 12, 40] {
                    render(&mut a, w, h);
                }
            }
        }
    }
}

fn click(a: &mut App, x: u16, y: u16) {
    a.on_mouse(MouseEvent {
        kind: MouseEventKind::Down(ratatui::crossterm::event::MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    });
}

#[test]
fn settings_take_clicks() {
    let mut a = app(vec![buf("#a", vec![])]);
    a.settings = Some(Page::default());
    render(&mut a, 100, 30);
    let at = |a: &App, h: Hit| a.set_hits.iter().find(|x| x.1 == h).unwrap().0;
    let r = at(&a, Hit::Tab(2));
    click(&mut a, r.x, r.y);
    let rows = render(&mut a, 100, 30);
    assert!(
        rows.iter()
            .any(|r| r.contains("timestamps") && r.contains("● on"))
    );
    let r = at(&a, Hit::Act(1));
    click(&mut a, r.x, r.y);
    assert!(!a.ui.timestamps);
    let r = at(&a, Hit::Step(0, 1));
    assert_eq!(rows[r.y as usize].chars().nth(r.x as usize + 1), Some('›'));
    click(&mut a, r.x + 1, r.y);
    assert_eq!(a.ui.style, MsgStyle::Rail);
    // A click on the name of a row only selects it.
    let r = at(&a, Hit::Row(1));
    click(&mut a, r.x + 1, r.y);
    assert!(!a.ui.timestamps);
    assert_eq!(a.settings, Some(Page { tab: 2, row: 1 }));
}

#[test]
fn settings_show_each_row_and_its_help() {
    let mut a = app(vec![buf("#a", vec![])]);
    for tab in 0..SECTIONS.len() {
        for row in 0..settings::rows(&a, tab).len() {
            a.settings = Some(Page { tab, row });
            for (w, h) in [(80, 24), (100, 14), (170, 45)] {
                let text = render(&mut a, w, h).join(" ");
                let r = settings::rows(&a, tab).swap_remove(row);
                assert!(text.contains(&r.label), "{} at {w}x{h}", r.label);
                let end = r.help.split(' ').next_back().unwrap();
                assert!(text.contains(end), "{} at {w}x{h}", r.help);
            }
        }
    }
}

#[test]
fn wraps_emoji_by_their_cells() {
    let text = HEART.repeat(60);
    let rows = wrap(&text, 40);
    assert!(rows.iter().all(|r| text[r.clone()].width() <= 40));
    assert_eq!(rows.iter().map(|r| r.len()).sum::<usize>(), text.len());

    let mut a = app(vec![buf("#a", vec![])]);
    a.input = HEART.repeat(3);
    a.cursor = 6;
    assert_eq!(input_rows(&a, 40).1, (0, 6));
}

#[test]
fn a_password_shows_as_stars() {
    let mut a = app(vec![buf("#a", vec![])]);
    a.input = format!("/oper ann p{HEART}w");
    a.cursor = a.input.chars().count();
    let (rows, cursor) = input_rows(&a, 40);
    assert_eq!((rows[0].1.as_str(), cursor), ("/oper ann ***", (0, 13)));
}

#[test]
fn keeps_emoji_of_the_topic_whole() {
    let topic = format!("\u{1f469}\u{200d}\u{1f4bb} {HEART} e\u{301}");
    let spans = rainbow(&topic);
    assert_eq!(spans.len(), 5);
    assert_eq!(Line::from(spans).to_string(), topic);
}

#[test]
fn marks_only_whole_characters() {
    let spans = marked("\u{130}\u{1e9e}", "ß", 40);
    assert_eq!(Line::from(spans).to_string(), "\u{130}\u{1e9e}");
}

#[test]
fn channel_list_shows_the_open_buffer_and_scrolls() {
    let mut a = channels(60);
    let has = |a: &App, n: &str| a.buffer_hits.iter().any(|h| h.1 == format!("irc.x.{n}"));
    a.current = Some("irc.x.#c50".into());
    render(&mut a, 120, 30);
    assert!(has(&a, "#c50"));
    assert!(!has(&a, "#c1"));
    let r = a.buffer_hits[0].0;
    for _ in 0..60 {
        a.on_mouse(MouseEvent {
            kind: MouseEventKind::ScrollUp,
            column: r.x,
            row: r.y,
            modifiers: KeyModifiers::NONE,
        });
        render(&mut a, 120, 30);
    }
    assert!(has(&a, "#c1"));
    a.current = Some("irc.x.#c40".into());
    render(&mut a, 120, 30);
    assert!(has(&a, "#c40"));
}

#[test]
fn search_shows_the_selected_hit() {
    let mut a = app(vec![buf("#a", talk(60))]);
    a.search = Some(Search {
        query: "text".into(),
        sel: 25,
        ..Default::default()
    });
    let rows = render(&mut a, 100, 40);
    let at = rows.iter().position(|r| r.contains('▶')).unwrap();
    assert!(rows[at + 1].contains("text 34"), "{}", rows[at + 1]);
    // The first row of the list is a later hit.
    let r = a.menu_rect.unwrap();
    assert_eq!(a.menu_skip + (at - r.y as usize) / 2, 25);
}

#[test]
fn a_popup_hides_the_card_of_a_nick() {
    let mut a = app(vec![buf("#a", talk(20))]);
    render(&mut a, 100, 30);
    let r = a.nick_hits[3].0;
    a.hover = Some(Position::new(r.x, r.y));
    let card = |v: Vec<String>| v.iter().any(|r| r.contains("click for the profile"));
    assert!(card(render(&mut a, 100, 30)));
    a.search = Some(Search {
        query: "text".into(),
        ..Default::default()
    });
    assert!(!card(render(&mut a, 100, 30)));
}

#[test]
fn links_panel_has_hints() {
    let url = "https://old.example/page";
    let mut lines = vec![line(now() - 9000, "ann", url, Kind::Msg)];
    lines.extend(talk(60));
    let mut a = app(vec![buf("#a", lines)]);
    a.ui.panels = vec!["links".into()];
    render(&mut a, 140, 30);
    assert!(a.hint_targets.contains(&Target::Url(url.into())));
}

// A chat with links that have a card: the nick, the address, the site and the title.
fn linked(links: &[(&str, &str, &str, &str)]) -> App {
    let lines = links
        .iter()
        .enumerate()
        .map(|(i, (nick, url, ..))| line(now() - 3000 + i as i64, nick, url, Kind::Msg))
        .collect();
    let mut a = app(vec![buf("#a", lines), buf("#b", talk(3))]);
    a.ui.panels = vec!["links".into()];
    for (_, url, site, title) in links {
        let card = Card {
            site: site.to_string(),
            title: title.to_string(),
            ..Default::default()
        };
        a.previews.insert(url.to_string(), Preview::card(card));
    }
    a
}

#[test]
fn a_narrow_links_panel_keeps_the_age_and_one_text_column() {
    let mut a = linked(&[
        (
            "ann",
            "https://a.example/1",
            "YouTube",
            "A long title that takes two rows",
        ),
        (
            "somebody_long",
            "https://a.example/2",
            "a-long-site.example",
            "Short",
        ),
    ]);
    for width in [28, 34, 48] {
        a.ui.side_width = width;
        let rows = render(&mut a, 140, 30);
        let cards: Vec<Rect> = a
            .hits
            .iter()
            .filter(|(_, t)| matches!(t, Target::Info(_)))
            .map(|(r, _)| *r)
            .collect();
        assert_eq!(cards.len(), 2);
        for r in cards {
            let text: Vec<String> = (r.y..r.bottom())
                .map(|y| rows[y as usize].chars().skip(r.x as usize).collect())
                .collect();
            assert!(
                text.iter()
                    .any(|t| t.contains("· 49m") || t.contains("· 50m")),
                "{text:?}"
            );
            // Only the icon is in the first column.
            assert!(!text[0].starts_with(' '), "{text:?}");
            assert!(
                text[1..]
                    .iter()
                    .all(|t| t.starts_with("  ") && !t.starts_with("   "))
            );
        }
    }
}

#[test]
fn finds_links_by_title_address_and_nick() {
    let mut a = linked(&[
        (
            "ann",
            "https://a.example/watch",
            "Tube",
            "Kōenji Station, Tokyo",
        ),
        (
            "bob",
            "https://b.example/rust-book",
            "b.example",
            "The Book",
        ),
        (
            "ann",
            "https://a.example/watch",
            "Tube",
            "Kōenji Station, Tokyo",
        ),
    ]);
    a.current = Some("irc.x.#b".into());
    a.on_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::ALT));
    // No query lists each link once, the newest first.
    let urls = |a: &App| a.link_hits().into_iter().map(|h| h.url).collect::<Vec<_>>();
    assert_eq!(
        urls(&a),
        ["https://a.example/watch", "https://b.example/rust-book"]
    );
    for (query, first) in [
        ("koenji", "a"),
        ("stat tok", "a"),
        ("rustbook", "b"),
        ("bob", "b"),
    ] {
        a.search.as_mut().unwrap().query = query.into();
        let hits = urls(&a);
        assert_eq!(hits.len(), 1, "{query}: {hits:?}");
        assert!(hits[0].contains(&format!("{first}.example")), "{query}");
    }
    let rows = render(&mut a, 120, 30).join("\n");
    assert!(rows.contains("The Book") && rows.contains("b.example/rust-book"));
    a.on_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    assert_eq!(a.current.as_deref(), Some("irc.x.#a"));
    assert_eq!(a.link_info.as_deref(), Some("https://b.example/rust-book"));
    assert!(a.search.is_none());
}

#[test]
fn a_link_card_without_text_leaves_no_empty_row() {
    let mut a = linked(&[
        ("ann", "https://a.example/1", "a.example", "a title"),
        ("ann", "https://a.example/2", "a.example", "a title"),
    ]);
    render(&mut a, 140, 30);
    let mut tops: Vec<u16> = a
        .hits
        .iter()
        .filter(|(_, t)| matches!(t, Target::Info(_)))
        .map(|(r, _)| r.y)
        .collect();
    tops.sort();
    // Two rows of card and one empty row.
    assert_eq!(tops[1] - tops[0], 3);
}

#[test]
fn number_keys_of_a_link_go_to_its_posts() {
    let url = "https://a.example/p";
    let t = now() - 9000;
    let mut a = app(vec![buf(
        "#a",
        vec![
            line(t, "ann", &format!("first {url}"), Kind::Msg),
            line(t + 10, "bob", "a reply", Kind::Msg),
            line(t + 5000, "dan", &format!("second {url}"), Kind::Msg),
        ],
    )]);
    a.link_info = Some(url.into());
    render(&mut a, 100, 30);
    // The posts are numbered as the popup shows them, without the replies.
    assert_eq!(a.info_posts.len(), 2);
    let InfoHit::Jump(time, _) = a.info_posts[1].clone() else {
        panic!("a post jumps")
    };
    a.on_key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE));
    assert_eq!(a.jump.map(|j| j.0), Some(time));
    assert!(time == t || time == t + 5000);
}

#[test]
fn jumps_to_a_folded_event() {
    let mut lines = talk(60);
    let t = lines[10].time;
    for i in 0..5 {
        let l = line(t, "x", &format!("zed{i} has joined"), Kind::Event);
        lines.insert(11 + i, l);
    }
    let mut a = app(vec![buf("#a", lines)]);
    a.jump = Some((t, "zed2 has joined".into()));
    let rows = render(&mut a, 80, 24);
    assert!(rows.iter().any(|r| r.contains("text 10")), "{rows:#?}");
}

#[test]
fn keeps_the_place_after_a_reconnect() {
    let lines = talk(400);
    let mut a = app(vec![buf("#a", lines.clone())]);
    render(&mut a, 100, 40);
    a.scroll = 300;
    let before = render(&mut a, 100, 40);
    a.state.buffers[0].lines.clear();
    a.state.buffers[0].pushed = 0;
    render(&mut a, 100, 40);
    assert!(a.scroll > 0);
    let mut b = buf("#a", lines);
    b.lines.extend(talk(3).into_iter().map(|mut l| {
        l.time = now();
        l
    }));
    b.pushed = b.lines.len() as u64;
    a.anchor.as_mut().unwrap().renumber(&b);
    a.state.buffers[0] = b;
    let after = render(&mut a, 100, 40);
    let texts = |v: &[String]| -> Vec<String> {
        v.iter()
            .filter_map(|r| r.find("text ").map(|i| r[i..].chars().take(8).collect()))
            .collect()
    };
    assert_eq!(texts(&before), texts(&after));
}

#[test]
fn header_and_footer_do_not_overlap() {
    for w in [80, 100, 110, 120, 140] {
        let mut a = app(vec![buf("#a", vec![])]);
        a.ui.minimal = false;
        a.conn = Conn::Up("4.7.1".into());
        let rows = render(&mut a, w, 30);
        let right = format!(
            "{} {}  tjattui {}",
            t().glyph,
            t().name,
            env!("CARGO_PKG_VERSION")
        );
        let foot = rows[29].trim_end();
        // Below 90 columns the client is minimal, with no footer.
        if w >= 90 {
            assert!(foot.ends_with(&right), "{w}: {foot}");
            assert!(foot[..foot.len() - right.len()].ends_with(' '), "{foot}");
        }

        a.conn = Conn::Down("connect box:9001: Connection refused (os error 111)".into());
        render(&mut a, w, 30);
        let tabs = |t: &Target| matches!(t, Target::View(_));
        assert_eq!(
            a.hits.iter().filter(|h| h.0.y == 0 && tabs(&h.1)).count(),
            3,
            "{w}"
        );
    }
}

#[test]
fn a_long_channel_name_leaves_room_for_the_text() {
    let mut a = app(vec![buf("#averyveryverylongchannelnameindeedyes", vec![])]);
    a.input = "hello there".into();
    a.cursor = 11;
    let rows = render(&mut a, 40, 14);
    assert!(rows.iter().any(|r| r.contains("hello there")), "{rows:#?}");
}

#[test]
fn a_new_nick_keeps_the_colors_of_the_others() {
    let mut names: Vec<String> = (0..60)
        .map(|i| format!("user{}x{i}", i * 7919 % 1000))
        .collect();
    for th in theme::all() {
        let old = th.assign(&names, &Default::default());
        names.push("newcomer".into());
        let new = th.assign(&names, &old);
        names.pop();
        assert!(old.iter().all(|(n, c)| new[n] == *c), "{}", th.name);
        assert_eq!(new.len(), 61);
    }
}

#[test]
fn small_text_reads_in_each_theme() {
    for th in theme::all() {
        let c = |a, b| theme::contrast(a, b);
        assert!(c(th.dim, th.bg) >= 3.0, "dim of {}", th.name);
        assert!(c(th.warning, th.bg) >= 3.0, "warning of {}", th.name);
        for glow in [GLOW_LOW, GLOW_HIGH] {
            let pill = theme::mix(th.warning, th.bg, glow);
            assert!(c(th.bright, pill) >= 4.5, "mention of {}", th.name);
        }
    }
}

#[test]
fn theme_picker_shows_the_theme_in_use() {
    let mut a = app(vec![buf("#a", vec![])]);
    a.theme_picker = Some(0);
    let rows = render(&mut a, 80, 9);
    assert!(rows.iter().any(|r| r.contains('▶')), "{rows:#?}");
}

#[test]
fn draws_many_links_fast() {
    let lines = (0..10_000)
        .map(|i| {
            line(
                now() - 10_000 + i,
                "ann",
                &format!("https://a.example/{i}"),
                Kind::Msg,
            )
        })
        .collect();
    let mut b = buf("#a", lines);
    b.nicks.push(Nick {
        prefix: String::new(),
        name: "ann".into(),
        ..Default::default()
    });
    let mut a = app(vec![b]);
    a.ui.panels = vec!["links".into()];
    let start = std::time::Instant::now();
    render(&mut a, 160, 50);
    a.on_key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::ALT));
    a.on_paste("example 99");
    render(&mut a, 160, 50);
    assert!(start.elapsed().as_secs() < 3);
}

#[test]
fn the_input_shows_its_line_breaks() {
    let mut b = buf("#a", talk(1));
    b.multiline = true;
    let mut a = app(vec![b]);
    a.on_paste("one\n\ntwo");
    let rows = render(&mut a, 120, 30);
    let at = rows.iter().position(|r| r.contains("› one")).unwrap();
    assert!(!rows[at + 1].contains("two"), "{rows:#?}");
    assert!(rows[at + 2].contains("two"), "{rows:#?}");
    assert!(!rows.iter().any(|r| r.contains("messages ")), "{rows:#?}");
}

#[test]
fn shows_the_account_and_who_is_away() {
    let mut b = buf("#a", vec![line(now(), "ann", "hi", Kind::Msg)]);
    b.nicks.push(Nick {
        name: "ann".into(),
        away: true,
        account: "a_very_long_account_name_that_does_not_fit".into(),
        ..Default::default()
    });
    let mut a = app(vec![b]);
    a.open_profile("ann".into());
    let rows = render(&mut a, 160, 50);
    let has = |s: &str| rows.iter().any(|r| r.contains(s));
    assert!(has("in the channel, away"), "{rows:#?}");
    assert!(has("account a_very_long_accoun"), "{rows:#?}");
    let nick = &mut a.state.buffers[0].nicks[0];
    (nick.away, nick.account) = (false, String::new());
    let rows = render(&mut a, 160, 50);
    assert!(
        !rows
            .iter()
            .any(|r| r.contains(", away") || r.contains("account"))
    );
}

#[test]
fn effects_leave_the_images_alone() {
    use ratatui::buffer::CellDiffOption;
    let area = Rect::new(0, 0, 2, 1);
    let mut buf = ratatui::buffer::Buffer::filled(area, ratatui::buffer::Cell::new("x"));
    buf.set_style(area, Style::new().fg(Color::Rgb(9, 9, 9)));
    buf[(0, 0)].set_diff_option(CellDiffOption::Skip);
    let mut effect = on_text(fx::fade_from_fg(Color::Rgb(200, 200, 200), 1000), area);
    effect.process(std::time::Duration::from_millis(1), &mut buf, area);
    assert_eq!(buf[(0, 0)].fg, Color::Rgb(9, 9, 9));
    assert_ne!(buf[(1, 0)].fg, Color::Rgb(9, 9, 9));
}

#[test]
fn a_mention_rests_without_focus() {
    let mut b = buf("#a", talk(3));
    b.lines[2].highlight = true;
    let mut a = app(vec![b]);
    a.current = Some("irc.x.#a".into());
    a.ui.effects = true;
    render(&mut a, 120, 30);
    assert!(a.breathing());
    a.focused = false;
    assert!(!a.breathing());
}

#[test]
fn shows_who_types() {
    let mut a = app(vec![buf("#a", talk(3))]);
    let later = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut row = |nicks: &[(&str, std::time::Instant)]| {
        a.state.buffers[0].typing = nicks.iter().map(|(n, u)| (n.to_string(), *u)).collect();
        let rows = render(&mut a, 80, 24);
        let found = rows.iter().find(|r| r.contains("typing"));
        found.map(|r| r.trim().to_string())
    };
    assert_eq!(row(&[]), None);
    assert_eq!(row(&[("old", std::time::Instant::now())]), None);
    assert_eq!(row(&[("kim", later)]).unwrap(), "kim is typing");
    let five = ["a1", "a2", "a3", "a4", "a5"].map(|n| (n, later));
    let two = row(&five[..2]).unwrap();
    assert_eq!(two, "a1, a2 are typing");
    assert_eq!(row(&five).unwrap(), "a1, a2, a3 and 2 more are typing");
}

#[test]
fn the_header_lists_the_active_buffers() {
    for w in [80, 120, 160] {
        let mut a = app(vec![
            buf("#a", vec![]),
            buf("#b", vec![]),
            buf("#c", vec![]),
        ]);
        a.conn = Conn::Up("4.7.1".into());
        for (b, n) in a.state.buffers.iter_mut().zip([2, 3, 12]) {
            (b.number, b.unread) = (n, 1);
        }
        let rows = render(&mut a, w, 30);
        let head: Vec<char> = rows[0].chars().collect();
        assert!(rows[0].contains("act 3 12 "), "{w}: {}", rows[0]);
        // A click on a number opens its buffer.
        for (name, n) in [("irc.x.#b", "3 "), ("irc.x.#c", "12 ")] {
            let hit = |t: &Target| matches!(t, Target::Buffer(b) if b == name);
            let r = a.hits.iter().find(|h| hit(&h.1)).unwrap().0;
            let under: String = head[r.x as usize..r.right() as usize].iter().collect();
            assert_eq!(under, n, "{w}");
        }
    }
}
