use super::*;
use std::borrow::Cow;

pub(super) fn draw_chat(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(b) = app.buffer() else {
        let hint = if !app.state.buffers.is_empty() && app.shown().next().is_none() {
            "All buffers are hidden. Press F1 to show them."
        } else {
            ""
        };
        let p = Paragraph::new(fg(hint, t().warning));
        f.render_widget(p.block(panel(title("chat"))), area);
        return;
    };
    // The chat is a box with the name of the buffer and its numbers, also in minimal mode.
    let glyph = if b.kind == "private" { "@" } else { "" };
    let len = b.lines.len();
    let name = Line::from(vec![
        bold(format!(" {glyph}{} ", b.name()), t().bright),
        dim(format!("{} members · {len} lines ", b.nicks.len())),
    ]);
    // A click on the name of the buffer in the title opens the switcher.
    let title_hit = Rect {
        x: area.x + 1,
        width: (b.name().width() as u16 + 3).min(area.width.saturating_sub(2)),
        height: 1,
        ..area
    };
    let inner = framed(f, area, name);
    let playing = app.player.as_ref().filter(|_| !app.video_full);
    let flash = app.flash.as_ref();
    let flash = flash.filter(|(_, _, at)| at.elapsed().as_secs() < 4);
    let chat = chat_rows(
        b,
        inner.width as usize,
        inner.height as usize,
        app.scroll,
        &app.ui,
        &app.previews,
        ChatOpts {
            playing: playing.map(|p| (p.url.as_str(), p.paused)),
            marker: app.marker,
            jump: app.jump.as_ref().map(|(t, m)| (*t, m.as_str())),
            flash: flash.map(|(t, m, _)| (*t, m.as_str())),
            pulse: app.pulse(),
            shine: app.pulsing(),
            anchor: app.anchor,
            reply: app.reply.as_ref().map(|r| (r.time, r.text.as_str())),
        },
    );
    app.jump = None;
    app.mention_shown = chat.mention;
    app.hits.push((title_hit, Target::Switcher));
    if std::mem::take(&mut app.fx_new_line) && chat.scroll == 0 && app.ui.effects {
        let n = (chat.newest as u16).min(inner.height);
        let r = Rect {
            y: inner.bottom() - n,
            height: n,
            ..inner
        };
        let effect = fx::fade_from_fg(t().bg, (600, Interpolation::QuadOut));
        app.fx.add_effect(on_text(effect, r));
    }
    f.render_widget(Paragraph::new(chat.rows), inner);
    if chat.scroll > 0 {
        scrollbar(f, area, len, chat.below);
    }
    draw_slots(f, app, inner, chat.slots);
    for (row, col, w, target) in chat.reacts {
        app.hits.push((cells(inner, row, col, w), target));
    }
    for (row, time, text) in chat.jumps {
        app.hits
            .push((row_of(inner, row), Target::Jump(time, text)));
    }
    for (row, l) in chat.links {
        let r = cells(inner, row, l.col, l.width);
        if l.start {
            app.spots.push((r.x, r.y, Target::Url(l.url.clone())));
        }
        app.hits.push((r, Target::Url(l.url)));
    }
    for (row, col, w, nick) in chat.nicks {
        app.nick_hits.push((cells(inner, row, col, w), nick));
    }
    app.jump_rect = (chat.scroll > 0).then(|| newest_button(f, inner, chat.scroll));
    // After a reconnect the lines come later, so the place in the chat waits for them.
    if len > 0 {
        app.scroll = chat.scroll;
        app.anchor = chat.anchor;
    }
    app.chat_height = inner.height as usize;
    app.chat_rect = inner;
    app.chat_lines = chat.numbers;
    app.visible_urls = chat.urls;
    if app.ui.style != MsgStyle::Slack && inner.width > 0 {
        nick_edge(f, app, inner);
    }
}

// The cells of a part of a row, cut at the right edge.
fn cells(area: Rect, row: usize, col: usize, w: usize) -> Rect {
    let col = (col as u16).min(area.width);
    Rect {
        x: area.x + col,
        width: (w as u16).min(area.width - col),
        ..row_of(area, row)
    }
}

// On the right edge of the chat, only while it is scrolled back.
fn scrollbar(f: &mut Frame, area: Rect, len: usize, below: usize) {
    let r = Rect {
        y: area.y + 1,
        height: area.height.saturating_sub(2),
        ..area
    };
    let mut state = ScrollbarState::new(len)
        .viewport_content_length(r.height as usize)
        .position(len.saturating_sub(below + 1));
    let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .begin_symbol(None)
        .end_symbol(None)
        .track_symbol(Some("│"))
        .thumb_symbol("┃")
        .track_style(Style::new().fg(t().line))
        .thumb_style(Style::new().fg(t().accent));
    f.render_stateful_widget(bar, r, &mut state);
}

// The images and the video of the chat.
fn draw_slots(f: &mut Frame, app: &mut App, inner: Rect, slots: Vec<Slot>) {
    let x = (lead_w(&app.ui) + 2) as u16;
    for (row, url, rows, cols, small, cut) in slots {
        let widget = match cut {
            Some(clip_top) => StatefulImage::default().resize(Resize::Crop(Some(CropOptions {
                clip_top,
                clip_left: false,
            }))),
            None => StatefulImage::default(),
        };
        let slot = Rect {
            x: inner.x + x,
            y: inner.y + row as u16,
            width: inner.width.saturating_sub(x).min(cols),
            height: rows as u16,
        };
        let player = app.player.as_mut();
        let frame = player
            .filter(|p| p.url == url && !app.video_full)
            .and_then(|p| p.frame.as_mut());
        let thumb = app.previews.get_mut(&url).and_then(Preview::thumb_mut);
        let proto = frame.or_else(|| {
            thumb.map(|th| match th.mini.as_mut() {
                Some(m) if small => &mut m.proto,
                _ => &mut th.proto,
            })
        });
        if let Some(proto) = proto {
            f.render_stateful_widget(widget, slot, proto);
            DRAWN.with_borrow_mut(|d| d.push(slot));
        }
        app.hits.push((slot, Target::Url(url.clone())));
        // The label goes on the bar before the image, so it does not cover the image.
        app.spots.push((slot.x - 2, slot.y, Target::Url(url)));
    }
}

fn newest_button(f: &mut Frame, inner: Rect, scroll: usize) -> Rect {
    let label = format!("↓ newest · {scroll} rows up");
    let w = label.width() as u16 + 2;
    let r = Rect {
        x: inner.right().saturating_sub(w),
        y: inner.bottom().saturating_sub(1),
        width: w.min(inner.width),
        height: 1,
    };
    f.render_widget(Line::from(chip(label, t().bg, t().accent2)), r);
    r
}

// The edge after the nick column can be dragged, in the classic and rail styles.
fn nick_edge(f: &mut Frame, app: &mut App, inner: Rect) {
    let x = inner.x + lead_w(&app.ui) as u16 - 1;
    if app.drag == Some(Drag::Gutter) && x < inner.right() {
        let buf = f.buffer_mut();
        for y in inner.top()..inner.bottom() {
            buf[(x, y)].set_symbol("┊").set_fg(t().accent);
        }
    }
    let edge = Rect {
        x,
        width: 1,
        ..inner
    };
    app.edges.push((edge, Drag::Gutter));
}

// The row, the URL, the rows, the columns, true for the small copy, and Some(clip the top) when
// only a part shows.
type Slot = (usize, String, usize, u16, bool, Option<bool>);

#[derive(Default)]
pub struct Chat {
    pub rows: Vec<Line<'static>>,
    // A mention is on the screen.
    pub mention: bool,
    pub scroll: usize,
    pub anchor: Option<Anchor>,
    pub slots: Vec<Slot>,
    // The URLs of the lines that are on the screen.
    pub urls: Vec<String>,
    // The screen row and the cells of each part of a link.
    pub links: Vec<(usize, Link)>,
    // The screen row, the column, the width and the name of each nick cell.
    pub nicks: Vec<(usize, usize, usize, String)>,
    // The lines of the buffer below the screen, for the scrollbar.
    pub below: usize,
    // The screen row, the column, the width and the input text of each reaction chip.
    pub reacts: Vec<(usize, usize, usize, Target)>,
    // The rows of the newest line, at the bottom.
    pub newest: usize,
    // The number of the line on each screen row, as Anchor::line.
    pub numbers: Vec<Option<i64>>,
    // The screen row of each quote, and the time and the text of its message.
    pub jumps: Vec<(usize, i64, String)>,
}

// The cells before the text of a message, where the previews line up.
pub(super) fn lead_w(ui: &UiConfig) -> usize {
    let n = nick_w(ui);
    match ui.style {
        MsgStyle::Slack => AVATAR_W,
        MsgStyle::Rail => n,
        MsgStyle::Classic if ui.timestamps => 6 + n + 1,
        MsgStyle::Classic => n + 1,
    }
}

// The cells of the nick column of the classic and rail styles ([ui] nick_width).
// The width with the sidebar on screen, or the full width without it.
pub(super) fn nick_w(ui: &UiConfig) -> usize {
    let w = if SIDE.get() {
        ui.nick_width
    } else {
        ui.nick_width_full
    };
    (w as usize).clamp(3, 20)
}

#[derive(Default, Clone, Copy)]
pub struct ChatOpts<'a> {
    // The URL of the video that plays in its slot, and true when it is paused.
    pub playing: Option<(&'a str, bool)>,
    // The time of the last line that was read: a "new messages" rule goes above the lines after it.
    pub marker: Option<i64>,
    // A line, by its time and text, to put in the middle of the chat.
    pub jump: Option<(i64, &'a str)>,
    // A line to light up, a hit of the search.
    pub flash: Option<(i64, &'a str)>,
    // From 0 to 1 and back: the glow of the mention bubbles.
    pub pulse: f32,
    // The 6 s after a new mention: a shine sweeps over its text.
    pub shine: bool,
    // Where the last draw was scrolled to.
    pub anchor: Option<Anchor>,
    // The message that you write a reply to.
    pub reply: Option<(i64, &'a str)>,
}

// The message at the bottom of a chat that is scrolled back. The next draw puts it at the same
// place, also when rows below it came, went or changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    // The number of the line since the start (Buffer::pushed), as old lines are dropped.
    line: i64,
    time: i64,
    // The rows from the top of the message to the bottom of the view.
    rows: usize,
    scroll: usize,
}

impl Anchor {
    // The numbers of the lines start again after a reconnect, the times stay.
    pub fn renumber(&mut self, b: &Buffer) {
        let first = b.pushed as i64 - b.lines.len() as i64;
        let at = b.lines.iter().rposition(|l| l.time <= self.time);
        self.line = first + at.unwrap_or(0) as i64;
    }
}

pub fn chat_rows(
    b: &Buffer,
    width: usize,
    height: usize,
    scroll: usize,
    ui: &UiConfig,
    previews: &Cache,
    opts: ChatOpts,
) -> Chat {
    GLOW.set(opts.pulse);
    let jump = opts.jump;
    // The target can be hidden, as a join or a reaction. Then the line before it is the target.
    let passed = |l: &model::Line| jump.is_some_and(|(time, _)| l.time < time);
    // The rows of the jump target, from the bottom, once the loop has passed it.
    let mut target: Option<(usize, usize)> = None;
    let enough = |n: usize, target: Option<(usize, usize)>, scroll: usize| match (jump, target) {
        (Some(_), None) => false,
        (_, Some((s, e))) => n > (s + e) / 2 + height / 2,
        _ => n >= height + scroll,
    };
    // The number of a line since the start, from its index.
    let number = |i: usize| b.pushed as i64 - b.lines.len() as i64 + i as i64;
    let mut scroll = scroll;
    let mut anchor = opts.anchor.filter(|_| scroll > 0);
    let (reacts, hidden) = crate::react::reactions(b);
    let mut iter = b
        .lines
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, l)| ui.joins_parts || l.kind != Kind::Event)
        .filter(|(i, _)| !hidden.contains(i))
        .peekable();
    // From the bottom of the chat: its rows, then the first row, the end and the index of each
    // line.
    let mut rows: Vec<Row> = Vec::new();
    let mut spans: Vec<(usize, usize, usize)> = Vec::new();
    // Lines that a run of events gave back, because the run was too short to fold.
    let mut pending: std::collections::VecDeque<(usize, &model::Line)> = Default::default();
    while let Some((i, l)) = pending.pop_front().or_else(|| iter.next()) {
        let start = rows.len();
        let mut run = vec![(i, l)];
        if l.kind == Kind::Event && pending.is_empty() {
            while let Some(o) =
                iter.next_if(|(_, o)| o.kind == Kind::Event && day(o.time) == day(l.time))
            {
                run.push(o);
            }
            if run.len() < 3 {
                pending.extend(run.drain(1..));
            }
        }
        let older = pending.front().or_else(|| iter.peek()).map(|(_, o)| *o);
        let fold = run.len() > 1;
        if fold {
            rows.push(fold_row(&run, gutter(ui)));
        } else {
            let mut message = message_rows(b, l, older, width, ui, previews, opts);
            if let Some(chips) = reacts.get(&i) {
                message.push(react_row(chips, l, gutter(ui)));
            }
            rows.extend(message.into_iter().rev());
        }
        spans.push((start, rows.len(), i));
        // The user can scroll between two draws, so that difference is added.
        if let Some(a) = anchor.take_if(|a| l.kind != Kind::Event && number(i) <= a.line) {
            scroll = (rows.len() + scroll).saturating_sub(a.rows + a.scroll);
        }
        if run.iter().any(|(_, o)| is_line(o, jump))
            || (target.is_none() && run.iter().any(|(_, o)| passed(o)))
        {
            target = Some((start, rows.len()));
        }
        // A little air: an empty row under a day rule and where the speaker changes.
        let new_day = older.is_some_and(|o| day(o.time) != day(l.time));
        if !fold && (new_day || older.is_some_and(|o| airy(o, l, ui.air))) {
            rows.push(Row::default());
        }
        if let Some(m) = opts.marker
            && l.time > m
            && older.is_none_or(|o| o.time <= m)
        {
            rows.push(new_rule(width));
        }
        if new_day {
            rows.push(day_rule(b, l.time, width));
        }
        if anchor.is_none() && enough(rows.len(), target, scroll) {
            break;
        }
    }
    let scroll = match target {
        Some((s, e)) => ((s + e) / 2).saturating_sub(height / 2),
        None => scroll,
    };
    let scroll = scroll.min(rows.len().saturating_sub(height));
    let seen = |&&(start, end, _): &&(usize, usize, usize)| start < scroll + height && end > scroll;
    let on_screen = || spans.iter().filter(seen).map(|&(_, _, i)| &b.lines[i]);
    let mut chat = Chat {
        mention: on_screen().any(|l| l.highlight),
        scroll,
        // Events fold and unfold, so a message is the anchor.
        anchor: spans
            .iter()
            .find(|&&(_, end, i)| end > scroll && b.lines[i].kind != Kind::Event)
            .map(|&(_, end, i)| Anchor {
                line: number(i),
                time: b.lines[i].time,
                rows: end - scroll,
                scroll,
            }),
        slots: visible_slots(&rows, height, scroll),
        urls: on_screen()
            .flat_map(|l| l.links())
            .map(String::from)
            .collect(),
        below: spans.iter().filter(|&&(_, end, _)| end <= scroll).count(),
        newest: spans.first().map_or(0, |&(s, e, _)| e - s),
        numbers: vec![None; height],
        ..Chat::default()
    };
    for &(start, end, i) in &spans {
        for r in start.max(scroll)..end.min(scroll + height) {
            chat.numbers[scroll + height - 1 - r] = Some(number(i));
        }
    }
    let mut view: Vec<Row> = rows.into_iter().skip(scroll).take(height).collect();
    view.resize(height, Row::default());
    for (i, row) in view.into_iter().rev().enumerate() {
        chat.nicks
            .extend(row.nick.map(|(c, w, nick)| (i, c, w, nick)));
        chat.jumps
            .extend(row.jump.map(|(time, text)| (i, time, text)));
        chat.reacts
            .extend(row.reacts.into_iter().map(|(c, w, s)| (i, c, w, s)));
        chat.links.extend(row.links.into_iter().map(|l| (i, l)));
        chat.rows.push(row.line);
    }
    chat
}

fn is_line(l: &model::Line, which: Option<(i64, &str)>) -> bool {
    which.is_some_and(|(time, text)| l.time == time && l.message == text)
}

// An empty row goes between two speakers, by [ui] air.
fn airy(older: &model::Line, l: &model::Line, air: Air) -> bool {
    let turn = || match (older.nick.as_ref(), l.nick.as_ref()) {
        (Some(a), Some(b)) => older.talk() && l.talk() && a.to_lowercase() != b.to_lowercase(),
        _ => false,
    };
    match air {
        Air::Off => false,
        Air::Pause => l.time - older.time >= 180 && turn(),
        Air::Speaker => turn(),
    }
}

// The cells before the rows that belong to a message, as its previews and its quote.
fn gutter(ui: &UiConfig) -> Vec<Span<'static>> {
    match ui.style {
        MsgStyle::Rail => vec![Span::raw(" ".repeat(nick_w(ui) - 1)), fg(RAIL, t().line)],
        _ => vec![Span::raw(" ".repeat(lead_w(ui)))],
    }
}

// The rows of a message, top to bottom: the quote of a reply, the text and the previews.
fn message_rows(
    b: &Buffer,
    l: &model::Line,
    older: Option<&model::Line>,
    width: usize,
    ui: &UiConfig,
    previews: &Cache,
    opts: ChatOpts,
) -> Vec<Row> {
    let mut v = Cow::Borrowed(l);
    if ui.hide_image_urls
        && let Some(short) = without_images(&v, previews)
    {
        v = Cow::Owned(short);
    }
    // A mention drops your nick at its start: "me: hi" shows "hi".
    if v.highlight
        && let Some(short) = without_me(&v, &b.me)
    {
        v = Cow::Owned(short);
    }
    // The quote above a reply names the nick, so the text does not have to.
    let parent = l.reply.as_deref().map(|id| b.by_id(id));
    if let Some(nick) = parent.flatten().and_then(|p| p.nick.as_deref())
        && let Some(short) = without_me(&v, nick)
    {
        v = Cow::Owned(short);
    }
    let times = ui.timestamps;
    let body = match ui.style {
        MsgStyle::Slack => slack_rows(&v, older, width, times, opts.pulse, opts.shine),
        MsgStyle::Rail => rail_rows(&v, older, width, times, nick_w(ui) - 1),
        MsgStyle::Classic => line_rows(&v, older, width, times, nick_w(ui)),
    };
    let lit = is_line(l, opts.flash) || is_line(l, opts.reply);
    let bg = lit.then_some(t().mention);
    let quote = parent.map(|p| quote_row(p, width, gutter(ui)));
    let time_cols = match ui.style {
        MsgStyle::Rail => time_w(times),
        _ => 0,
    };
    let w = width.saturating_sub(lead_w(ui) + time_cols);
    quote
        .into_iter()
        .chain(body.into_iter().map(|r| r.on(bg)))
        .chain(preview_rows(l, &gutter(ui), w, previews, opts.playing))
        .collect()
}

// The image slots on the screen. One at the top or the bottom edge shows its visible part. rows
// is from the bottom: the first row of a slot is rows[j], its last row rows[j - n + 1].
fn visible_slots(rows: &[Row], height: usize, scroll: usize) -> Vec<Slot> {
    let shown = rows.len().saturating_sub(scroll).min(height);
    let mut slots = Vec::new();
    if shown == 0 {
        return slots;
    }
    let top = scroll + shown - 1;
    for (j, r) in rows.iter().enumerate().skip(scroll) {
        let Some((url, n, cols, small)) = r.image.clone() else {
            continue;
        };
        let low = (j + 1).saturating_sub(n);
        let (a, b) = (j.min(top), low.max(scroll));
        if a < b {
            continue;
        }
        let cut = if j > top {
            Some(true)
        } else if low < scroll {
            Some(false)
        } else {
            None
        };
        slots.push((height - shown + top - a, url, a - b + 1, cols, small, cut));
    }
    slots.sort_by_key(|s| s.0);
    slots
}

// A run of joins, parts and other events in one dim row, as the folded lines of tjatt.
pub(super) fn fold_row(run: &[(usize, &model::Line)], mut spans: Vec<Span<'static>>) -> Row {
    let (mut joined, mut left, mut other) = (0, 0, 0);
    let mut names: Vec<&str> = Vec::new();
    // The run is newest first. The names go in the order of time.
    for (_, l) in run.iter().rev() {
        match l.prefix.trim() {
            "-->" => joined += 1,
            "<--" => left += 1,
            _ => other += 1,
        }
        // WeeChat writes a mode as "Mode #chan [+o kim] by ann".
        let mode = l.message.strip_prefix("Mode ").and_then(|m| {
            let (_, m) = m.split_once('[')?;
            Some(m.split_once(']')?.0)
        });
        if let Some(n) = mode.or_else(|| l.message.split_whitespace().next())
            && !names.contains(&n)
        {
            names.push(n);
        }
    }
    let counts = [(joined, "joined"), (left, "left"), (other, "more")];
    let counts = counts.iter().filter(|(n, _)| *n > 0);
    let counts: Vec<String> = counts.map(|(n, what)| format!("{n} {what}")).collect();
    let mut who = names[..names.len().min(4)].join(", ");
    if names.len() > 4 {
        who.push_str(&format!(" +{}", names.len() - 4));
    }
    spans.push(fg("⇄ ", t().accent2));
    spans.push(dim(format!("{}: {who}", counts.join(", "))).italic());
    Row::new(Line::from(spans))
}

// The reactions of a line as chips: the emoji and the count, in the accent when one is yours. A
// click sends the same reaction, or takes yours back.
pub(super) fn react_row(
    chips: &[crate::react::Reaction],
    parent: &model::Line,
    mut spans: Vec<Span<'static>>,
) -> Row {
    let mut col = width_of(&spans);
    let mut hits = Vec::new();
    for r in chips {
        let bg = if r.mine {
            theme::mix(t().accent, t().bg, 0.3)
        } else {
            t().overlay
        };
        let c = chip(format!("{} {}", r.emoji, r.nicks.len()), t().bright, bg);
        let w = c.width();
        let to = Target::React(parent.id.clone(), nick_of(parent), r.emoji.clone());
        hits.push((col, w, to));
        spans.push(c);
        spans.push(Span::raw(" "));
        col += w + 1;
    }
    Row {
        reacts: hits,
        ..Row::new(Line::from(spans))
    }
}

// The rule above the first line that came after the last visit, as in Slack.
pub(super) fn new_rule(width: usize) -> Row {
    let label = " new messages ";
    let left = width.saturating_sub(label.width() + 2);
    Row::new(Line::from(vec![
        fg("─".repeat(left), t().error),
        bold(label, t().error),
        fg("──", t().error),
    ]))
}

// The line without "<me>:" at its start, or None when it has no such start.
pub(super) fn without_me(l: &model::Line, me: &str) -> Option<model::Line> {
    let rest = model::strip_me(&l.message, me);
    if rest.len() == l.message.len() {
        return None;
    }
    let cut = l.message.len() - rest.len();
    Some(model::Line {
        message: rest.to_string(),
        urls: crate::proto::find_urls(rest),
        paint: l
            .paint
            .iter()
            .filter(|(r, _)| r.start >= cut)
            .map(|(r, p)| (r.start - cut..r.end - cut, *p))
            .collect(),
        ..l.clone()
    })
}

// The line without the links that have an image preview, or None when it has none.
pub(super) fn without_images(l: &model::Line, previews: &Cache) -> Option<model::Line> {
    let hide: Vec<&Range<usize>> = l
        .urls
        .iter()
        .filter(|r| {
            matches!(
                previews.get(&l.message[(*r).clone()]),
                Some(Preview::Image(_))
            )
        })
        .collect();
    if hide.is_empty() {
        return None;
    }
    let mut msg = String::new();
    let mut at = 0;
    for r in hide {
        msg.push_str(&l.message[at..r.start]);
        at = r.end;
    }
    msg.push_str(&l.message[at..]);
    let rows = msg.split('\n');
    let rows = rows.map(|r| r.split_whitespace().collect::<Vec<_>>().join(" "));
    let message = rows.collect::<Vec<_>>().join("\n").trim().to_string();
    Some(model::Line {
        urls: crate::proto::find_urls(&message),
        message,
        paint: Vec::new(),
        ..l.clone()
    })
}

// The message that a reply answers, in one quiet row above the reply.
pub(super) fn quote_row(
    parent: Option<&model::Line>,
    width: usize,
    mut spans: Vec<Span<'static>>,
) -> Row {
    spans.push(fg("╭ ", t().line));
    let Some(p) = parent else {
        spans.push(dim("an older message").italic());
        return Row::new(Line::from(spans));
    };
    let nick = nick_of(p);
    spans.push(fg(format!("{nick} "), nick_color(&nick)));
    let room = width.saturating_sub(width_of(&spans));
    spans.push(dim(fit_left(&p.message, room)));
    Row {
        jump: Some((p.time, p.message.clone())),
        ..Row::new(Line::from(spans))
    }
}

// The card and image rows under a line, as a compact Slack unfurl: the small copy of the image
// at the left, then the site and the facts, the title and one more row. A video file has its
// poster and player under the card. lead is the gutter before them. An image slot is marked on
// its first row, two cells after the lead.
pub(super) fn preview_rows(
    l: &model::Line,
    lead: &[Span<'static>],
    w: usize,
    previews: &Cache,
    playing: Option<(&str, bool)>,
) -> Vec<Row> {
    let cw = w.clamp(8, 84);
    // The bar of a card has the color of the nick that posted it.
    let bar = fg("▎ ", l.nick.as_deref().map_or(t().accent2, nick_color));
    let slot = |url: &str, rows: usize, cols: u16| {
        let row = Row::new(Line::from([lead, std::slice::from_ref(&bar)].concat()));
        let mut out = vec![row; rows.max(1)];
        out[0].image = Some((url.to_string(), rows, cols, false));
        out
    };
    let mut out = Vec::new();
    for url in l.links() {
        match previews.get(url) {
            Some(p @ Preview::Card(cv)) => {
                let small = p.mini().filter(|_| cv.rows == 0);
                let gap = small.map_or(0, |m| m.cols as usize + 1);
                let mut text = card_text(&cv.card, url, cw.saturating_sub(3 + gap), playing);
                text.resize(text.len().max(small.map_or(0, |m| m.rows)), Vec::new());
                let first = out.len();
                for part in text {
                    let mut spans = vec![bar.clone(), Span::raw(" ".repeat(gap))];
                    spans.extend(part);
                    let pad = cw.saturating_sub(width_of(&spans));
                    spans.push(Span::raw(" ".repeat(pad)));
                    let card = spans.into_iter().map(|s| s.bg(t().card));
                    out.push(Row::new(lead.iter().cloned().chain(card).collect()));
                }
                if let Some(m) = small {
                    out[first].image = Some((url.to_string(), m.rows, m.cols, true));
                }
                if cv.rows > 0 {
                    let cols = cv.thumb.as_ref().map_or(VIDEO_COLS, |t| t.cols);
                    out.extend(slot(url, cv.rows, cols));
                }
            }
            Some(Preview::Image(th)) => out.extend(slot(url, th.rows, th.cols)),
            _ => {}
        }
    }
    out
}

// The text of a card: the site and the facts, the title, then what a video does or some text.
fn card_text(
    c: &Card,
    url: &str,
    w: usize,
    playing: Option<(&str, bool)>,
) -> Vec<Vec<Span<'static>>> {
    let site = fit_left(&c.site, (w / 2).saturating_sub(2));
    let room = w.saturating_sub(site.width());
    let mut head = vec![
        fg(format!("{} ", crate::icons::site(url, c.video)), t().accent),
        bold(site, t().accent2),
    ];
    let facts = card_meta(c);
    if !facts.is_empty() {
        let facts = format!("  {}", facts.join(" · "));
        head.push(dim(fit_left(&facts, room)));
    }
    let mut text = vec![head, vec![bold(fit_left(&c.title, w), t().bright)]];
    if c.video {
        let state = match playing.filter(|(u, _)| *u == url) {
            Some((_, true)) => "❚❚ paused · M-p play · M-v full · Esc stop",
            Some((_, false)) => "▶ playing · M-p pause · M-v full · Esc stop",
            None if preview::is_video_site(url) => "▶ open in mpv",
            None => "▶ play here · M-v full screen",
        };
        text.push(vec![bold(fit_left(state, w), t().accent)]);
    } else if !c.text.is_empty() {
        text.push(vec![fg(fit_left(&c.text, w), t().soft)]);
    }
    text
}

pub(super) fn clock(time: i64) -> String {
    model::local(time).map_or_else(|| "--:--".to_string(), |t| t.format("%H:%M").to_string())
}

pub(super) fn day(time: i64) -> Option<chrono::NaiveDate> {
    model::local(time).map(|t| t.date_naive())
}

// A rule with the date in the middle, between the lines of two days.
// It has the messages and people of the day, as a short daily update.
pub(super) fn day_rule(b: &Buffer, time: i64, width: usize) -> Row {
    let date = model::local(time).map_or_else(String::new, |t| t.format("%A %-d %B").to_string());
    let d = day(time);
    let talk = b.lines.iter().filter(|l| l.talk() && day(l.time) == d);
    let nicks: Vec<&str> = talk.filter_map(|l| l.nick.as_deref()).collect();
    let msgs = nicks.len();
    let people = nicks.into_iter().collect::<HashSet<_>>().len();
    let g = t().glyph;
    let label = format!(" {g} {date} · {msgs} messages · {people} people {g} ");
    let left = width.saturating_sub(label.width()) / 2;
    let right = width.saturating_sub(label.width() + left);
    Row::new(Line::from(vec![
        fg("─".repeat(left), t().line),
        bold(label, t().accent2),
        fg("─".repeat(right), t().line),
    ]))
}
