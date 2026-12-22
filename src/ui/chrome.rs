use super::*;

// One shell for each size: channels at the left, the chat with its composer in the middle and
// the panels of [ui] panels at the right, as in Slack. Small windows keep only the chat.
pub(super) fn draw_main(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.compact = app.ui.minimal || area.width < COMPACT_W || area.height < COMPACT_H;
    let compact = app.compact && app.settings.is_none();
    let (head, body) = if compact {
        compact_frame(f, app, area)
    } else {
        full_frame(f, app, area)
    };
    if app.settings.is_some() {
        draw_settings(f, app, body);
        return;
    }
    if app.daily.is_some() {
        draw_daily(f, app, body);
    } else if app.gallery {
        draw_images(f, app, body, None, "gallery");
        closer(f, app, body, "gallery");
    } else {
        // Without a header the menu button is in the last row, or in the input.
        let mut y = body.bottom().saturating_sub(1);
        if app.profile.is_some() {
            draw_profile(f, app, body);
        } else {
            y = draw_columns(f, app, body, compact);
        }
        if head.height == 0 {
            menu_button(f, app, body.right().saturating_sub(2), y);
        }
    }
}

// Minimal mode: the header with a hairline in its color as its edge, a row of air, and an empty
// row at the bottom, so the input does not touch the edge of the window.
fn compact_frame(f: &mut Frame, app: &mut App, area: Rect) -> (Rect, Rect) {
    f.render_widget(Block::new().style(Style::new().bg(t().bg)), area);
    let head_h = u16::from(area.height >= 20);
    let [head, air, body, _] = Layout::vertical([
        Constraint::Length(head_h),
        Constraint::Length(head_h),
        Constraint::Fill(1),
        Constraint::Length(u16::from(area.height >= 12)),
    ])
    .areas(area);
    half(f, air, "▔", t().surface);
    f.render_widget(Block::new().style(Style::new().bg(t().surface)), head);
    draw_header(f, app, head);
    (head, body)
}

// The full layout has a stat row and a footer too.
fn full_frame(f: &mut Frame, app: &mut App, area: Rect) -> (Rect, Rect) {
    f.render_widget(Block::new().style(Style::new().bg(t().surface)), area);
    let area = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };
    let with_stats = app.ui.stats && app.settings.is_none() && area.height >= 30;
    let [head, _, stats, _, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(if with_stats { 3 } else { 0 }),
        Constraint::Length(u16::from(with_stats)),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(area);
    draw_header(f, app, head);
    if stats.height > 0
        && let Some(b) = app.buffer()
    {
        draw_stats(f, b, stats);
        app.hits.push((stats, Target::View("daily")));
    }
    if footer.height > 0 {
        draw_footer(f, app, footer);
    }
    (head, body)
}

// The channel list, the chat with its input, and the sidebar. Returns the first row of the input.
fn draw_columns(f: &mut Frame, app: &mut App, body: Rect, compact: bool) -> u16 {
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
    let side_w = side_w.min(body.width.saturating_sub(list_w + min_chat));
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
    let [chat, typing, reply, input] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(u16::from(app.reply.is_some())),
        Constraint::Length(input_height(app, center.width)),
    ])
    .areas(center);
    draw_typing(f, app, typing);
    draw_reply(f, app, reply);
    if list_w > 0 {
        draw_buffers(f, app, list);
        closer(f, app, list, "list");
        let edge = Rect {
            x: list.right(),
            width: 1,
            ..list
        };
        grip(f, app, edge, Drag::List);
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
    input.y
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
    if area.height == 0 {
        return;
    }
    let area = Rect {
        x: area.x + 1,
        width: area.width.saturating_sub(2),
        ..area
    };
    let mut left = vec![Span::raw("   ")];
    left.extend(gradient(&app.ui.app_name, t().accent, t().accent2));
    left.push(fg(format!(" {} ", app.ui.app_icon), t().accent2));
    let topic_x = area.x + width_of(&left) as u16 + 1;
    let topic = app.buffer().map(Buffer::topic).filter(|s| !s.is_empty());
    if let Some(s) = &topic {
        left.push(fg(format!(" {} ", t().glyph), t().accent));
        left.extend(rainbow(s));
    }
    let (dot, label) = match &app.conn {
        Conn::Connecting => (t().warning, "connecting".to_string()),
        Conn::Up(_) => (t().success, "connected".to_string()),
        Conn::Down(r) => (t().error, format!("down: {r}")),
    };
    // The numbers of the buffers with new messages, as the Act list of irssi.
    let act: Vec<(Span, String)> = app
        .shown()
        .filter(|b| b.unread + b.highlights > 0 && app.current.as_ref() != Some(&b.full_name))
        .take(8)
        .map(|b| {
            let color = if b.highlights > 0 {
                t().warning
            } else {
                t().fg
            };
            (bold(format!("{} ", b.number), color), b.full_name.clone())
        })
        .collect();
    // Unread private messages: a chip with the newest sender, a click opens it.
    let dms = app.unread_private();
    let dm = dms.first().map(|b| b.full_name.clone());
    let mut right = Vec::new();
    if !act.is_empty() {
        right.push(dim("act "));
        right.extend(act.iter().map(|(s, _)| s.clone()));
        right.push(Span::raw(" "));
    }
    let act_w = width_of(&right) as u16;
    if let Some(b) = dms.first() {
        let more = match dms.len() {
            1 => String::new(),
            n => format!(" +{}", n - 1),
        };
        let label = format!("{} {}{more}", crate::icons::mail(), b.name());
        right.extend([chip(label, t().bg, t().warning), Span::raw("  ")]);
    }
    let dm_w = width_of(&right) as u16 - act_w;
    let tabs = page_tabs(app, area.width >= 110);
    let tabs_w: u16 = tabs.iter().map(|(s, _)| s.width() as u16 + 3).sum();
    let tabs_w = if area.width >= 70 { tabs_w } else { 0 };
    // A long error gives way to the tabs. The setup shows it whole.
    let room = area.width.saturating_sub(tabs_w + act_w + dm_w + 32) as usize;
    let label = fit_left(&label, room.max(16));
    let time = Local::now().format("%H:%M").to_string();
    right.extend([
        fg("● ", dot),
        fg(format!("{label}  "), t().soft),
        chip(time, t().bg, t().accent),
    ]);
    let right_w = width_of(&right) as u16;
    let [l, middle, r] = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(tabs_w),
        Constraint::Length(right_w.min(area.width / 2 + 20)),
    ])
    .spacing(2)
    .areas(area);
    draw_tabs(f, app, middle, tabs);
    let end = l.x + width_of(&left) as u16;
    f.render_widget(Paragraph::new(Line::from(left)), l);
    f.render_widget(Paragraph::new(Line::from(right).right_aligned()), r);
    let start = r.right().saturating_sub(right_w.min(r.width));
    let mut x = start + 4;
    for (s, name) in act {
        let width = s.width() as u16;
        let hit = Rect { x, width, ..r }.intersection(r);
        app.hits.push((hit, Target::Buffer(name)));
        x += width;
    }
    if let Some(name) = dm {
        let hit = Rect {
            x: start + act_w,
            width: dm_w.saturating_sub(2).min(r.width),
            ..r
        };
        app.hits.push((hit, Target::Buffer(name)));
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
    menu_button(f, app, area.x, area.y);
}

// The label and the page of each tab: its icon, and its name when there is room.
fn page_tabs(app: &App, named: bool) -> Vec<(String, &'static str)> {
    let label = |icon: &str, name: &str| {
        if named {
            format!("{icon} {name}")
        } else {
            icon.to_string()
        }
    };
    let mut tabs = vec![
        (label(crate::icons::channel(), "chat"), "chat"),
        (label(crate::icons::image(), "gallery"), "gallery"),
        (label(crate::icons::stats(), "daily"), "daily"),
    ];
    if let Some(p) = &app.profile {
        tabs.push((label(crate::icons::nick(&t().name), &p.nick), "profile"));
    }
    tabs
}

fn draw_tabs(f: &mut Frame, app: &mut App, area: Rect, tabs: Vec<(String, &'static str)>) {
    let now = app.view();
    let mut x = area.x;
    for (label, page) in tabs {
        let width = label.width() as u16 + 2;
        let r = Rect { x, width, ..area }.intersection(area);
        if r.is_empty() {
            break;
        }
        f.render_widget(Line::from(tab(&label, page == now)), r);
        app.hits.push((r, Target::View(page)));
        // In minimal mode the active tab runs into the page under it.
        if page == now && app.compact && r.bottom() < f.area().bottom() {
            let buf = f.buffer_mut();
            for x in r.left()..r.right().min(buf.area.right()) {
                buf[(x, r.y + 1)].set_symbol(" ").set_bg(t().bg);
            }
        }
        x += width + 1;
    }
}

// Sections as in Slack: channels, direct messages, then the server and core buffers.
pub(super) fn draw_buffers(f: &mut Frame, app: &mut App, area: Rect) {
    let server = app.state.buffers.iter().find(|b| b.kind == "server");
    let (dot, state) = match &app.conn {
        Conn::Up(_) => (t().success, "online"),
        Conn::Connecting => (t().warning, "connecting"),
        Conn::Down(_) => (t().error, "offline"),
    };
    let name = Line::from(vec![
        title(server.map_or("weechat", |b| b.name())),
        fg("● ", dot),
        dim(format!("{state} ")),
    ]);
    let inner = framed(f, area, name);
    let mut rows: Vec<(Line<'static>, Option<String>)> = Vec::new();
    type Pick = fn(&&Buffer) -> bool;
    let sections: [(&str, Pick); 3] = [
        ("channels", |b| b.kind == "channel"),
        ("direct messages", |b| b.kind == "private"),
        ("servers", |b| b.kind != "channel" && b.kind != "private"),
    ];
    for (name, pick) in sections {
        let mut list = app.shown().filter(pick).peekable();
        if list.peek().is_none() {
            continue;
        }
        if !rows.is_empty() {
            rows.push((Line::default(), None));
        }
        let head = Line::from(vec![dim("▾ "), bold(name, t().soft)]);
        rows.push((head, None));
        for b in list {
            let on = Some(&b.full_name) == app.current.as_ref();
            let row = buffer_row(b, on, inner.width as usize);
            rows.push((row, Some(b.full_name.clone())));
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
    for (i, (line, name)) in rows.into_iter().skip(skip).take(height).enumerate() {
        let r = row_of(inner, i);
        f.render_widget(line, r);
        app.buffer_hits.extend(name.map(|n| (r, n)));
    }
}

fn buffer_row(b: &Buffer, on: bool, width: usize) -> Line<'static> {
    let (glyph, name) = match b.kind.as_str() {
        "channel" => (
            dim(format!(" {} ", crate::icons::channel())),
            b.name().trim_start_matches(['#', '&']),
        ),
        "private" => {
            let icon = crate::icons::nick(&t().name);
            (fg(format!(" {icon} "), nick_color(b.name())), b.name())
        }
        _ => (dim(format!(" {} ", crate::icons::server())), b.name()),
    };
    let badge = badge(b);
    let room = width.saturating_sub(7 + badge.width());
    let name = fit_left(name, room);
    let pad = room.saturating_sub(name.width());
    let name = if on {
        bold(name, t().bright)
    } else if b.highlights > 0 || b.unread > 0 {
        bold(name, t().fg)
    } else {
        fg(name, t().soft)
    };
    let mark = if on {
        fg("▌", t().accent)
    } else {
        Span::raw(" ")
    };
    let pad = Span::raw(" ".repeat(pad));
    let number = dim(format!("{:>2}", b.number));
    Line::from(vec![mark, number, glyph, Span::raw(" "), name, pad, badge]).style(row_style(on))
}

// A short notice for 6 s in the last row, on each page and in each layout.
// Returns the area of the toast in the first frame that has it.
pub(super) fn draw_toast(f: &mut Frame, app: &mut App) -> Option<Rect> {
    let (msg, at) = app.toast.as_ref()?;
    let area = f.area();
    if at.elapsed().as_secs() >= 6 || area.height == 0 {
        return None;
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
    let at = Some(*at);
    (std::mem::replace(&mut app.fx_toast, at) != at).then_some(r)
}

// Who types now, in the row above the input.
fn draw_typing(f: &mut Frame, app: &App, area: Rect) {
    let now = std::time::Instant::now();
    let nicks: Vec<&String> = app
        .buffer()
        .iter()
        .flat_map(|b| &b.typing)
        .filter(|(_, until)| *until > now)
        .map(|(n, _)| n)
        .collect();
    let mut spans = vec![Span::raw("  ")];
    for (i, n) in nicks.iter().take(3).enumerate() {
        if i > 0 {
            spans.push(dim(", "));
        }
        spans.push(fg(fit_left(n, 16), nick_color(n)));
    }
    spans.push(dim(match nicks.len() {
        0 => return,
        1 => " is typing".to_string(),
        2 | 3 => " are typing".to_string(),
        n => format!(" and {} more are typing", n - 3),
    }));
    f.render_widget(Line::from(spans), area);
}

// The emoji of the reply bar. A click reacts in place of a reply.
const PICKS: [&str; 5] = ["👍", "❤️", "😂", "🎉", "👀"];

// The message that you reply to, above the input.
pub(super) fn draw_reply(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(r) = &app.reply else { return };
    let end = " Esc × ";
    let end_w = end.width() as u16;
    let mut spans = vec![
        dim(" ↳ reply to "),
        bold(r.nick.clone(), nick_color(&r.nick)),
        Span::raw("  "),
    ];
    let picks_w = if area.width < 60 {
        0
    } else {
        4 * PICKS.len() as u16
    };
    let room =
        (area.width as usize).saturating_sub(width_of(&spans) + end.width() + picks_w as usize + 1);
    spans.push(fg(fit_left(&r.text, room), t().soft));
    let row = Paragraph::new(Line::from(spans)).style(Style::new().bg(t().surface));
    f.render_widget(Clear, area);
    f.render_widget(row, area);
    let x = Rect {
        x: area.right().saturating_sub(end_w),
        width: end_w.min(area.width),
        ..area
    };
    f.render_widget(dim(end), x);
    let (id, nick) = (r.id.clone(), r.nick.clone());
    let picks = PICKS.iter().take(picks_w as usize / 4);
    for (i, e) in (0..).zip(picks) {
        let at = Rect::new(x.x - picks_w + 4 * i, area.y, 4, area.height);
        f.render_widget(format!(" {e} "), at);
        app.hits
            .push((at, Target::React(id.clone(), nick.clone(), e.to_string())));
    }
    app.closers.push((x, "reply".into()));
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
        bold(crate::icons::talk().to_string(), color)
    } else if app.ui.input_chip {
        chip(name, t().bg, color)
    } else {
        bold(name.to_string(), color)
    };
    (p, bold(" › ", t().accent2))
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
        if c == '\n' {
            (start, bytes, last_space) = (ci + 1, bi + 1, None);
            continue;
        }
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

// A row of the input: the part that starts on it, and its text.
pub(super) type InputRow = (Option<usize>, String);

// The input in rows of w cells: each part of a split message starts on a new row. Returns the
// rows, and the row and the column of the cursor.
pub(super) fn input_rows(app: &App, w: usize) -> (Vec<InputRow>, (usize, usize)) {
    let (chan, me) = app.buffer().map_or(("", ""), |b| (b.name(), b.me.as_str()));
    let splits = split_points(&app.input, chan, me);
    let w = w.max(4);
    let mut rows: Vec<InputRow> = vec![(None, String::new())];
    let mut col = 0;
    let mut cur = (0, 0);
    let mut part = 0;
    let (mut i, mut byte) = (0, 0);
    let secret = app.secret_from().unwrap_or(usize::MAX);
    for (g, cw) in graphemes(&app.input) {
        let next = i + g.chars().count();
        let hide = byte >= secret && g != "\n";
        byte += g.len();
        let (g, cw) = if hide { ("*", 1) } else { (g, cw) };
        if g == "\n" {
            if app.cursor == i {
                cur = (rows.len() - 1, col);
            }
            rows.push((None, String::new()));
            (i, col) = (next, 0);
            continue;
        }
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
    let prompt_w = prompt.width() + sep.width();
    let avail = (area.width as usize).saturating_sub(prompt_w + 4);
    let (rows, (cursor_row, cursor_col)) = input_rows(app, avail);
    let parts = rows.iter().filter(|r| r.0.is_some()).count() + 1;
    let height = area.height as usize;
    let top = (cursor_row + 1).saturating_sub(height);
    let mut lines: Vec<Line> = Vec::new();
    let mut part = 0;
    for (i, (start, text)) in rows.into_iter().enumerate().take(top + height) {
        part = start.unwrap_or(part);
        let mut spans = if i == 0 {
            vec![prompt.clone(), sep.clone()]
        } else if start.is_some() {
            let pad = " ".repeat(prompt_w.saturating_sub(2));
            vec![Span::raw(pad), fg("✂ ", t().accent2)]
        } else {
            vec![Span::raw(" ".repeat(prompt_w))]
        };
        // The parts of a split message take turns in two tones.
        let color = if part % 2 == 0 {
            t().bright
        } else {
            theme::mix(t().accent2, t().bright, 0.55)
        };
        spans.push(fg(text, color));
        lines.push(Line::from(spans));
    }
    lines.drain(..top);
    if app.input.is_empty() {
        let hint = match app.buffer() {
            Some(b) if b.kind == "list" => {
                "click a channel to join, type a filter, or s:users to sort".into()
            }
            b => format!(
                "message {} {}",
                b.map_or("tjattui", |b| b.name()),
                t().glyph
            ),
        };
        let hint = dim(hint).italic();
        lines = vec![Line::from(vec![prompt, sep, hint])];
    }
    // With line breaks it goes out as one message.
    if parts > 1
        && !app.input.contains('\n')
        && let Some(last) = lines.last_mut()
    {
        let label = format!("{parts} messages");
        let used = last.width() + label.width() + 6;
        let pad = (area.width as usize).saturating_sub(used);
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
    let hit = Rect {
        width: (prompt_w as u16 + 2).min(area.width),
        height: 1,
        ..area
    };
    app.hits.push((hit, Target::Switcher));
    // Round ends on each row of the field.
    let (l, r) = caps();
    let buf = f.buffer_mut();
    for y in area.top()..area.bottom() {
        buf[(area.x, y)].set_symbol(l).set_bg(t().overlay);
        buf[(area.right() - 1, y)].set_symbol(r).set_bg(t().overlay);
    }
    f.set_cursor_position((
        area.x + 2 + (prompt_w + cursor_col) as u16,
        area.y + (cursor_row - top) as u16,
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
    right.push(fg(format!("{} {}", t().glyph, t().name), t().accent2));
    right.push(dim(concat!("  tjattui ", env!("CARGO_PKG_VERSION"))));
    let right = Line::from(right).right_aligned();
    let mut room = (area.width as usize).saturating_sub(right.width());
    let mut spans = Vec::new();
    for (k, label) in keys {
        let key = chip(*k, t().accent, t().overlay);
        let label = dim(format!(" {label}  "));
        room = room.saturating_sub(key.width() + label.width());
        if room == 0 {
            break;
        }
        spans.extend([key, label]);
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
    f.render_widget(Paragraph::new(right), area);
}
