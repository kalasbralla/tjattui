// Tests of the keys, the mouse and the relay events, with no screen.
use super::input::{answer, edit_text, opens, secret_from};
use super::mouse::selected_text;
use super::*;

// An app with the open private buffer irc.x.kim and the channel irc.x.#a.
fn app() -> (App, tokio::sync::mpsc::UnboundedReceiver<String>) {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let (cmd, sent) = tokio::sync::mpsc::unbounded_channel();
    let mut a = App::new(
        cmd,
        UiConfig::default(),
        // No folder can be made there, so a test never writes a config.
        "/dev/null/config.toml".into(),
        Picker::halfblocks(),
        preview::client().unwrap(),
        tokio::sync::mpsc::unbounded_channel().0,
        tokio::sync::mpsc::unbounded_channel().0,
    );
    a.conn = Conn::Up("4".into());
    for (ptr, name, kind) in [("0x1", "#a", "channel"), ("0x2", "kim", "private")] {
        a.state.buffers.push(Buffer {
            ptr: ptr.into(),
            full_name: format!("irc.x.{name}"),
            short_name: name.into(),
            channel: name.into(),
            kind: kind.into(),
            asked: true,
            ..Default::default()
        });
    }
    a.current = Some("irc.x.kim".into());
    (a, sent)
}

fn buffer_event(id: &str, ptr: &str, name: &str) -> Event {
    use crate::proto::{Hdata, Item, Message, Obj};
    Event::Message(Message {
        id: id.into(),
        objects: vec![Obj::Hda(Hdata {
            path: vec!["buffer".into()],
            items: vec![Item {
                pointers: vec![ptr.into()],
                values: [("full_name".to_string(), Obj::Str(Some(name.into())))].into(),
            }],
        })],
    })
}

fn press(a: &mut App, code: KeyCode, mods: KeyModifiers) {
    a.on_key(KeyEvent::new(code, mods));
}

#[test]
fn a_private_draft_never_goes_to_another_buffer() {
    let (mut a, _sent) = app();
    a.on_paste("only for kim");
    a.on_relay(buffer_event("_buffer_renamed", "0x2", "irc.x.kim_away"));
    assert_eq!(a.current.as_deref(), Some("irc.x.kim_away"));
    assert_eq!(a.input, "only for kim");
    a.on_relay(buffer_event("_buffer_closing", "0x2", "irc.x.kim_away"));
    assert_eq!(a.current.as_deref(), Some("irc.x.#a"));
    assert_eq!(a.input, "");
    press(&mut a, KeyCode::Up, KeyModifiers::NONE);
    assert_eq!(a.input, "only for kim");
}

#[test]
fn a_text_without_a_buffer_stays_in_the_input() {
    let (mut a, mut rx) = app();
    a.on_relay(Event::Connected("4".into()));
    while rx.try_recv().is_ok() {}
    a.input = "hello".into();
    a.submit();
    assert_eq!(a.input, "hello");
    assert!(a.toast.is_some());
    assert!(rx.try_recv().is_err());
}

#[test]
fn a_broken_config_says_why() {
    let (mut a, _rx) = app();
    a.config_path = std::env::temp_dir().join(format!("tjattui-bad-{}", std::process::id()));
    std::fs::write(&a.config_path, "[ui]\nstatz = false\n").unwrap();
    a.check_config();
    std::fs::remove_file(&a.config_path).unwrap();
    let toast = a.toast.unwrap().0;
    let want = "config not applied: line 2, column 1: unknown field `statz`";
    assert!(toast.starts_with(want), "{toast}");
}

#[test]
fn a_line_break_goes_only_to_a_network_that_takes_it() {
    let (mut a, mut sent) = app();
    let mut last = || std::iter::from_fn(|| sent.try_recv().ok()).last();
    let enter = |m| KeyEvent::new(KeyCode::Enter, m);
    let ptr = a.buffer().unwrap().ptr.clone();
    let at = a.state.buffers.iter().position(|b| b.ptr == ptr).unwrap();
    a.on_key(enter(KeyModifiers::ALT));
    assert_eq!(a.input, "");
    a.state.buffers[at].multiline = true;
    a.on_paste("one\r\n/quit\n");
    a.on_key(enter(KeyModifiers::ALT));
    a.on_key(enter(KeyModifiers::SHIFT));
    assert_eq!(a.input, "one\n/quit\n\n");
    a.on_key(enter(KeyModifiers::NONE));
    assert_eq!(last(), Some(format!("input {ptr} one\n/quit")));
    a.on_paste("/me one\ntwo");
    a.on_key(enter(KeyModifiers::NONE));
    assert_eq!(last(), Some(format!("input {ptr} /me one two")));
    // The network lost it after the paste.
    a.on_paste("one\ntwo");
    a.state.buffers[at].multiline = false;
    a.on_key(enter(KeyModifiers::NONE));
    assert_eq!(last(), Some(format!("input {ptr} one two")));
}

#[test]
fn a_paste_does_not_send() {
    let (mut a, mut sent) = app();
    a.on_paste("one\r\ntwo\nthree\u{1b}[31m");
    assert_eq!(a.input, "one two three[31m");
    assert!(sent.try_recv().is_err());
    a.search = Some(Search::default());
    a.on_paste("find");
    assert_eq!(a.search.as_ref().unwrap().query, "find");
    assert_eq!(a.input, "one two three[31m");
}

#[test]
fn down_brings_the_draft_back() {
    let (mut a, _sent) = app();
    a.history = vec!["old".into()];
    a.on_paste("draft");
    press(&mut a, KeyCode::Up, KeyModifiers::NONE);
    assert_eq!(a.input, "old");
    press(&mut a, KeyCode::Down, KeyModifiers::NONE);
    assert_eq!(a.input, "draft");
}

#[test]
fn the_topic_goes_to_its_own_channel() {
    let (mut a, mut sent) = app();
    a.current = Some("irc.x.#a".into());
    for (text, want) in [
        ("#rust is nice", "input 0x1 /topic #a #rust is nice"),
        ("", "input 0x1 /topic #a -delete"),
    ] {
        a.topic_view = true;
        a.topic_edit = Some((text.into(), 0));
        press(&mut a, KeyCode::Char('a'), KeyModifiers::CONTROL);
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(sent.try_recv().unwrap(), want);
    }
    a.conn = Conn::Down("gone".into());
    a.topic_view = true;
    a.topic_edit = Some(("new".into(), 0));
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    assert!(a.topic_edit.is_some());
    // Connected again, but the buffers are not here yet.
    a.on_relay(Event::Connected("4".into()));
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    assert!(sent.try_recv().is_err());
    assert!(a.topic_edit.is_some());
}

#[test]
fn ctrl_c_quits_from_each_mode() {
    let modes: [fn(&mut App); 12] = [
        |_| {},
        |a| a.settings = Some(Page::default()),
        |a| (a.settings, a.editing) = (Some(Page::default()), Some("x".into())),
        |a| a.switcher = Some(Switcher::default()),
        |a| a.search = Some(Search::default()),
        |a| a.theme_picker = Some(0),
        |a| a.menu = true,
        |a| a.link_info = Some("https://x.example".into()),
        |a| (a.topic_view, a.topic_edit) = (true, Some(("x".into(), 0))),
        |a| a.daily = Some(0),
        |a| a.gallery = true,
        |a| a.hint = Some(String::new()),
    ];
    for (i, open) in modes.iter().enumerate() {
        let (mut a, _sent) = app();
        open(&mut a);
        press(&mut a, KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(a.quit, "mode {i}");
    }
}

#[test]
fn edits_a_text_by_its_chars() {
    let (mut s, mut cursor) = ("one två tre".to_string(), 8);
    let mut key = |code, mods| {
        edit_text(&mut s, &mut cursor, &KeyEvent::new(code, mods));
        (s.clone(), cursor)
    };
    let ctrl = KeyModifiers::CONTROL;
    assert_eq!(key(KeyCode::Char('w'), ctrl), ("one tre".into(), 4));
    assert_eq!(key(KeyCode::Char('å'), KeyModifiers::NONE).0, "one åtre");
    assert_eq!(key(KeyCode::Backspace, KeyModifiers::NONE).0, "one tre");
    assert_eq!(key(KeyCode::Char('u'), ctrl), ("tre".into(), 0));
    assert_eq!(key(KeyCode::Backspace, KeyModifiers::NONE).0, "tre");
    assert_eq!(key(KeyCode::Char('e'), ctrl).1, 3);
    assert_eq!(key(KeyCode::Delete, KeyModifiers::NONE).0, "tre");
    assert_eq!(key(KeyCode::Char('a'), ctrl).1, 0);
    assert_eq!(key(KeyCode::Delete, KeyModifiers::NONE), ("re".into(), 0));
    assert_eq!(key(KeyCode::Char('x'), KeyModifiers::ALT).0, "re");
}

#[test]
fn edits_an_emoji_as_one_and_steps_over_words() {
    let heart = "\u{2764}\u{fe0f}";
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    let (mut s, mut cursor) = (format!("a{heart} två {family}b"), 0);
    let mut key = |code, mods| {
        edit_text(&mut s, &mut cursor, &KeyEvent::new(code, mods));
        (s.clone(), cursor)
    };
    let (none, ctrl) = (KeyModifiers::NONE, KeyModifiers::CONTROL);
    assert_eq!(key(KeyCode::Right, none).1, 1);
    assert_eq!(key(KeyCode::Right, none).1, 3);
    assert_eq!(
        key(KeyCode::Backspace, none),
        (format!("a två {family}b"), 1)
    );
    assert_eq!(key(KeyCode::Right, ctrl).1, 5);
    assert_eq!(key(KeyCode::Char('f'), KeyModifiers::ALT).1, 12);
    assert_eq!(key(KeyCode::Right, ctrl).1, 12);
    assert_eq!(key(KeyCode::Left, ctrl).1, 6);
    assert_eq!(key(KeyCode::Delete, none), ("a två b".into(), 6));
    assert_eq!(key(KeyCode::Char('b'), KeyModifiers::ALT).1, 2);
    assert_eq!(key(KeyCode::End, none).1, 7);
    assert_eq!(
        key(KeyCode::Backspace, KeyModifiers::ALT),
        ("a två ".into(), 6)
    );
    assert_eq!(key(KeyCode::Left, ctrl).1, 2);
    assert_eq!(key(KeyCode::Left, ctrl).1, 0);
}

#[test]
fn popups_take_keys_and_clicks_before_the_page_behind_them() {
    let (mut a, _sent) = app();
    a.gallery = true;
    a.menu = true;
    press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
    assert!(a.gallery && !a.menu);
    a.gallery = false;
    let panels = a.ui.panels.clone();
    a.closers = vec![(Rect::new(0, 0, 9, 9), panels[0].clone())];
    a.link_info = Some("https://x.example".into());
    a.on_mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 1,
        row: 1,
        modifiers: KeyModifiers::NONE,
    });
    assert_eq!(a.ui.panels, panels);
    assert!(a.link_info.is_none());
}

#[test]
fn the_settings_page_outlives_a_buffer() {
    let (mut a, _sent) = app();
    a.settings = Some(Page { tab: 6, row: 1 });
    a.state.buffers.clear();
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    assert!(a.settings.is_some());
}

fn row_at(a: &App, tab: &str, label: &str) -> Page {
    let tab = settings::SECTIONS.iter().position(|s| *s == tab).unwrap();
    let rows = settings::rows(a, tab);
    let row = rows.iter().position(|r| r.label == label).unwrap();
    Page { tab, row }
}

#[test]
fn each_settings_row_changes_its_value() {
    let (mut a, _sent) = app();
    for tab in 0..settings::SECTIONS.len() {
        for row in 0..settings::rows(&a, tab).len() {
            let page = Page { tab, row };
            a.settings = Some(page);
            let r = settings::rows(&a, tab).swap_remove(row);
            assert!(r.label.chars().count() <= 34, "{}", r.label);
            assert!(!r.help.is_empty());
            match r.value {
                Value::Switch(flag) => {
                    press(&mut a, KeyCode::Left, KeyModifiers::NONE);
                    assert!(!*flag(&mut a.ui), "{}", r.label);
                    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
                    assert!(*flag(&mut a.ui), "{}", r.label);
                }
                Value::Step(show, _) => {
                    let old = show(&a.ui);
                    press(&mut a, KeyCode::Right, KeyModifiers::NONE);
                    assert_ne!(show(&a.ui), old, "{}", r.label);
                    press(&mut a, KeyCode::Left, KeyModifiers::NONE);
                    assert_eq!(show(&a.ui), old, "{}", r.label);
                }
                _ => {}
            }
        }
    }
}

#[test]
fn settings_move_a_panel_and_follow_it() {
    let (mut a, _sent) = app();
    a.settings = Some(row_at(&a, "sidebar", "panel: images"));
    press(&mut a, KeyCode::Right, KeyModifiers::NONE);
    assert_eq!(a.ui.panels[..2], ["links", "images"]);
    assert_eq!(a.settings, Some(row_at(&a, "sidebar", "panel: images")));
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    assert!(!a.ui.panels.contains(&"images".to_string()));
    assert_eq!(a.settings, Some(row_at(&a, "sidebar", "panel: images")));
}

#[test]
fn settings_ignore_a_nick_and_ask_for_the_lines_again() {
    let (mut a, mut sent) = app();
    a.settings = Some(row_at(&a, "ignored", "ignore a nick"));
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    a.on_paste("linkbot");
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(a.ui.ignored_nicks, ["linkbot"]);
    assert_eq!(sent.try_recv().unwrap(), relay::BUFFERS);
    assert!(a.state.buffers.iter().all(|b| !b.asked));
    a.settings = Some(row_at(&a, "ignored", "linkbot"));
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    assert!(a.ui.ignored_nicks.is_empty());
    assert_eq!(sent.try_recv().unwrap(), relay::BUFFERS);
}

#[test]
fn copies_wide_text_without_gaps() {
    let area = Rect::new(0, 0, 12, 1);
    let mut screen = ratatui::buffer::Buffer::empty(area);
    screen.set_string(0, 0, "日本👍ok", ratatui::style::Style::new());
    let (from, to) = (Position::new(0, 0), Position::new(11, 0));
    assert_eq!(selected_text(&screen, area, from, to), "日本👍ok");
}

#[test]
fn the_switcher_finds_names_and_the_letters_that_match() {
    let (mut a, _sent) = app();
    a.state.buffers.clear();
    let names = [
        "#libera-ninjas",
        "#linux.se",
        "#stylesroom",
        "#malmö",
        "\u{2764}\u{fe0f}chat",
    ];
    for (i, name) in names.into_iter().enumerate() {
        a.state.buffers.push(Buffer {
            full_name: format!("irc.x.{name}"),
            short_name: name.into(),
            number: i as i64,
            ..Default::default()
        });
    }
    let mut hits = |q: &str| -> Vec<(String, Vec<u32>)> {
        a.switcher = Some(Switcher {
            query: q.into(),
            sel: 0,
        });
        let hits = a.switcher_hits();
        hits.into_iter()
            .map(|(b, at)| (b.name().to_string(), at))
            .collect()
    };
    assert_eq!(hits("").len(), 5);
    assert_eq!(hits("lin")[0], ("#linux.se".into(), vec![1, 2, 3]));
    assert_eq!(hits("srm"), [("#stylesroom".into(), vec![1, 7, 10])]);
    assert_eq!(hits("MALMO"), [("#malmö".into(), vec![1, 2, 3, 4, 5])]);
    // The heart is two chars, but one place.
    assert_eq!(hits("chat")[0].1, [1, 2, 3, 4]);
    assert_eq!(hits("se lin")[0].0, "#linux.se");
    assert!(hits("xyz").is_empty() && hits("^lin").is_empty());
}

#[test]
fn finds_the_buffer_that_a_command_opens() {
    let name = |s: &str| opens(s).map(|(srv, n)| (srv.unwrap_or_default(), n));
    let some = |srv: &str, n: &str| Some((srv.to_string(), n.to_string()));
    assert_eq!(name("/query zed hi there"), some("", "zed"));
    assert_eq!(name("/q zed"), some("", "zed"));
    assert_eq!(name("/query -server oftc zed"), some("oftc", "zed"));
    assert_eq!(name("/join #a,#b key"), some("", "#a"));
    assert_eq!(name("/j rust"), some("", "#rust"));
    assert_eq!(name("/list"), some("", "/list"));
    assert_eq!(name("/list -server oftc"), some("oftc", "/list"));
    assert_eq!(name("/list -down"), None);
    assert_eq!(name("/query -noswitch zed"), None);
    assert_eq!(name("/join"), None);
    assert_eq!(name("/msg zed hi"), None);
    assert_eq!(name("say /query zed"), None);
}

#[test]
fn selects_like_a_terminal() {
    let area = Rect::new(0, 0, 6, 3);
    let mut b = ratatui::buffer::Buffer::empty(area);
    b.set_string(0, 0, "abc", ratatui::style::Style::new());
    b.set_string(0, 1, "defgh", ratatui::style::Style::new());
    b.set_string(0, 2, "ij", ratatui::style::Style::new());
    let t = selected_text(&b, area, Position::new(1, 0), Position::new(0, 2));
    assert_eq!(t, "bc\ndefgh\ni");
    let back = selected_text(&b, area, Position::new(0, 2), Position::new(1, 0));
    assert_eq!(back, t);
}

#[test]
fn answers_a_message() {
    let mut b = Buffer {
        kind: "channel".into(),
        channel: "#lab".into(),
        ..Default::default()
    };
    let mut r = Reply {
        nick: "kim".into(),
        time: 1,
        text: "hi".into(),
        id: Some("a;b c".into()),
    };
    let tag = "/quote @+draft/reply=a\\:b\\sc;+reply=a\\:b\\sc PRIVMSG";
    assert_eq!(answer(&b, &r, "yes"), format!("{tag} #lab :kim: yes"));
    assert_eq!(answer(&b, &r, "Kim, yes"), format!("{tag} #lab :Kim, yes"));
    assert_eq!(answer(&b, &r, "//etc"), format!("{tag} #lab :kim: /etc"));
    assert_eq!(answer(&b, &r, "/me waves"), "/me waves");
    // Without an echo of the server, WeeChat does not show the text of /quote.
    b.lines = crate::preview::tests::buffer(&["mine"]).lines;
    (b.lines[0].own, b.lines[0].kind) = (true, Kind::Msg);
    assert_eq!(answer(&b, &r, "yes"), "kim: yes");
    b.lines.clear();
    (b.kind, b.channel) = ("private".into(), "kim".into());
    assert_eq!(answer(&b, &r, "//etc"), format!("{tag} kim :/etc"));
    r.id = None;
    assert_eq!(answer(&b, &r, "yes"), "yes");
}

#[test]
fn labels_hints() {
    assert_eq!(hint_label(0, 3), "a");
    assert_eq!(hint_label(2, 3), "d");
    assert_eq!(hint_label(25, 26), "m");
    assert_eq!(hint_label(0, 27), "aa");
    assert_eq!(hint_label(27, 30), "ss");
}

fn tagdeny(a: &mut App, deny: Option<&str>) {
    a.on_relay(Event::Message(crate::proto::Message {
        id: "tagdeny".into(),
        objects: vec![Obj::Inf(None, deny.map(String::from))],
    }));
}

#[test]
fn a_reaction_is_sent_and_taken_back() {
    let (mut a, mut sent) = app();
    let b = &mut a.state.buffers[1];
    b.lines = crate::preview::tests::buffer(&["hello"]).lines;
    (b.lines[0].id, b.lines[0].nick) = (Some("m;1".into()), Some("kim".into()));
    (b.me, b.server) = ("me".into(), "x".into());
    let ask = "(tagdeny) info irc_server_isupport_value x,CLIENTTAGDENY";
    let raw = |verb: &str, e: &str| {
        format!("input 0x2 /quote @+draft/{verb}={e};+draft/reply=m\\:1 TAGMSG kim")
    };
    let react = |a: &mut App, text: &str| {
        a.reply_older();
        a.input = text.into();
        a.submit();
        assert!(a.reply.is_none() && a.input.is_empty());
    };
    react(&mut a, "\u{1f44d} \u{1f389}");
    assert_eq!(sent.try_recv().unwrap(), ask);
    assert!(sent.try_recv().is_err() && a.state.buffers[1].reacts.is_empty());
    tagdeny(&mut a, None);
    assert_eq!(sent.try_recv().unwrap(), raw("react", "\u{1f44d}"));
    assert_eq!(sent.try_recv().unwrap(), raw("react", "\u{1f389}"));
    assert_eq!(a.state.buffers[1].reacts.len(), 2);

    let chip = Target::React(Some("m;1".into()), "kim".into(), "\u{1f44d}".into());
    a.open_target(chip.clone(), false);
    assert_eq!(sent.try_recv().unwrap(), ask);
    tagdeny(&mut a, Some(""));
    assert_eq!(sent.try_recv().unwrap(), raw("unreact", "\u{1f44d}"));
    assert_eq!(a.state.buffers[1].reacts.len(), 1);

    // A network that blocks it: a typed one goes out as text, a click only writes the text.
    let deny = Some("*,-typing");
    react(&mut a, "\u{1f44d}");
    assert_eq!(sent.try_recv().unwrap(), ask);
    tagdeny(&mut a, deny);
    let text = sent.try_recv().unwrap();
    assert!(text.ends_with("PRIVMSG kim :\u{1f44d}"), "{text}");
    a.open_target(chip.clone(), false);
    assert_eq!(sent.try_recv().unwrap(), ask);
    tagdeny(&mut a, deny);
    assert_eq!(a.input, "kim: \u{1f44d}");
    assert_eq!(a.state.buffers[1].reacts.len(), 1);

    // The answer comes after a change of buffer, so the input there stays as it is.
    a.open_target(chip.clone(), false);
    assert_eq!(sent.try_recv().unwrap(), ask);
    a.current = Some("irc.x.#a".into());
    a.input = "draft".into();
    tagdeny(&mut a, deny);
    assert_eq!(a.input, "draft");
    assert!(a.toast.is_some());
    a.current = Some("irc.x.kim".into());

    // Without a msgid nobody has to ask.
    a.open_target(Target::React(None, "kim".into(), "\u{1f44d}".into()), false);
    assert_eq!(a.input, "kim: \u{1f44d}");

    a.conn = Conn::Down("gone".into());
    a.open_target(chip, false);
    assert!(sent.try_recv().is_err());
}

#[test]
fn settings_add_and_remove_the_trigger() {
    let (mut a, mut sent) = app();
    a.settings = Some(row_at(&a, "messages", "reactions and typing of others"));
    press(&mut a, KeyCode::Left, KeyModifiers::NONE);
    assert!(sent.try_recv().is_err());
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    let add = sent.try_recv().unwrap();
    assert!(
        add.starts_with("input core.weechat /trigger addreplace tjattui signal \"*,irc_in2_tagmsg\" \"${tg_signal_data} =~"),
        "{add}"
    );
    assert!(!add.contains("  ") && !add.contains('\n'), "{add}");
    let add = sent.try_recv().unwrap();
    assert!(add.starts_with("input core.weechat /trigger addreplace tjattui_typing signal"));
    assert!(!add.contains("  ") && !add.contains('\n'), "{add}");
    assert!(a.state.trigger);
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(
        sent.try_recv().unwrap(),
        "input core.weechat /trigger del tjattui"
    );
}

#[test]
fn tells_others_about_typing_only_when_asked() {
    let (mut a, mut sent) = app();
    let ch = |c| KeyCode::Char(c);
    let none = KeyModifiers::NONE;
    let b = &mut a.state.buffers[1];
    b.lines = crate::preview::tests::buffer(&["hello"]).lines;
    b.lines[0].id = Some("m1".into());
    press(&mut a, ch('h'), none);
    assert!(sent.try_recv().is_err());

    a.ui.send_typing = true;
    let notice = |s: &str| format!("input 0x2 /quote @+typing={s} TAGMSG kim");
    press(&mut a, ch('i'), none);
    assert_eq!(sent.try_recv().unwrap(), notice("active"));
    press(&mut a, ch('!'), none);
    press(&mut a, KeyCode::Left, none);
    assert!(sent.try_recv().is_err());
    a.typed.as_mut().unwrap().1 -= std::time::Duration::from_secs(5);
    press(&mut a, KeyCode::Left, none);
    assert!(sent.try_recv().is_err());
    press(&mut a, ch('x'), none);
    assert_eq!(sent.try_recv().unwrap(), notice("active"));
    press(&mut a, ch('u'), KeyModifiers::CONTROL);
    a.input.clear();
    a.tell_typing();
    assert_eq!(sent.try_recv().unwrap(), notice("done"));

    // A command is private, and a sent message needs no more notice.
    press(&mut a, ch('/'), none);
    assert!(sent.try_recv().is_err());
    a.input = "h".into();
    a.cursor = 1;
    press(&mut a, ch('i'), none);
    assert_eq!(sent.try_recv().unwrap(), notice("active"));
    press(&mut a, KeyCode::Enter, none);
    assert_eq!(sent.try_recv().unwrap(), "input 0x2 hi");
    assert!(sent.try_recv().is_err());

    // Without message tags the server does not know TAGMSG.
    a.state.buffers[1].lines[0].id = None;
    press(&mut a, ch('h'), none);
    assert!(sent.try_recv().is_err());
}

#[test]
fn a_password_is_hidden_and_not_kept() {
    let shown = |text: &str, service| secret_from(text, service).map(|i| text[..i].to_string());
    for (head, tail) in [
        ("/msg NickServ IDENTIFY ", "ann pw"),
        ("/msg  -server x nickserv id ", "pw"),
        ("/quote nickserv register ", "pw a@example.test"),
        ("/msg nickserv set password ", "pw"),
        ("/msg nickserv ghost ann ", "pw"),
        ("/oper ann ", "pw"),
        ("/quote pass ", "pw"),
        ("/secure set libera ", "pw"),
        ("/set irc.server.x.sasl_password ", "\u{e9}pw"),
    ] {
        assert_eq!(
            shown(&format!("{head}{tail}"), false).as_deref(),
            Some(head)
        );
        assert_eq!(shown(head, false), None);
    }
    assert_eq!(shown("identify pw", true).as_deref(), Some("identify "));
    for text in [
        "identify pw",
        "/msg ann id pw",
        "/msg nickserv help",
        "/set x.y z",
        "",
    ] {
        assert_eq!(shown(text, false), None);
    }

    let (mut a, mut sent) = app();
    a.on_paste("/msg nickserv identify pw");
    press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
    assert_eq!(
        sent.try_recv().unwrap(),
        "input 0x2 /msg nickserv identify pw"
    );
    assert!(a.history.is_empty());
}

#[test]
fn esc_and_a_digit_open_a_buffer_by_its_number() {
    let (mut a, _sent) = app();
    for (b, n) in a.state.buffers.iter_mut().zip([2, 10]) {
        b.number = n;
    }
    // Two buffers that are merged in WeeChat.
    let mut merged = a.state.buffers[0].clone();
    merged.full_name = "irc.x.#b".into();
    a.state.buffers.insert(1, merged);
    let (esc, none) = (KeyCode::Esc, KeyModifiers::NONE);
    let go = |a: &mut App, d: char, alt: bool| {
        if !alt {
            press(a, esc, none);
        }
        let mods = if alt { KeyModifiers::ALT } else { none };
        press(a, KeyCode::Char(d), mods);
        a.current.clone().unwrap()
    };
    assert_eq!(go(&mut a, '2', false), "irc.x.#a");
    assert_eq!(go(&mut a, '2', false), "irc.x.#b");
    assert_eq!(go(&mut a, '2', true), "irc.x.#a");
    assert_eq!(go(&mut a, '0', false), "irc.x.kim");
    assert_eq!(go(&mut a, '7', false), "irc.x.kim");
    assert_eq!(a.input, "");

    // Not right after Esc, a digit is text.
    press(&mut a, esc, none);
    press(&mut a, KeyCode::Char('x'), none);
    press(&mut a, KeyCode::Char('2'), none);
    press(&mut a, esc, none);
    a.esc = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(1));
    press(&mut a, KeyCode::Char('2'), none);
    assert_eq!(
        (a.input.as_str(), a.current.as_deref()),
        ("x22", Some("irc.x.kim"))
    );
}
