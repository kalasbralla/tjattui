use super::*;

pub(super) fn draw_chat(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(b) = app.buffer() else {
        let hint = if !app.state.buffers.is_empty() && app.shown().next().is_none() {
            "All buffers are hidden. Press F1 to show them."
        } else {
            ""
        };
        let p = Paragraph::new(Span::styled(hint, Style::new().fg(t().warning)));
        f.render_widget(p.block(panel(title("chat"))), area);
        return;
    };
    // The chat is a box with the name of the buffer and its numbers, also in minimal mode.
    let glyph = if b.kind == "private" { "@" } else { "" };
    let block = panel(Line::from(vec![
        Span::styled(
            format!(" {glyph}{} ", b.name()),
            Style::new().fg(t().bright).bold(),
        ),
        Span::styled(
            format!("{} members · {} lines ", b.nicks.len(), b.lines.len()),
            Style::new().fg(t().dim),
        ),
    ]));
    let inner = block.inner(area);
    let playing = app
        .player
        .as_ref()
        .filter(|_| !app.video_full)
        .map(|p| (p.url.clone(), p.paused));
    let flash = app
        .flash
        .as_ref()
        .filter(|(_, _, at)| at.elapsed().as_secs() < 4)
        .map(|(t, m, _)| (*t, m.as_str()));
    let chat = chat_rows(
        b,
        inner.width as usize,
        inner.height as usize,
        app.scroll,
        &app.ui,
        &app.previews,
        ChatOpts {
            playing: playing.as_ref().map(|(u, p)| (u.as_str(), *p)),
            marker: app.marker,
            jump: app.jump.as_ref().map(|(t, m)| (*t, m.as_str())),
            flash,
            pulse: app.pulse(),
            shine: app.pulsing(),
            anchor: app.anchor,
            reply: app.reply.as_ref().map(|r| (r.time, r.text.as_str())),
        },
    );
    let len = b.lines.len();
    // A click on the name of the buffer in the title opens the switcher.
    let title_w = (b.name().width() + 3) as u16;
    app.mention_shown = chat.mention;
    app.hits.push((
        Rect {
            x: area.x + 1,
            width: title_w.min(area.width.saturating_sub(2)),
            height: 1,
            ..area
        },
        Target::Switcher,
    ));
    app.jump = None;
    if std::mem::take(&mut app.fx_new_line) && chat.scroll == 0 && app.ui.effects {
        let n = (chat.newest as u16).min(inner.height);
        let r = Rect {
            y: inner.bottom() - n,
            height: n,
            ..inner
        };
        app.fx
            .add_effect(fx::fade_from_fg(t().bg, (600, Interpolation::QuadOut)).with_area(r));
    }
    f.render_widget(Paragraph::new(chat.rows).block(block), area);
    // A scrollbar on the right edge, only while the chat is scrolled back.
    if chat.scroll > 0 {
        let mut state = ScrollbarState::new(len)
            .viewport_content_length(inner.height as usize)
            .position(len.saturating_sub(chat.below + 1));
        let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .thumb_symbol("┃")
            .track_style(Style::new().fg(t().line))
            .thumb_style(Style::new().fg(t().accent));
        let r = Rect {
            y: area.y + 1,
            height: area.height.saturating_sub(2),
            ..area
        };
        f.render_stateful_widget(bar, r, &mut state);
    }
    let x = (lead_w(&app.ui) + 2) as u16;
    for (row, url, rows, cols, small, cut) in chat.slots {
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
        let frame = app
            .player
            .as_mut()
            .filter(|p| p.url == url && !app.video_full)
            .and_then(|p| p.frame.as_mut());
        let thumb = app.previews.get_mut(&url).and_then(Preview::thumb_mut);
        if let Some(frame) = frame {
            f.render_stateful_widget(widget, slot, frame);
            DRAWN.with_borrow_mut(|d| d.push(slot));
        } else if let Some(th) = thumb {
            let proto = match th.mini.as_mut() {
                Some(m) if small => &mut m.proto,
                _ => &mut th.proto,
            };
            f.render_stateful_widget(widget, slot, proto);
            DRAWN.with_borrow_mut(|d| d.push(slot));
        }
        app.hits.push((slot, Target::Url(url.clone())));
        // The label goes on the bar before the image, so it does not cover the image.
        app.spots.push((slot.x - 2, slot.y, Target::Url(url)));
    }
    for (row, col, w, text) in chat.reacts {
        let r = Rect {
            x: inner.x + col as u16,
            y: inner.y + row as u16,
            width: w as u16,
            height: 1,
        };
        app.hits.push((r.intersection(inner), Target::Insert(text)));
    }
    for (row, time, text) in chat.jumps {
        let r = Rect {
            y: inner.y + row as u16,
            height: 1,
            ..inner
        };
        app.hits.push((r, Target::Jump(time, text)));
    }
    for (row, l) in chat.links {
        let col = l.col.min(inner.width as usize) as u16;
        let r = Rect {
            x: inner.x + col,
            y: inner.y + row as u16,
            width: (l.width as u16).min(inner.width - col),
            height: 1,
        };
        if l.start {
            app.spots.push((r.x, r.y, Target::Url(l.url.clone())));
        }
        app.hits.push((r, Target::Url(l.url)));
    }
    for (row, col, w, nick) in chat.nicks {
        let col = (col as u16).min(inner.width);
        let r = Rect {
            x: inner.x + col,
            y: inner.y + row as u16,
            width: (w as u16).min(inner.width - col),
            height: 1,
        };
        app.nick_hits.push((r, nick));
    }
    app.jump_rect = None;
    if chat.scroll > 0 {
        let label = format!("↓ newest · {} rows up", chat.scroll);
        let w = label.width() as u16 + 2;
        let r = Rect {
            x: inner.right().saturating_sub(w),
            y: inner.bottom().saturating_sub(1),
            width: w.min(inner.width),
            height: 1,
        };
        f.render_widget(Line::from(chip(label, t().bg, t().accent2)), r);
        app.jump_rect = Some(r);
    }
    // After a reconnect the lines come later, so the place in the chat waits for them.
    if len > 0 {
        app.scroll = chat.scroll;
        app.anchor = chat.anchor;
    }
    app.chat_height = inner.height as usize;
    app.chat_rect = inner;
    app.chat_lines = chat.numbers;
    // The edge after the nick column can be dragged, in the classic and rail styles.
    if app.ui.style != MsgStyle::Slack && inner.width > 0 {
        let x = inner.x + lead_w(&app.ui) as u16 - 1;
        let edge = Rect {
            x,
            width: 1,
            ..inner
        };
        if app.drag == Some(Drag::Gutter) && x < inner.right() {
            let buf = f.buffer_mut();
            for y in edge.top()..edge.bottom() {
                buf[(x, y)].set_symbol("┊").set_fg(t().accent);
            }
        }
        app.edges.push((edge, Drag::Gutter));
    }
    app.visible_urls = chat.urls;
}

pub struct Chat {
    pub rows: Vec<Line<'static>>,
    // A mention is on the screen.
    pub mention: bool,
    pub scroll: usize,
    pub anchor: Option<Anchor>,
    // The first screen row, the URL and the cells of each image slot that is fully on the
    // screen.
    // Row, url, rows, cols, small copy, and Some(clip the top) when only a part shows.
    pub slots: Vec<(usize, String, usize, u16, bool, Option<bool>)>,
    // The URLs of the lines that are on the screen.
    pub urls: Vec<String>,
    // The screen row and the cells of each part of a link.
    pub links: Vec<(usize, Link)>,
    // The screen row, the column, the width and the name of each nick cell.
    pub nicks: Vec<(usize, usize, usize, String)>,
    // The lines of the buffer below the screen, for the scrollbar.
    pub below: usize,
    // The screen row, the column, the width and the input text of each reaction chip.
    pub reacts: Vec<(usize, usize, usize, String)>,
    // The rows of the newest line, at the bottom.
    pub newest: usize,
    // The number of the line on each screen row, as Anchor::line.
    pub numbers: Vec<Option<i64>>,
    // The screen row of each quote, and the time and the text of its message.
    pub jumps: Vec<(usize, i64, String)>,
}

// The part of a link on one row. start is true when the part has the start of the URL.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub col: usize,
    pub width: usize,
    pub url: String,
    pub start: bool,
}

#[derive(Clone, Default)]
pub(super) struct Row {
    pub(super) line: Line<'static>,
    // The URL, the rows and columns of an image slot that starts on this row, and true when
    // it shows the small copy.
    pub(super) image: Option<(String, usize, u16, bool)>,
    pub(super) links: Vec<Link>,
    pub(super) nick: Option<(usize, usize, String)>,
    // The column, the width and the text for the input of each reaction chip.
    pub(super) reacts: Vec<(usize, usize, String)>,
    // The message that a click on this row jumps to, by its time and text.
    pub(super) jump: Option<(i64, String)>,
}

impl Row {
    fn new(line: Line<'static>) -> Self {
        Self {
            line,
            ..Self::default()
        }
    }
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

// The glow of the nick of a mention, as a part of the warning color over bg.
pub(super) const GLOW_LOW: f32 = 0.15;
pub(super) const GLOW_HIGH: f32 = 0.33;

pub fn chat_rows(
    b: &Buffer,
    width: usize,
    height: usize,
    scroll: usize,
    ui: &UiConfig,
    previews: &Cache,
    opts: ChatOpts,
) -> Chat {
    let ChatOpts {
        playing,
        marker,
        jump,
        flash,
        pulse,
        shine,
        anchor,
        reply,
    } = opts;
    GLOW.set(pulse);
    let is = |l: &model::Line, t: Option<(i64, &str)>| {
        t.is_some_and(|(time, msg)| l.time == time && l.message == msg)
    };
    // The target can be hidden, as a join or a reaction. Then the line before it is the target.
    let passed = |l: &model::Line| jump.is_some_and(|(time, _)| l.time < time);
    // The rows of the jump target, from the bottom, once the loop has passed it.
    let mut target: Option<(usize, usize)> = None;
    let enough = |n: usize, target: Option<(usize, usize)>, scroll: usize| match (jump, target) {
        (Some(_), None) => false,
        (_, Some((s, e))) => n > (s + e) / 2 + height / 2,
        _ => n >= height + scroll,
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut spans: Vec<(usize, usize, &model::Line)> = Vec::new();
    let addr = |l: &model::Line| l as *const model::Line as usize;
    let number = |l: &model::Line| {
        let i = (addr(l) - b.lines.as_ptr() as usize) / size_of::<model::Line>();
        b.pushed as i64 - b.lines.len() as i64 + i as i64
    };
    let mut scroll = scroll;
    let mut anchor = anchor.filter(|_| scroll > 0);
    let (reacts, hidden) = crate::react::reactions(&b.lines);
    let hidden: HashSet<usize> = hidden.into_iter().map(|i| addr(&b.lines[i])).collect();
    let reacts: HashMap<usize, Vec<crate::react::Reaction>> = reacts
        .into_iter()
        .map(|(i, r)| (addr(&b.lines[i]), r))
        .collect();
    let mut iter = b
        .lines
        .iter()
        .rev()
        .filter(|l| ui.joins_parts || l.kind != Kind::Event)
        .filter(|l| !hidden.contains(&addr(l)))
        .peekable();
    let lead_n = lead_w(ui);
    let lead = || match ui.style {
        MsgStyle::Rail => vec![
            Span::raw(" ".repeat(nick_w(ui) - 1)),
            Span::styled(RAIL, Style::new().fg(t().line)),
        ],
        _ => vec![Span::raw(" ".repeat(lead_n))],
    };
    let time_cols = if ui.style == MsgStyle::Rail {
        time_w(ui.timestamps)
    } else {
        0
    };
    let w = width.saturating_sub(lead_n + time_cols);
    // Lines that a run of events gave back, because the run was too short to fold.
    let mut pending: std::collections::VecDeque<&model::Line> = Default::default();
    while let Some(l) = pending.pop_front().or_else(|| iter.next()) {
        let start = rows.len();
        if l.kind == Kind::Event && pending.is_empty() {
            let mut run = vec![l];
            while let Some(o) = iter.peek()
                && o.kind == Kind::Event
                && day(o.time) == day(l.time)
            {
                run.push(iter.next().unwrap());
            }
            if run.len() >= 3 {
                rows.push(fold_row(&run, &lead));
                if target.is_none() && run.iter().any(|o| is(o, jump) || passed(o)) {
                    target = Some((start, rows.len()));
                }
                let older = iter.peek().copied();
                spans.push((start, rows.len(), l));
                if let Some(m) = marker
                    && l.time > m
                    && older.is_none_or(|o| o.time <= m)
                {
                    rows.push(new_rule(width));
                }
                if let Some(o) = older
                    && day(o.time) != day(l.time)
                {
                    rows.push(day_rule(b, l.time, width));
                }
                if anchor.is_none() && enough(rows.len(), target, scroll) {
                    break;
                }
                continue;
            }
            pending.extend(run.into_iter().skip(1));
        }
        let older = pending.front().copied().or_else(|| iter.peek().copied());
        let shown = if ui.hide_image_urls {
            without_images(l, previews)
        } else {
            None
        };
        let v = shown.as_ref().unwrap_or(l);
        // A mention drops your nick at its start: "me: hi" shows "hi".
        let short = if v.highlight {
            without_me(v, &b.me)
        } else {
            None
        };
        let v = short.as_ref().unwrap_or(v);
        // The quote above a reply names the nick, so the text does not have to.
        let parent = l.reply.as_deref().map(|id| b.by_id(id));
        let short = parent
            .flatten()
            .and_then(|p| without_me(v, p.nick.as_deref()?));
        let v = short.as_ref().unwrap_or(v);
        let body = match ui.style {
            MsgStyle::Slack => slack_rows(v, older, width, ui.timestamps, pulse, shine),
            MsgStyle::Rail => rail_rows(v, older, width, ui.timestamps, nick_w(ui) - 1),
            MsgStyle::Classic => line_rows(v, older, width, ui.timestamps, nick_w(ui)),
        };
        let body = if is(l, flash) || is(l, reply) {
            body.into_iter()
                .map(|mut r| {
                    r.line = std::mem::take(&mut r.line).style(Style::new().bg(t().mention));
                    r
                })
                .collect()
        } else {
            body
        };
        let extra = preview_rows(l, &lead, w, previews, playing);
        if let Some(chips) = reacts.get(&addr(l)) {
            rows.push(react_row(chips, &nick_of(l), &lead));
        }
        rows.extend(extra.into_iter().rev());
        rows.extend(body.into_iter().rev());
        if let Some(p) = parent {
            rows.push(quote_row(p, width, &lead));
        }
        spans.push((start, rows.len(), l));
        // The user can scroll between two draws, so that difference is added.
        if let Some(a) = anchor.take_if(|a| l.kind != Kind::Event && number(l) <= a.line) {
            scroll = (rows.len() + scroll).saturating_sub(a.rows + a.scroll);
        }
        if is(l, jump) || (target.is_none() && passed(l)) {
            target = Some((start, rows.len()));
        }
        // A little air: an empty row under a day rule and where the speaker changes.
        let speaker = |x: &model::Line| {
            matches!(x.kind, Kind::Msg | Kind::Action)
                .then(|| x.nick.as_deref().map(str::to_lowercase))
                .flatten()
        };
        let turn = |o: &model::Line| {
            speaker(o).is_some() && speaker(l).is_some() && speaker(o) != speaker(l)
        };
        if let Some(o) = older
            && (day(o.time) != day(l.time)
                || match ui.air {
                    Air::Off => false,
                    Air::Pause => turn(o) && l.time - o.time >= 180,
                    Air::Speaker => turn(o),
                })
        {
            rows.push(Row::default());
        }
        if let Some(m) = marker
            && l.time > m
            && older.is_none_or(|o| o.time <= m)
        {
            rows.push(new_rule(width));
        }
        if let Some(o) = older
            && day(o.time) != day(l.time)
        {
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
    // An image at the top or the bottom edge shows its visible part. rows is from the bottom:
    // the first row of a slot is rows[j], its last row rows[j - n + 1].
    let shown = rows.len().saturating_sub(scroll).min(height);
    let mut slots = Vec::new();
    if shown > 0 {
        let top = scroll + shown - 1;
        for (j, r) in rows.iter().enumerate() {
            let Some((url, n, cols, small)) = r.image.clone() else {
                continue;
            };
            let low = (j + 1).saturating_sub(n);
            let (a, b) = (j.min(top), low.max(scroll));
            if a < b || j < scroll {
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
    }
    let below = spans.iter().filter(|&&(_, end, _)| end <= scroll).count();
    let mention = spans
        .iter()
        .any(|&(start, end, l)| l.highlight && start < scroll + height && end > scroll);
    let newest = spans.first().map_or(0, |&(s, e, _)| e - s);
    // Events fold and unfold, so a message is the anchor.
    let anchor = spans
        .iter()
        .find(|&&(_, end, l)| end > scroll && l.kind != Kind::Event)
        .map(|&(_, end, l)| Anchor {
            line: number(l),
            time: l.time,
            rows: end - scroll,
            scroll,
        });
    let mut numbers = vec![None; height];
    for &(start, end, l) in &spans {
        for r in start.max(scroll)..end.min(scroll + height) {
            numbers[scroll + height - 1 - r] = Some(number(l));
        }
    }
    let urls = spans
        .into_iter()
        .filter(|&(start, end, _)| start < scroll + height && end > scroll)
        .flat_map(|(_, _, l)| l.urls.iter().map(|r| l.message[r.clone()].to_string()))
        .collect();
    let mut out: Vec<Row> = rows.into_iter().skip(scroll).take(height).collect();
    out.reverse();
    let mut pad = vec![Row::default(); height.saturating_sub(out.len())];
    pad.append(&mut out);
    let mut lines = Vec::new();
    let mut reacts = Vec::new();
    let mut links = Vec::new();
    let mut nicks = Vec::new();
    let mut jumps = Vec::new();
    for (i, row) in pad.into_iter().enumerate() {
        if let Some((col, w, nick)) = row.nick {
            nicks.push((i, col, w, nick));
        }
        jumps.extend(row.jump.map(|(time, text)| (i, time, text)));
        reacts.extend(row.reacts.into_iter().map(|(c, w, s)| (i, c, w, s)));
        links.extend(row.links.into_iter().map(|l| (i, l)));
        lines.push(row.line);
    }
    Chat {
        mention,
        rows: lines,
        scroll,
        slots,
        urls,
        links,
        nicks,
        below,
        newest,
        reacts,
        jumps,
        numbers,
        anchor,
    }
}

// A run of joins, parts and other events in one dim row, as the folded lines of tjatt.
pub(super) fn fold_row(run: &[&model::Line], lead: &dyn Fn() -> Vec<Span<'static>>) -> Row {
    let (mut joined, mut left, mut other) = (0, 0, 0);
    let mut names: Vec<&str> = Vec::new();
    // The run is newest first. The names go in the order of time.
    for l in run.iter().rev() {
        match l.prefix.trim() {
            "-->" => joined += 1,
            "<--" => left += 1,
            _ => other += 1,
        }
        if let Some(n) = l.message.split_whitespace().next()
            && !names.contains(&n)
        {
            names.push(n);
        }
    }
    let mut parts = Vec::new();
    if joined > 0 {
        parts.push(format!("{joined} joined"));
    }
    if left > 0 {
        parts.push(format!("{left} left"));
    }
    if other > 0 {
        parts.push(format!("{other} more"));
    }
    let mut who = names.iter().take(4).copied().collect::<Vec<_>>().join(", ");
    if names.len() > 4 {
        who.push_str(&format!(" +{}", names.len() - 4));
    }
    let mut spans = lead();
    spans.push(Span::styled("⇄ ", Style::new().fg(t().accent2)));
    spans.push(Span::styled(
        format!("{}: {who}", parts.join(", ")),
        Style::new().fg(t().dim).italic(),
    ));
    Row::new(Line::from(spans))
}

// The reactions of a line as chips: the emoji and the count, in the accent when one is yours. A
// click puts the same reaction in the input.
pub(super) fn react_row(
    chips: &[crate::react::Reaction],
    parent: &str,
    lead: &dyn Fn() -> Vec<Span<'static>>,
) -> Row {
    let mut spans = lead();
    let mut col: usize = spans.iter().map(|s| s.width()).sum();
    let mut hits = Vec::new();
    for r in chips {
        let bg = if r.mine {
            theme::mix(t().accent, t().bg, 0.3)
        } else {
            t().overlay
        };
        let c = chip(format!("{} {}", r.emoji, r.nicks.len()), t().bright, bg);
        let w = c.width();
        hits.push((col, w, format!("{parent}: {}", r.emoji)));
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
        Span::styled("─".repeat(left), Style::new().fg(t().error)),
        Span::styled(label, Style::new().fg(t().error).bold()),
        Span::styled("──", Style::new().fg(t().error)),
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
    let message = msg.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(model::Line {
        urls: crate::proto::find_urls(&message),
        message,
        paint: Vec::new(),
        ..l.clone()
    })
}

// The spans of the line start with a prefix. The links get the width of the prefix.
pub(super) fn text_row(
    mut spans: Vec<Span<'static>>,
    text: (Vec<Span<'static>>, Vec<Link>),
) -> Row {
    let col: usize = spans.iter().map(|s| s.width()).sum();
    spans.extend(text.0);
    Row {
        line: Line::from(spans),
        links: text
            .1
            .into_iter()
            .map(|l| Link {
                col: l.col + col,
                ..l
            })
            .collect(),
        ..Row::default()
    }
}

// The message that a reply answers, in one quiet row above the reply.
pub(super) fn quote_row(
    parent: Option<&model::Line>,
    width: usize,
    lead: &dyn Fn() -> Vec<Span<'static>>,
) -> Row {
    let mut spans = lead();
    let dim = Style::new().fg(t().dim);
    spans.push(Span::styled("╭ ", Style::new().fg(t().line)));
    let Some(p) = parent else {
        spans.push(Span::styled("an older message", dim.italic()));
        return Row::new(Line::from(spans));
    };
    let nick = nick_of(p);
    spans.push(Span::styled(
        format!("{nick} "),
        Style::new().fg(nick_color(&nick)),
    ));
    let used: usize = spans.iter().map(|s| s.width()).sum();
    spans.push(Span::styled(
        fit_left(&p.message, width.saturating_sub(used)),
        dim,
    ));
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
    lead: &dyn Fn() -> Vec<Span<'static>>,
    w: usize,
    previews: &Cache,
    playing: Option<(&str, bool)>,
) -> Vec<Row> {
    let cw = w.clamp(8, 84);
    // The bar of a card has the color of the nick that posted it.
    let edge = l.nick.as_deref().map_or(t().accent2, nick_color);
    let row = |mut spans: Vec<Span<'static>>, tint: bool| {
        let mut v = lead();
        if tint {
            let used: usize = spans.iter().map(|s| s.width()).sum();
            spans.push(Span::raw(" ".repeat(cw.saturating_sub(used + 2))));
            v.push(Span::styled("▎ ", Style::new().fg(edge).bg(t().card)));
            v.extend(spans.into_iter().map(|s| {
                let style = s.style.bg(t().card);
                s.style(style)
            }));
        } else {
            v.push(Span::styled("▎ ", Style::new().fg(edge)));
            v.extend(spans);
        }
        Row::new(Line::from(v))
    };
    let slot = |url: &str, rows: usize, cols: u16| {
        let mut out = vec![Row {
            image: Some((url.to_string(), rows, cols, false)),
            ..row(vec![], false)
        }];
        out.extend((1..rows).map(|_| row(vec![], false)));
        out
    };
    let mut out = Vec::new();
    for r in &l.urls {
        let url = &l.message[r.clone()];
        match previews.get(url) {
            Some(Preview::Card(cv)) => {
                let c = &cv.card;
                let small = cv
                    .thumb
                    .as_ref()
                    .and_then(|t| t.mini.as_ref())
                    .filter(|_| cv.rows == 0);
                let gap = small.map_or(0, |m| m.cols as usize + 1);
                let room = cw.saturating_sub(3 + gap);
                let mut text: Vec<Vec<Span<'static>>> = Vec::new();
                let site = fit_left(&c.site, (room / 2).saturating_sub(2));
                let meta = card_meta(c);
                let mut head = vec![
                    Span::styled(
                        format!("{} ", crate::icons::site(url, c.video)),
                        Style::new().fg(t().accent),
                    ),
                    Span::styled(site.clone(), Style::new().fg(t().accent2).bold()),
                ];
                if !meta.is_empty() {
                    head.push(Span::styled(
                        fit_left(
                            &format!("  {}", meta.join(" · ")),
                            room.saturating_sub(site.width()),
                        ),
                        Style::new().fg(t().dim),
                    ));
                }
                text.push(head);
                text.push(vec![Span::styled(
                    fit_left(&c.title, room),
                    Style::new().fg(t().bright).bold(),
                )]);
                if c.video {
                    let state = match playing {
                        Some((u, true)) if u == url => "❚❚ paused · M-p play · M-v full · Esc stop",
                        Some((u, false)) if u == url => {
                            "▶ playing · M-p pause · M-v full · Esc stop"
                        }
                        _ if preview::is_video_site(url) => "▶ open in mpv",
                        _ => "▶ play here · M-v full screen",
                    };
                    text.push(vec![Span::styled(
                        fit_left(state, room),
                        Style::new().fg(t().accent).bold(),
                    )]);
                } else if !c.text.is_empty() {
                    text.push(vec![Span::styled(
                        fit_left(&c.text, room),
                        Style::new().fg(t().soft),
                    )]);
                }
                let n = text.len().max(small.map_or(0, |m| m.rows));
                let mut text = text.into_iter();
                for i in 0..n {
                    let mut spans = vec![Span::raw(" ".repeat(gap))];
                    spans.extend(text.next().unwrap_or_default());
                    let mut r = row(spans, true);
                    if i == 0
                        && let Some(m) = small
                    {
                        r.image = Some((url.to_string(), m.rows, m.cols, true));
                    }
                    out.push(r);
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

pub(super) fn clock(time: i64) -> String {
    Local
        .timestamp_opt(time, 0)
        .single()
        .map_or_else(|| "--:--".to_string(), |t| t.format("%H:%M").to_string())
}

pub(super) fn day(time: i64) -> Option<chrono::NaiveDate> {
    Local
        .timestamp_opt(time, 0)
        .single()
        .map(|t| t.date_naive())
}

// A rule with the date in the middle, between the lines of two days.
// It has the messages and people of the day, as a short daily update.
pub(super) fn day_rule(b: &Buffer, time: i64, width: usize) -> Row {
    let date = Local
        .timestamp_opt(time, 0)
        .single()
        .map_or_else(String::new, |t| t.format("%A %-d %B").to_string());
    let d = day(time);
    let mut people: Vec<&str> = Vec::new();
    let mut msgs = 0;
    for l in b.lines.iter().filter(|l| day(l.time) == d) {
        if let (Kind::Msg | Kind::Action, Some(n)) = (l.kind, l.nick.as_deref()) {
            msgs += 1;
            if !people.contains(&n) {
                people.push(n);
            }
        }
    }
    let g = t().glyph;
    let label = format!(
        " {g} {date} · {msgs} messages · {} people {g} ",
        people.len()
    );
    let left = width.saturating_sub(label.width()) / 2;
    let right = width.saturating_sub(label.width() + left);
    Row::new(Line::from(vec![
        Span::styled("─".repeat(left), Style::new().fg(t().line)),
        Span::styled(label, Style::new().fg(t().accent2).bold()),
        Span::styled("─".repeat(right), Style::new().fg(t().line)),
    ]))
}

pub(super) fn nick_of(l: &model::Line) -> String {
    l.nick.clone().unwrap_or_else(|| {
        l.prefix
            .trim_start_matches(['~', '&', '@', '%', '+'])
            .to_string()
    })
}

// The styles of the nick cell and of the text.
pub(super) fn styles(l: &model::Line, color: Color) -> (Style, Style) {
    match l.kind {
        // A mention: the nick in the warning color and warm text, with no background.
        Kind::Msg if l.highlight => {
            let g = GLOW.get();
            (
                Style::new()
                    .fg(theme::mix(t().bright, t().warning, 0.6 * g))
                    .bold(),
                Style::new().fg(theme::mix(t().warning, t().bright, 0.35 + 0.3 * g)),
            )
        }
        Kind::Msg => (Style::new().fg(color).bold(), Style::new().fg(t().fg)),
        Kind::Action => (
            Style::new().fg(color).bold(),
            Style::new().fg(theme::mix(color, t().fg, 0.45)).italic(),
        ),
        Kind::Event => (
            Style::new().fg(event_icon(l).1).bold(),
            Style::new().fg(t().dim).italic(),
        ),
        Kind::Other => (Style::new().fg(t().soft), Style::new().fg(t().soft)),
    }
}

// WeeChat gives joins the prefix --> and parts and quits the prefix <--.
pub(super) fn event_icon(l: &model::Line) -> (&'static str, Color) {
    match l.prefix.trim() {
        "-->" => ("→", t().success),
        "<--" => ("←", t().error),
        _ => ("•", t().dim),
    }
}

// The prefixes of WeeChat for server lines, like -- and ===, become a dot.
pub(super) fn other_cell(prefix: &str) -> &str {
    if prefix
        .trim()
        .chars()
        .all(|c| matches!(c, '-' | '=' | '<' | '>' | '!'))
    {
        "•"
    } else {
        prefix
    }
}

// A row background only for /me lines. Own lines and mentions have none: a band behind the
// time, the nick and part of the text looked odd.
pub(super) fn tint(l: &model::Line) -> Option<Color> {
    if l.own || l.highlight {
        None
    } else if l.kind == Kind::Action {
        Some(theme::mix(nick_color(&nick_of(l)), t().bg, 0.08))
    } else {
        None
    }
}

// The classic style. A narrow nick column (under 10) is kept calm: the nick only on the first
// line of a run, without its mode sign and cut with "…", and the time only when it changes.
pub(super) fn line_rows(
    l: &model::Line,
    older: Option<&model::Line>,
    width: usize,
    timestamps: bool,
    nick_w: usize,
) -> Vec<Row> {
    let narrow = nick_w < 10;
    let (cell_style, text_style) = styles(l, nick_color(&nick_of(l)));
    let cont = narrow
        && l.kind == Kind::Msg
        && l.nick.is_some()
        && older.is_some_and(|o| {
            o.kind == Kind::Msg
                && o.nick == l.nick
                && l.time - o.time < 600
                && day(o.time) == day(l.time)
        });
    let same_time = narrow && older.is_some_and(|o| clock(o.time) == clock(l.time));
    let time = if same_time {
        " ".repeat(5)
    } else {
        clock(l.time)
    };
    let nick = nick_of(l);
    let cell = match l.kind {
        Kind::Action => "*",
        Kind::Event => event_icon(l).0,
        Kind::Other => other_cell(&l.prefix),
        _ if cont => "",
        _ if narrow => nick.as_str(),
        _ => l.prefix.as_str(),
    };
    let gutter = if timestamps {
        6 + nick_w + 1
    } else {
        nick_w + 1
    };
    let text_w = width.saturating_sub(gutter).max(10);
    let cell = if narrow && cell.width() > nick_w {
        format!("{}…", fit_left(cell, nick_w).trim_end_matches('+'))
    } else {
        fit_left(cell, nick_w)
    };
    let pad = nick_w.saturating_sub(cell.width());
    let tint = tint(l);
    wrap(&l.message, text_w)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let spans = if i == 0 {
                let mut v = Vec::new();
                if timestamps {
                    v.push(Span::styled(format!("{time} "), Style::new().fg(t().dim)));
                }
                v.extend([
                    Span::raw(" ".repeat(pad)),
                    Span::styled(cell.clone(), cell_style),
                    Span::raw(" "),
                ]);
                v
            } else {
                vec![Span::raw(" ".repeat(gutter))]
            };
            let mut row = text_row(
                spans,
                styled_range(&l.message, r, &l.urls, &l.paint, text_style),
            );
            if i == 0 && !cell.is_empty() && matches!(l.kind, Kind::Msg | Kind::Action) {
                let col = if timestamps { 6 } else { 0 } + pad;
                row.nick = Some((col, cell.width(), nick_of(l)));
            }
            if let Some(bg) = tint {
                row.line = row.line.style(Style::new().bg(bg));
            }
            row
        })
        .collect()
}

// Minimal mode: the nick once per run, right aligned, a rail in its color, the time at the
// right edge when it changes.
pub(super) fn rail_rows(
    l: &model::Line,
    older: Option<&model::Line>,
    width: usize,
    timestamps: bool,
    rail_w: usize,
) -> Vec<Row> {
    let nick = nick_of(l);
    let color = nick_color(&nick);
    let (cell_style, text_style) = styles(l, color);
    let talk = matches!(l.kind, Kind::Msg | Kind::Action);
    let cont = l.kind == Kind::Msg
        && !l.highlight
        && l.nick.is_some()
        && older
            .is_some_and(|o| o.kind == Kind::Msg && o.nick == l.nick && day(o.time) == day(l.time));
    let show_time = timestamps && (!cont || older.is_some_and(|o| clock(o.time) != clock(l.time)));
    let (cell, rail) = match l.kind {
        Kind::Event => (event_icon(l).0.to_string(), t().line),
        Kind::Msg | Kind::Action if l.highlight => (fit_left(&nick, rail_w - 1), t().warning),
        Kind::Msg | Kind::Action => (fit_left(&nick, rail_w - 1), color),
        Kind::Other => (fit_left(other_cell(&l.prefix), rail_w - 1), t().line),
    };
    let pad = (rail_w - 1).saturating_sub(cell.width());
    let text_w = width
        .saturating_sub(rail_w + 1 + time_w(timestamps))
        .max(10);
    let tint = tint(l);
    wrap(&l.message, text_w)
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let first = i == 0 && !cont;
            let spans = if first {
                vec![
                    Span::raw(" ".repeat(pad)),
                    Span::styled(cell.clone(), cell_style),
                    Span::raw(" "),
                    Span::styled(RAIL, Style::new().fg(rail)),
                ]
            } else {
                vec![
                    Span::raw(" ".repeat(rail_w)),
                    Span::styled(RAIL, Style::new().fg(theme::mix(rail, t().bg, 0.45))),
                ]
            };
            let mut row = text_row(
                spans,
                styled_range(&l.message, r, &l.urls, &l.paint, text_style),
            );
            if first && talk {
                row.nick = Some((pad, cell.width(), nick.clone()));
            }
            if i == 0 && show_time {
                let used = row.line.width();
                row.line
                    .push_span(Span::raw(" ".repeat(width.saturating_sub(used + 5))));
                row.line
                    .push_span(Span::styled(clock(l.time), Style::new().fg(t().dim)));
            }
            if let Some(bg) = tint {
                row.line = row.line.style(Style::new().bg(bg));
            }
            row
        })
        .collect()
}

// Slack: a header row with an avatar, the nick and the time once per run, then the text under
// it. Joins, parts and server lines take one dim row.
pub(super) fn slack_rows(
    l: &model::Line,
    older: Option<&model::Line>,
    width: usize,
    timestamps: bool,
    pulse: f32,
    shine: bool,
) -> Vec<Row> {
    let nick = nick_of(l);
    let color = nick_color(&nick);
    let (_, text_style) = styles(l, color);
    let talk = matches!(l.kind, Kind::Msg | Kind::Action);
    // A run ends after 10 minutes, as the groups of tjatt.
    let cont = talk
        && !l.highlight
        && l.nick.is_some()
        && older.is_some_and(|o| {
            matches!(o.kind, Kind::Msg | Kind::Action)
                && o.nick == l.nick
                && !o.highlight
                && l.time - o.time < 600
                && day(o.time) == day(l.time)
        });
    let tint = tint(l);
    let text_w = width.saturating_sub(AVATAR_W).max(10);
    let mut out = Vec::new();
    if talk && !cont {
        let avatar = if l.highlight { t().warning } else { color };
        // The nick of a mention is a pill that pulses with the glow.
        let mut spans = if l.highlight {
            let (a, b) = caps();
            let glow = theme::mix(
                t().warning,
                t().bg,
                GLOW_LOW + (GLOW_HIGH - GLOW_LOW) * pulse,
            );
            vec![
                Span::styled(
                    format!(" {} ", crate::icons::nick(&t().name)),
                    Style::new().fg(avatar),
                ),
                Span::styled(
                    format!("{a}{nick}{b}"),
                    Style::new().fg(t().bright).bg(glow).bold(),
                ),
            ]
        } else {
            let mut v = vec![Span::styled(
                format!(" {}  ", crate::icons::nick(&t().name)),
                Style::new().fg(avatar),
            )];
            v.extend(nick_spans(&nick, color));
            v
        };
        let nick_w: usize = spans.iter().skip(1).map(|s| s.width()).sum();
        if timestamps {
            spans.push(Span::styled(
                format!("  {}", clock(l.time)),
                Style::new().fg(t().dim),
            ));
        }
        let mut row = Row::new(Line::from(spans));
        row.nick = Some((0, 4 + nick_w, nick.clone()));
        out.push(row);
    }
    // Mentions and your own messages are speech bubbles. A mention glows while pulse moves.
    if talk && l.highlight && !l.message.is_empty() {
        out.extend(mention_rows(l, text_w, pulse, shine));
        return out;
    }
    if l.kind == Kind::Msg && l.own && !l.message.is_empty() {
        out.extend(bubble(l, text_w, theme::mix(t().accent, t().bg, 0.12)));
        return out;
    }
    let (lead, text_style) = match l.kind {
        Kind::Event => {
            let (icon, c) = event_icon(l);
            (
                vec![
                    Span::raw("  "),
                    Span::styled(format!("{icon} "), Style::new().fg(c)),
                ],
                text_style,
            )
        }
        Kind::Other => (
            vec![
                Span::raw("  "),
                Span::styled("• ", Style::new().fg(t().line)),
            ],
            text_style,
        ),
        Kind::Action => (
            vec![
                Span::raw("  "),
                Span::styled("* ", Style::new().fg(color).bold()),
            ],
            text_style,
        ),
        _ => (vec![Span::raw(" ".repeat(AVATAR_W))], text_style),
    };
    // A line that is not talk has its time on its first row: 5 cells and a space.
    let wrap_w = if !talk && timestamps {
        text_w.saturating_sub(6).max(10)
    } else {
        text_w
    };
    let text_rows = if talk && l.message.is_empty() {
        Vec::new()
    } else {
        wrap(&l.message, wrap_w)
    };
    for (i, r) in text_rows.into_iter().enumerate() {
        let first = i == 0;
        let mut row = text_row(
            if first || (talk && l.kind != Kind::Action) {
                lead.clone()
            } else {
                vec![Span::raw(" ".repeat(AVATAR_W))]
            },
            styled_range(&l.message, r, &l.urls, &l.paint, text_style),
        );
        if !talk && timestamps && first {
            let used = row.line.width();
            row.line
                .push_span(Span::raw(" ".repeat(width.saturating_sub(used + 5))));
            row.line
                .push_span(Span::styled(clock(l.time), Style::new().fg(t().dim)));
        }
        out.push(row);
    }
    // Your own messages are bubbles in this style, so a header row of yours gets no band.
    if let Some(bg) = tint.filter(|_| !l.own) {
        for row in &mut out {
            row.line = std::mem::take(&mut row.line).style(Style::new().bg(bg));
        }
    }
    out
}

// A message that mentions you: no background, but a glowing bar at the left and warm text. While
// the glow runs (pulse > 0), a shine sweeps over the text, once every 1.4 s.
pub(super) fn mention_rows(l: &model::Line, text_w: usize, pulse: f32, shine: bool) -> Vec<Row> {
    let bar = theme::mix(t().warning, t().bg, 0.55 + 0.45 * pulse);
    let warm = theme::mix(t().warning, t().bright, 0.45);
    let base = Style::new().fg(warm);
    let rows = wrap(&l.message, text_w);
    let total = l.message.chars().count().max(1) as f32;
    // Where the shine is, from 0 to 1, and the chars of the text before each row.
    let shine = shine.then(|| {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        (ms % 1400) as f32 / 1400.0 * 1.4 - 0.2
    });
    let mut before = 0usize;
    let mut out = Vec::new();
    for r in rows {
        let n = l.message[r.clone()].chars().count();
        let (spans, links) = styled_range(&l.message, r, &l.urls, &l.paint, base);
        let spans = match shine {
            Some(s) => {
                let mut v = Vec::new();
                let mut i = before;
                for sp in spans {
                    if sp.style.fg != Some(warm) {
                        i += sp.content.chars().count();
                        v.push(sp);
                        continue;
                    }
                    for ch in sp.content.chars() {
                        let d = (i as f32 / total - s).abs();
                        let k = (1.0 - d * 8.0).clamp(0.0, 1.0);
                        let mut st = sp.style.fg(theme::mix(t().bright, warm, k));
                        if k > 0.4 {
                            st = st.bold();
                        }
                        v.push(Span::styled(ch.to_string(), st));
                        i += 1;
                    }
                }
                v
            }
            None => spans,
        };
        before += n;
        out.push(text_row(
            vec![Span::raw("  "), Span::styled("┃ ", Style::new().fg(bar))],
            (spans, links),
        ));
    }
    out
}

// Your own message as soft pills: each row of the text on a faint tint with round ends, all
// rows of one width.
pub(super) fn bubble(l: &model::Line, text_w: usize, c: Color) -> Vec<Row> {
    let rows = wrap(&l.message, text_w.saturating_sub(4).max(8));
    let bw = rows
        .iter()
        .map(|r| l.message[r.clone()].width())
        .max()
        .unwrap_or(0);
    let (a, b) = caps();
    let base = Style::new().fg(t().fg);
    let mut out = Vec::new();
    for r in rows {
        let w = l.message[r.clone()].width();
        let (spans, links) = styled_range(&l.message, r, &l.urls, &l.paint, base);
        let spans = spans
            .into_iter()
            .map(|s| {
                let st = if s.style.bg.is_none() {
                    s.style.bg(c)
                } else {
                    s.style
                };
                s.style(st)
            })
            .collect();
        let mut row = text_row(
            vec![
                Span::raw(" ".repeat(AVATAR_W - 2)),
                Span::styled(a, Style::new().bg(c)),
                Span::styled(" ", Style::new().bg(c)),
            ],
            (spans, links),
        );
        row.line
            .push_span(Span::styled(" ".repeat(bw - w + 1), Style::new().bg(c)));
        row.line.push_span(Span::styled(b, Style::new().bg(c)));
        out.push(row);
    }
    out
}

// The time is 5 cells with at least 3 cells of space before it.
pub(super) fn time_w(timestamps: bool) -> usize {
    if timestamps { 8 } else { 0 }
}

// The 16 colors of WeeChat go to the colors of the theme, so the colors of bots fit it. An
// extended color stays a color of the terminal.
pub(super) fn ink(i: crate::proto::Ink) -> Color {
    use crate::proto::Ink;
    match i {
        Ink::Ext(n) => Color::Indexed(n),
        Ink::Std(1 | 2) => t().dim,
        Ink::Std(3 | 4) => t().error,
        Ink::Std(5 | 6) => t().success,
        Ink::Std(7 | 8) => t().warning,
        Ink::Std(9 | 10) => t().accent,
        Ink::Std(11 | 12) => t().accent2,
        Ink::Std(13 | 14) => theme::mix(t().accent, t().success, 0.5),
        Ink::Std(15) => t().soft,
        Ink::Std(_) => t().bright,
    }
}

pub(super) fn painted(base: Style, p: &crate::proto::Paint) -> Style {
    let mut s = base;
    if let Some(c) = p.fg {
        s = s.fg(ink(c));
    }
    if let Some(c) = p.bg {
        s = s.bg(ink(c));
    }
    for (on, m) in [
        (p.bold, Modifier::BOLD),
        (p.italic, Modifier::ITALIC),
        (p.underline, Modifier::UNDERLINED),
        (p.reverse, Modifier::REVERSED),
    ] {
        if on {
            s = s.add_modifier(m);
        }
    }
    s
}

// The spans of one row of a message: its colors, and the links over them. A link has a part
// on each row that it is on.
pub(super) fn styled_range(
    s: &str,
    row: Range<usize>,
    urls: &[Range<usize>],
    paint: &[(Range<usize>, crate::proto::Paint)],
    base: Style,
) -> (Vec<Span<'static>>, Vec<Link>) {
    let link = Style::new()
        .fg(t().accent)
        .add_modifier(Modifier::UNDERLINED);
    let mut cuts = vec![row.start, row.end];
    for r in urls.iter().chain(paint.iter().map(|(r, _)| r)) {
        for c in [r.start, r.end] {
            if c > row.start && c < row.end {
                cuts.push(c);
            }
        }
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    let mut links: Vec<Link> = Vec::new();
    let mut col = 0;
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let text = &s[a..b];
        let width = text.width();
        let mut style = paint
            .iter()
            .find(|(r, _)| r.start <= a && a < r.end)
            .map_or(base, |(_, p)| painted(base, p));
        if let Some(u) = urls.iter().find(|u| u.start <= a && a < u.end) {
            style = style.patch(link);
            let url = s[u.clone()].to_string();
            match links.last_mut() {
                Some(l) if l.url == url && l.col + l.width == col => l.width += width,
                _ => links.push(Link {
                    col,
                    width,
                    url,
                    start: a == u.start,
                }),
            }
        }
        out.push(Span::styled(text.to_string(), style));
        col += width;
    }
    (out, links)
}

pub fn wrap(s: &str, w: usize) -> Vec<Range<usize>> {
    let chars: Vec<(usize, &str)> = s.grapheme_indices(true).collect();
    let mut rows = Vec::new();
    let (mut start, mut width, mut space) = (0, 0, None::<usize>);
    let mut k = 0;
    while k < chars.len() {
        let (idx, c) = chars[k];
        let cw = c.width();
        if width + cw > w && width > 0 {
            if c == " " {
                rows.push(start..idx);
                k += 1;
                start = chars.get(k).map_or(s.len(), |c| c.0);
            } else if let Some(sp) = space.filter(|&sp| chars[sp].0 > start) {
                rows.push(start..chars[sp].0);
                k = sp + 1;
                start = chars.get(k).map_or(s.len(), |c| c.0);
            } else {
                rows.push(start..idx);
                start = idx;
            }
            width = 0;
            space = None;
            continue;
        }
        if c == " " {
            space = Some(k);
        }
        width += cw;
        k += 1;
    }
    if start < s.len() || rows.is_empty() {
        rows.push(start..s.len());
    }
    rows
}

pub(super) fn fit_left(s: &str, w: usize) -> String {
    if s.width() <= w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for (g, cw) in graphemes(s) {
        if used + cw + 1 > w {
            break;
        }
        out.push_str(g);
        used += cw;
    }
    out.push('+');
    out
}
