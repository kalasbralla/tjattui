use super::*;

// One shell for each size: channels at the left, the chat with its composer in the middle and
// the panels of [ui] panels at the right, as in Slack. Small windows keep only the chat.
pub(super) fn draw_main(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.compact = app.ui.minimal || area.width < COMPACT_W || area.height < COMPACT_H;
    let compact = app.compact && app.settings.is_none();
    let (head, stats, body, footer) = if compact {
        f.render_widget(Block::new().style(Style::new().bg(t().bg)), area);
        // A row of air under the header, with a hairline in the color of the header as its edge.
        let head_h = u16::from(area.height >= 20);
        // An empty row at the bottom, so the input does not touch the edge of the window.
        let [head, air, body, _] = Layout::vertical([
            Constraint::Length(head_h),
            Constraint::Length(head_h),
            Constraint::Fill(1),
            Constraint::Length(u16::from(area.height >= 12)),
        ])
        .areas(area);
        half(f, air, "▔", t().surface);
        (head, Rect::default(), body, Rect::default())
    } else {
        f.render_widget(Block::new().style(Style::new().bg(t().surface)), area);
        let area = Rect {
            x: area.x + 1,
            width: area.width.saturating_sub(2),
            ..area
        };
        let stats_h = if app.ui.stats && app.settings.is_none() && area.height >= 30 {
            3
        } else {
            0
        };
        let [head, _, stats, _, body, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(stats_h),
            Constraint::Length(u16::from(stats_h > 0)),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);
        (head, stats, body, footer)
    };
    if head.height > 0 {
        if compact {
            f.render_widget(Block::new().style(Style::new().bg(t().surface)), head);
        }
        let bar = Rect {
            x: head.x + 1,
            width: head.width.saturating_sub(2),
            ..head
        };
        draw_header(f, app, bar);
        menu_button(f, app, bar.x, bar.y);
    }
    if stats.height > 0
        && let Some(b) = app.buffer()
    {
        draw_stats(f, b, stats);
        app.hits.push((stats, Target::View("daily")));
    }
    if footer.height > 0 {
        draw_footer(f, app, footer);
    }
    if app.settings.is_some() {
        draw_settings(f, app, body);
        return;
    }
    if app.daily.is_some() {
        app.buffer_hits.clear();
        draw_daily(f, app, body);
        return;
    }
    if app.gallery {
        app.buffer_hits.clear();
        draw_images(f, app, body, None, "gallery");
        closer(f, app, body, "gallery");
        return;
    }
    if app.profile.is_some() {
        app.buffer_hits.clear();
        draw_profile(f, app, body);
        if head.height == 0 {
            menu_button(
                f,
                app,
                body.right().saturating_sub(2),
                body.bottom().saturating_sub(1),
            );
        }
        return;
    }
    app.body = body;
    let list_w = if app.ui.buffer_list && !compact {
        app.ui.list_width.max(16).min(body.width / 3)
    } else {
        0
    };
    let side_w = if app.ui.side_width > 0 {
        app.ui.side_width.max(28).min(body.width * 6 / 10)
    } else {
        (body.width * 3 / 10).clamp(34, 62)
    };
    let min_chat = if compact { 70 } else { 50 };
    // The sidebar gets narrower to fit, down to 28 columns, before it hides.
    let room = body.width.saturating_sub(list_w + min_chat);
    let side_w = side_w.min(room);
    let side = app.ui.side_panels && !app.ui.panels.is_empty() && side_w >= 28;
    SIDE.set(side);
    app.side_shown = side;
    let [list, center, right] = Layout::horizontal([
        Constraint::Length(list_w),
        Constraint::Fill(1),
        Constraint::Length(if side { side_w } else { 0 }),
    ])
    .spacing(if compact { 2 } else { 1 })
    .areas(body);
    let input_h = input_height(app, center.width);
    let [chat, gap, strip, input] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(u16::from(app.reply.is_some() || !app.transfers.is_empty())),
        Constraint::Length(input_h),
    ])
    .areas(center);
    let _ = gap;
    draw_transfers(f, app, strip);
    draw_reply(f, app, strip);
    let _ = gap;
    if list_w > 0 {
        let hits = draw_buffers(f, app, list);
        app.buffer_hits = hits;
        closer(f, app, list, "list");
        let edge = Rect {
            x: list.right(),
            width: 1,
            ..list
        };
        grip(f, app, edge, Drag::List);
    } else {
        app.buffer_hits.clear();
    }
    if side {
        let edge = Rect {
            x: right.x.saturating_sub(1),
            width: 1,
            ..right
        };
        grip(f, app, edge, Drag::Side);
    }
    draw_chat(f, app, chat);
    if side {
        draw_sidebar(f, app, right);
    }
    draw_input(f, app, input);
    if head.height == 0 {
        menu_button(f, app, input.right().saturating_sub(2), input.y);
    }
}

// The cells of a drag selection, in reverse colors.
pub(super) fn draw_selection(f: &mut Frame, app: &App) {
    let Some((a, b)) = app.selection else { return };
    let (a, b) = if (a.y, a.x) <= (b.y, b.x) {
        (a, b)
    } else {
        (b, a)
    };
    let area = app.chat_rect;
    let style = Style::new().fg(t().bg).bg(t().accent2);
    for y in a.y..=b.y {
        let x0 = if y == a.y { a.x } else { area.x };
        let x1 = if y == b.y { b.x + 1 } else { area.right() };
        for x in x0..x1 {
            if let Some(c) = f.buffer_mut().cell_mut((x, y)) {
                c.set_style(style);
            }
        }
    }
}

pub(super) fn draw_header(f: &mut Frame, app: &mut App, area: Rect) {
    let (name, icon) = app.identity();
    let mut left = vec![Span::raw("   ")];
    left.extend(gradient(&name, t().accent, t().accent2));
    left.push(Span::styled(
        format!(" {icon} "),
        Style::new().fg(t().accent2),
    ));
    let topic = app
        .buffer()
        .map(|b| b.title.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty());
    let topic_x = area.x + Line::from(left.clone()).width() as u16 + 1;
    if let Some(s) = &topic {
        let g = t().glyph;
        left.push(Span::styled(format!(" {g} "), Style::new().fg(t().accent)));
        left.extend(rainbow(s));
    }
    let (dot, label) = match &app.conn {
        Conn::Connecting => (t().warning, "connecting".to_string()),
        Conn::Up(_) => (t().success, "connected".to_string()),
        Conn::Down(r) => (t().error, format!("down: {r}")),
    };
    // Unread private messages: a chip with the newest sender, a click opens it.
    let dms = app.unread_private();
    let dm = dms.first().map(|b| {
        let more = if dms.len() > 1 {
            format!(" +{}", dms.len() - 1)
        } else {
            String::new()
        };
        (
            format!("{} {}{more}", crate::icons::mail(), b.name()),
            b.full_name.clone(),
        )
    });
    let mut right = Vec::new();
    if let Some((label, _)) = &dm {
        right.push(chip(label.clone(), t().bg, t().warning));
        right.push(Span::raw("  "));
    }
    // The tabs of the pages.
    // From 110 columns a tab has its icon and its name, from 70 only its icon. The topic gives
    // way first.
    let named = area.width >= 110;
    let tab_label = |icon: &str, name: &str| {
        if named {
            format!("{icon} {name}")
        } else {
            icon.to_string()
        }
    };
    let mut tabs: Vec<(String, &'static str)> = vec![
        (tab_label(crate::icons::channel(), "chat"), "chat"),
        (tab_label(crate::icons::image(), "gallery"), "gallery"),
        (tab_label(crate::icons::stats(), "daily"), "daily"),
    ];
    if let Some(p) = &app.profile {
        tabs.push((tab_label(crate::icons::nick(&t().name), &p.nick), "profile"));
    }
    let tabs_w: u16 = tabs.iter().map(|(s, _)| s.width() as u16 + 3).sum();
    let tabs_w = if area.width >= 70 { tabs_w } else { 0 };
    let dm_w = Line::from(right.clone()).width() as u16;
    // A long error gives way to the tabs. The setup shows it whole.
    let room = area.width.saturating_sub(tabs_w + dm_w + 32) as usize;
    let label = fit_left(&label, room.max(16));
    right.extend([
        Span::styled("● ", Style::new().fg(dot)),
        Span::styled(format!("{label}  "), Style::new().fg(t().soft)),
    ]);
    right.push(chip(
        Local::now().format("%H:%M").to_string(),
        t().bg,
        t().accent,
    ));
    let right = Line::from(right).right_aligned();
    let right_w = right.width() as u16;
    let [l, tb, r] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(tabs_w),
        Constraint::Length(right_w.min(area.width / 2 + 20)),
    ])
    .spacing(2)
    .areas(area);
    if tb.width > 0 {
        let now = app.view();
        let mut x = tb.x;
        for (label, v) in tabs {
            let w = label.width() as u16 + 2;
            let r = Rect { x, width: w, ..tb }.intersection(tb);
            if r.is_empty() {
                break;
            }
            f.render_widget(Line::from(tab(&label, v == now)), r);
            app.hits.push((r, Target::View(v)));
            // In minimal mode the active tab runs into the page under it.
            if v == now && app.compact && r.bottom() < f.area().bottom() {
                let buf = f.buffer_mut();
                for cx in r.left()..r.right().min(buf.area.right()) {
                    let c = &mut buf[(cx, r.y + 1)];
                    c.set_symbol(" ");
                    c.set_bg(t().bg);
                }
            }
            x += w + 1;
        }
    }
    let end = l.x + Line::from(left.clone()).width() as u16;
    f.render_widget(Paragraph::new(Line::from(left)), l);
    f.render_widget(Paragraph::new(right), r);
    if let Some((_, name)) = dm {
        let x = r.right().saturating_sub(right_w.min(r.width));
        let w = dm_w.saturating_sub(2).min(r.width);
        app.hits
            .push((Rect { x, width: w, ..r }, Target::Buffer(name)));
    }
    if topic.is_some() && topic_x < l.right() {
        let hit = Rect {
            x: topic_x,
            y: l.y,
            width: end.min(l.right()) - topic_x,
            height: 1,
        };
        app.hits.push((hit, Target::Topic));
    }
}

// Sections as in Slack: channels, direct messages, then the server and core buffers. Returns
// the area and the full name of each row, for clicks.
pub(super) fn draw_buffers(f: &mut Frame, app: &mut App, area: Rect) -> Vec<(Rect, String)> {
    let net = app
        .state
        .buffers
        .iter()
        .find(|b| b.kind == "server")
        .map_or("weechat", |b| b.name());
    let (dot, state) = match &app.conn {
        Conn::Up(_) => (t().success, "online"),
        Conn::Connecting => (t().warning, "connecting"),
        Conn::Down(_) => (t().error, "offline"),
    };
    let block = panel(Line::from(vec![
        title(net),
        Span::styled("● ", Style::new().fg(dot)),
        Span::styled(format!("{state} "), Style::new().fg(t().dim)),
    ]));
    let inner = block.inner(area);
    f.render_widget(block, area);
    let width = inner.width as usize;
    let mut rows: Vec<(Line<'static>, Option<String>)> = Vec::new();
    type Pick = fn(&Buffer) -> bool;
    let sections: [(&str, Pick); 3] = [
        ("channels", |b| b.kind == "channel"),
        ("direct messages", |b| b.kind == "private"),
        ("servers", |b| b.kind != "channel" && b.kind != "private"),
    ];
    for (name, pick) in sections {
        let list: Vec<&Buffer> = app.shown().filter(|b| pick(b)).collect();
        if list.is_empty() {
            continue;
        }
        if !rows.is_empty() {
            rows.push((Line::default(), None));
        }
        let head = Line::from(vec![
            Span::styled("▾ ", Style::new().fg(t().dim)),
            Span::styled(name, Style::new().fg(t().soft).bold()),
        ]);
        rows.push((head, None));
        for b in list {
            let on = Some(b.full_name.as_str()) == app.current.as_deref();
            let badge = if b.highlights > 0 {
                chip(b.highlights.to_string(), t().bg, t().warning)
            } else if b.unread > 0 {
                chip(b.unread.to_string(), t().fg, t().overlay)
            } else {
                Span::raw("")
            };
            let style = if on {
                Style::new().fg(t().bright).bold()
            } else if b.highlights > 0 || b.unread > 0 {
                Style::new().fg(t().fg).bold()
            } else {
                Style::new().fg(t().soft)
            };
            let (glyph, name) = match b.kind.as_str() {
                "channel" => (
                    Span::styled(
                        format!(" {} ", crate::icons::channel()),
                        Style::new().fg(t().dim),
                    ),
                    b.name().trim_start_matches(['#', '&']),
                ),
                "private" => (
                    Span::styled(
                        format!(" {} ", crate::icons::nick(&t().name)),
                        Style::new().fg(nick_color(b.name())),
                    ),
                    b.name(),
                ),
                _ => (
                    Span::styled(
                        format!(" {} ", crate::icons::server()),
                        Style::new().fg(t().dim),
                    ),
                    b.name(),
                ),
            };
            let room = width.saturating_sub(5 + badge.width());
            let shown = fit_left(name, room);
            let pad = room.saturating_sub(shown.width());
            let mark = if on {
                Span::styled("▌", Style::new().fg(t().accent))
            } else {
                Span::raw(" ")
            };
            let line = Line::from(vec![
                mark,
                glyph,
                Span::raw(" "),
                Span::styled(shown, style),
                Span::raw(" ".repeat(pad)),
                badge,
            ]);
            let line = if on {
                line.style(Style::new().bg(t().overlay))
            } else {
                line
            };
            rows.push((line, Some(b.full_name.clone())));
        }
    }
    // A new open buffer scrolls into view. The wheel scrolls to the others.
    let height = inner.height as usize;
    let mut skip = scroll_of(app, "list", inner, rows.len());
    if app.list_at != app.current {
        let at = rows
            .iter()
            .position(|(_, n)| n.is_some() && *n == app.current);
        if let Some(i) = at {
            skip = skip.min(i).max((i + 1).saturating_sub(height));
            app.list_at = app.current.clone();
        }
    }
    skip = skip.min(rows.len().saturating_sub(height));
    app.panel_scroll.insert("list".into(), skip);
    let mut hits = Vec::new();
    for (i, (line, name)) in rows.into_iter().skip(skip).take(height).enumerate() {
        let r = Rect {
            y: inner.y + i as u16,
            height: 1,
            ..inner
        };
        f.render_widget(line, r);
        hits.extend(name.map(|n| (r, n)));
    }
    hits
}

// The three newest file transfers in one row, with their buttons.
// A short notice for 6 s in the last row, on each page and in each layout.
pub(super) fn draw_toast(f: &mut Frame, app: &App) {
    let Some((msg, at)) = &app.toast else { return };
    let area = f.area();
    if at.elapsed().as_secs() >= 6 || area.height == 0 {
        return;
    }
    let label = chip(
        fit_left(msg, (area.width as usize).saturating_sub(4)),
        t().bg,
        t().warning,
    );
    let w = (label.width() as u16).min(area.width);
    let r = Rect {
        x: area.right().saturating_sub(w + 1).max(area.x),
        y: area.bottom() - 1,
        width: w,
        height: 1,
    };
    f.render_widget(Clear, r);
    f.render_widget(label, r);
}

// The message that you reply to, above the input.
pub(super) fn draw_reply(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(r) = &app.reply else { return };
    let end = " Esc × ";
    let mut spans = vec![
        Span::styled(" ↳ reply to ", Style::new().fg(t().dim)),
        Span::styled(r.nick.clone(), Style::new().fg(nick_color(&r.nick)).bold()),
        Span::raw("  "),
    ];
    let used: usize = spans.iter().map(|s| s.width()).sum::<usize>() + end.width();
    let text = fit_left(&r.text, (area.width as usize).saturating_sub(used));
    spans.push(Span::styled(text, Style::new().fg(t().soft)));
    f.render_widget(Clear, area);
    f.render_widget(
        Paragraph::new(Line::from(spans)).style(Style::new().bg(t().surface)),
        area,
    );
    let x = Rect {
        x: area.right().saturating_sub(end.width() as u16),
        width: (end.width() as u16).min(area.width),
        ..area
    };
    f.render_widget(Span::styled(end, Style::new().fg(t().dim)), x);
    app.closers.push((x, "reply".into()));
}

pub(super) fn draw_transfers(f: &mut Frame, app: &mut App, area: Rect) {
    app.xfer_hits.clear();
    if area.height == 0 {
        return;
    }
    f.render_widget(Block::new().style(Style::new().bg(t().surface)), area);
    let mut x = area.x + 1;
    let start = app.transfers.len().saturating_sub(3);
    let items = app.transfers[start..].to_vec();
    for tr in items {
        let mut spans: Vec<(Span<'static>, Option<XAct>)> = Vec::new();
        let who = Style::new().fg(nick_color(&tr.nick)).bold();
        let name = fit_left(&tr.name, 24);
        let size = transfer::human(tr.size);
        match (&tr.state, tr.incoming) {
            (transfer::State::Offered, _) => {
                spans.push((
                    Span::styled(format!("{} ", t().glyph), Style::new().fg(t().accent)),
                    None,
                ));
                spans.push((Span::styled(tr.nick.clone(), who), None));
                spans.push((
                    Span::styled(format!(" sends {name} {size} "), Style::new().fg(t().fg)),
                    None,
                ));
                spans.push((chip("accept", t().bg, t().success), Some(XAct::Accept)));
                spans.push((Span::raw(" "), None));
                spans.push((chip("no", t().bg, t().error), Some(XAct::Decline)));
            }
            (transfer::State::Running, true) => {
                spans.push((
                    Span::styled(format!("⇣ {name} from "), Style::new().fg(t().fg)),
                    None,
                ));
                spans.push((Span::styled(tr.nick.clone(), who), None));
                spans.push((Span::styled(" …", Style::new().fg(t().dim)), None));
            }
            (transfer::State::Running, false) => {
                spans.push((
                    Span::styled(format!("⇡ {name} {size} → "), Style::new().fg(t().fg)),
                    None,
                ));
                spans.push((Span::styled(tr.nick.clone(), who), None));
                spans.push((Span::styled(": waiting", Style::new().fg(t().dim)), None));
            }
            (transfer::State::Done(_), true) => {
                spans.push((
                    Span::styled(format!("✓ {name} "), Style::new().fg(t().success)),
                    None,
                ));
                spans.push((chip("open", t().bg, t().accent), Some(XAct::Open)));
            }
            (transfer::State::Done(_), false) => {
                spans.push((Span::styled("✓ ", Style::new().fg(t().success)), None));
                spans.push((Span::styled(tr.nick.clone(), who), None));
                spans.push((
                    Span::styled(format!(" has {name}"), Style::new().fg(t().fg)),
                    None,
                ));
            }
            (transfer::State::Failed(e), _) => {
                spans.push((
                    Span::styled(
                        fit_left(&format!("✗ {name}: {e}"), 48),
                        Style::new().fg(t().error),
                    ),
                    None,
                ));
            }
            (transfer::State::Declined, _) => {
                spans.push((
                    Span::styled(format!("— {name} declined"), Style::new().fg(t().dim)),
                    None,
                ));
            }
        }
        spans.push((
            Span::styled(" ×", Style::new().fg(t().dim)),
            Some(XAct::Dismiss),
        ));
        for (span, act) in spans {
            let w = span.width() as u16;
            if x + w > area.right() {
                return;
            }
            let r = Rect {
                x,
                width: w,
                ..area
            };
            f.render_widget(Line::from(span), r);
            if let Some(act) = act {
                app.xfer_hits.push((r, (tr.id, act)));
            }
            x += w;
        }
        x += 3;
    }
}

// The prompt before the input: the channel name, a chip or an icon, then " › ".
pub(super) fn prompt(app: &App, width: u16) -> (Span<'static>, Span<'static>) {
    let name = app.buffer().map_or("tjattui", |b| b.name());
    let name = fit_left(name, (width as usize / 3).max(6));
    let color = match app.conn {
        Conn::Up(_) => t().accent,
        Conn::Connecting => t().warning,
        Conn::Down(_) => t().error,
    };
    // A narrow nick column gets an icon in place of the channel name.
    let narrow = app.ui.style != MsgStyle::Slack && nick_w(&app.ui) < 10;
    let p = if narrow {
        Span::styled(
            crate::icons::talk().to_string(),
            Style::new().fg(color).bold(),
        )
    } else if app.ui.input_chip {
        chip(name, t().bg, color)
    } else {
        Span::styled(name.to_string(), Style::new().fg(color).bold())
    };
    (p, Span::styled(" › ", Style::new().fg(t().accent2).bold()))
}

// Where WeeChat splits a long message, as char indexes: IRC allows 512 bytes for a line with
// ":nick!user@host PRIVMSG #chan :" and CRLF (RFC 1459, 2.3), and WeeChat splits at a space.
// The host is not known here, so 80 bytes are kept for it.
pub(super) fn split_points(text: &str, chan: &str, me: &str) -> Vec<usize> {
    if text.starts_with('/') && !text.starts_with("/me ") {
        return Vec::new();
    }
    let limit = 512usize
        .saturating_sub(2 + 1 + me.len() + 80 + 9 + chan.len() + 2)
        .max(100);
    let mut out = Vec::new();
    let (mut start, mut bytes) = (0usize, 0usize);
    let mut last_space: Option<(usize, usize)> = None;
    for (ci, (bi, c)) in text.char_indices().enumerate() {
        if bi - bytes + c.len_utf8() > limit {
            let (cut_c, cut_b) = last_space.filter(|&(c0, _)| c0 > start).unwrap_or((ci, bi));
            out.push(cut_c);
            start = cut_c;
            bytes = cut_b;
            last_space = None;
        }
        if c == ' ' {
            last_space = Some((ci + 1, bi + 1));
        }
    }
    out
}

// The input in rows of w cells: each part of a split message starts on a new row. Returns the
// rows as (part, chars), and the row and the column of the cursor.
// A row of the input: the part that starts on it, and its text.
pub(super) type InputRow = (Option<usize>, String);

pub(super) fn input_rows(app: &App, w: usize) -> (Vec<InputRow>, (usize, usize)) {
    let (chan, me) = app.buffer().map_or(("", ""), |b| (b.name(), b.me.as_str()));
    let splits = split_points(&app.input, chan, me);
    let w = w.max(4);
    let mut rows: Vec<InputRow> = vec![(None, String::new())];
    let mut col = 0;
    let mut cur = (0, 0);
    let mut part = 0;
    let mut i = 0;
    for (g, cw) in graphemes(&app.input) {
        let next = i + g.chars().count();
        if (i..next).any(|k| splits.contains(&k)) {
            part += 1;
            rows.push((Some(part), String::new()));
            col = 0;
        }
        if col + cw > w {
            rows.push((None, String::new()));
            col = 0;
        }
        if (i..next).contains(&app.cursor) {
            cur = (rows.len() - 1, col);
        }
        rows.last_mut().unwrap().1.push_str(g);
        col += cw;
        i = next;
    }
    if app.cursor >= app.input.chars().count() {
        if col >= w {
            rows.push((None, String::new()));
            col = 0;
        }
        cur = (rows.len() - 1, col);
    }
    (rows, cur)
}

// The rows that the input needs in a width, at most 6.
pub fn input_height(app: &App, width: u16) -> u16 {
    let (p, s) = prompt(app, width);
    let w = (width as usize).saturating_sub(p.width() + s.width() + 4);
    (input_rows(app, w).0.len() as u16).clamp(1, 6)
}

pub(super) fn draw_input(f: &mut Frame, app: &mut App, area: Rect) {
    if area.is_empty() {
        return;
    }
    let (prompt, sep) = prompt(app, area.width);
    let name = app.buffer().map_or("tjattui", |b| b.name());
    let prompt_w = prompt.width() + sep.width();
    let avail = (area.width as usize).saturating_sub(prompt_w + 4);
    let (rows, (cr, cc)) = input_rows(app, avail);
    let parts = rows.iter().filter(|r| r.0.is_some()).count() + 1;
    let h = area.height.max(1) as usize;
    let top = (cr + 1).saturating_sub(h);
    let mut lines: Vec<Line> = Vec::new();
    let mut part = 0;
    for (i, (start, text)) in rows.iter().enumerate() {
        if let Some(p) = start {
            part = *p;
        }
        if i < top || i >= top + h {
            continue;
        }
        let lead = if i == 0 {
            vec![prompt.clone(), sep.clone()]
        } else if start.is_some() {
            vec![
                Span::raw(" ".repeat(prompt_w.saturating_sub(2))),
                Span::styled("✂ ", Style::new().fg(t().accent2)),
            ]
        } else {
            vec![Span::raw(" ".repeat(prompt_w))]
        };
        let color = if part % 2 == 0 {
            t().bright
        } else {
            theme::mix(t().accent2, t().bright, 0.55)
        };
        let mut spans = lead;
        spans.push(Span::styled(text.clone(), Style::new().fg(color)));
        lines.push(Line::from(spans));
    }
    if app.input.is_empty() {
        lines = vec![Line::from(vec![
            prompt.clone(),
            sep.clone(),
            Span::styled(
                format!("message {name} {}", t().glyph),
                Style::new().fg(t().dim).italic(),
            ),
        ])];
    }
    if parts > 1
        && let Some(last) = lines.last_mut()
    {
        let used = last.width();
        let label = format!("{parts} messages");
        let pad = (area.width as usize).saturating_sub(used + label.width() + 6);
        last.push_span(Span::raw(" ".repeat(pad)));
        last.push_span(chip(label, t().bg, t().accent2));
    }
    f.render_widget(
        Paragraph::new(lines)
            .style(Style::new().bg(t().overlay))
            .block(Block::new().padding(Padding::horizontal(2))),
        area,
    );
    // A click on the prompt opens the switcher.
    app.hits.push((
        Rect {
            x: area.x,
            width: (prompt_w as u16 + 2).min(area.width),
            height: 1,
            ..area
        },
        Target::Switcher,
    ));
    // Round ends on each row of the field.
    let (l, r) = caps();
    let buf = f.buffer_mut();
    for y in area.top()..area.bottom() {
        buf[(area.x, y)].set_symbol(l).set_bg(t().overlay);
        buf[(area.right() - 1, y)].set_symbol(r).set_bg(t().overlay);
    }
    f.set_cursor_position((
        area.x + 2 + prompt_w as u16 + cc as u16,
        area.y + (cr - top) as u16,
    ));
}

pub(super) fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let keys: &[(&str, &str)] = if app.settings.is_some() {
        &[
            ("Tab", "section"),
            ("Up/Down", "row"),
            ("Left/Right", "change"),
            ("Esc", "close"),
            ("C-c", "quit"),
        ]
    } else if app.hint.is_some() {
        &[
            ("a-z", "open"),
            ("A-Z", "in browser"),
            ("Enter", "newest link"),
            ("Esc", "cancel"),
        ]
    } else if app.menu {
        &[("a-z", "choose"), ("Esc", "close")]
    } else if app.player.is_some() {
        &[
            ("M-v", "full screen"),
            ("M-p", "pause"),
            ("Esc", "stop the video"),
            ("C-k", "jump"),
            ("F1", "help"),
        ]
    } else {
        &[
            ("C-k", "jump"),
            ("M-a", "activity"),
            ("C-o", "hints"),
            ("M-u", "nick links"),
            ("F2", "side"),
            ("F5", "dash"),
            ("F6", "theme"),
            ("F10", "menu"),
            ("F1", "help"),
            ("C-c", "quit"),
        ]
    };
    let mut right = Vec::new();
    right.push(Span::styled(
        format!("{} {}", t().glyph, t().name),
        Style::new().fg(t().accent2),
    ));
    right.push(Span::styled(
        concat!("  tjattui ", env!("CARGO_PKG_VERSION")),
        Style::new().fg(t().dim),
    ));
    let right = Line::from(right).right_aligned();
    let mut room = (area.width as usize).saturating_sub(right.width());
    let mut spans = Vec::new();
    for (k, label) in keys {
        let key = chip(*k, t().accent, t().overlay);
        let label = Span::styled(format!(" {label}  "), Style::new().fg(t().dim));
        room = room.saturating_sub(key.width() + label.width());
        if room == 0 {
            break;
        }
        spans.extend([key, label]);
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
    f.render_widget(Paragraph::new(right), area);
}
