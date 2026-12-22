use super::*;

// The rows of the text of one message, in each of the three styles.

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
    // The column, the width and the target of each reaction chip.
    pub(super) reacts: Vec<(usize, usize, Target)>,
    // The message that a click on this row jumps to, by its time and text.
    pub(super) jump: Option<(i64, String)>,
}

impl Row {
    pub(super) fn new(line: Line<'static>) -> Self {
        Self {
            line,
            ..Self::default()
        }
    }

    pub(super) fn on(mut self, bg: Option<Color>) -> Self {
        if let Some(bg) = bg {
            self.line = self.line.style(Style::new().bg(bg));
        }
        self
    }

    // Puts the time at the right edge.
    pub(super) fn stamp(&mut self, time: i64, width: usize) {
        let pad = width.saturating_sub(self.line.width() + 5);
        self.line.push_span(Span::raw(" ".repeat(pad)));
        self.line.push_span(dim(clock(time)));
    }
}

// The glow of the nick of a mention, as a part of the warning color over bg.
pub(super) const GLOW_LOW: f32 = 0.15;
pub(super) const GLOW_HIGH: f32 = 0.33;

// The spans of the line start with a prefix. The links get the width of the prefix.
pub(super) fn text_row(
    mut spans: Vec<Span<'static>>,
    (text, mut links): (Vec<Span<'static>>, Vec<Link>),
) -> Row {
    let col = width_of(&spans);
    links.iter_mut().for_each(|l| l.col += col);
    spans.extend(text);
    Row {
        links,
        ..Row::new(Line::from(spans))
    }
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
    (l.kind == Kind::Action && !l.own && !l.highlight)
        .then(|| theme::mix(nick_color(&nick_of(l)), t().bg, 0.08))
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
    let nick = nick_of(l);
    let (cell_style, text_style) = styles(l, nick_color(&nick));
    let cont = narrow
        && l.kind == Kind::Msg
        && l.nick.is_some()
        && older.is_some_and(|o| {
            o.kind == Kind::Msg
                && o.nick == l.nick
                && l.time - o.time < 600
                && day(o.time) == day(l.time)
        });
    let cell = match l.kind {
        Kind::Action => "*",
        Kind::Event => event_icon(l).0,
        Kind::Other => other_cell(&l.prefix),
        _ if cont => "",
        _ if narrow => nick.as_str(),
        _ => l.prefix.as_str(),
    };
    let cell = if narrow && cell.width() > nick_w {
        format!("{}…", fit_left(cell, nick_w).trim_end_matches('+'))
    } else {
        fit_left(cell, nick_w)
    };
    let pad = nick_w.saturating_sub(cell.width());
    let time_cols = if timestamps { 6 } else { 0 };
    let gutter = time_cols + nick_w + 1;
    let mut lead = Vec::new();
    if timestamps {
        let same = narrow && older.is_some_and(|o| clock(o.time) == clock(l.time));
        let time = if same { String::new() } else { clock(l.time) };
        lead.push(dim(format!("{time:<5} ")));
    }
    lead.extend([
        Span::raw(" ".repeat(pad)),
        Span::styled(cell.clone(), cell_style),
        Span::raw(" "),
    ]);
    let text_w = width.saturating_sub(gutter).max(10);
    let tint = tint(l);
    let mut out: Vec<Row> = wrap(&l.message, text_w)
        .into_iter()
        .map(|r| {
            // Only the first row has the time and the nick.
            let lead = match std::mem::take(&mut lead) {
                v if v.is_empty() => vec![Span::raw(" ".repeat(gutter))],
                v => v,
            };
            text_row(lead, styled(l, r, text_style)).on(tint)
        })
        .collect();
    if !cell.is_empty() && matches!(l.kind, Kind::Msg | Kind::Action) {
        out[0].nick = Some((time_cols + pad, cell.width(), nick));
    }
    out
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
    let text = wrap(&l.message, text_w).into_iter().enumerate();
    text.map(|(i, r)| {
        let first = i == 0 && !cont;
        let lead = if first {
            vec![
                Span::raw(" ".repeat(pad)),
                Span::styled(cell.clone(), cell_style),
                Span::raw(" "),
                fg(RAIL, rail),
            ]
        } else {
            vec![
                Span::raw(" ".repeat(rail_w)),
                fg(RAIL, theme::mix(rail, t().bg, 0.45)),
            ]
        };
        let mut row = text_row(lead, styled(l, r, text_style));
        if first && talk {
            row.nick = Some((pad, cell.width(), nick.clone()));
        }
        if i == 0 && show_time {
            row.stamp(l.time, width);
        }
        row.on(tint)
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
    let text_w = width.saturating_sub(AVATAR_W).max(10);
    let mut out = Vec::new();
    if talk && !cont {
        out.push(slack_head(l, nick, color, timestamps, pulse));
    }
    if talk && l.message.is_empty() {
        return out;
    }
    // Mentions and your own messages are speech bubbles. A mention glows while pulse moves.
    if talk && l.highlight {
        out.extend(mention_rows(l, text_w, pulse, shine));
        return out;
    }
    if l.kind == Kind::Msg && l.own {
        out.extend(bubble(l, text_w, theme::mix(t().accent, t().bg, 0.12)));
        return out;
    }
    let (_, text_style) = styles(l, color);
    let empty = vec![Span::raw(" ".repeat(AVATAR_W))];
    let mut lead = match l.kind {
        Kind::Event => {
            let (icon, c) = event_icon(l);
            vec![Span::raw("  "), fg(format!("{icon} "), c)]
        }
        Kind::Other => vec![Span::raw("  "), fg("• ", t().line)],
        Kind::Action => vec![Span::raw("  "), bold("* ", color)],
        Kind::Msg => empty.clone(),
    };
    // A line that is not talk has its time on its first row: 5 cells and a space.
    let time = !talk && timestamps;
    let wrap_w = if time {
        text_w.saturating_sub(6).max(10)
    } else {
        text_w
    };
    for (i, r) in wrap(&l.message, wrap_w).into_iter().enumerate() {
        let lead = std::mem::replace(&mut lead, empty.clone());
        let mut row = text_row(lead, styled(l, r, text_style));
        if time && i == 0 {
            row.stamp(l.time, width);
        }
        out.push(row);
    }
    let tint = tint(l);
    out.into_iter().map(|r| r.on(tint)).collect()
}

// The avatar, the nick and the time. The nick of a mention is a pill that pulses with the glow.
fn slack_head(l: &model::Line, nick: String, color: Color, timestamps: bool, pulse: f32) -> Row {
    let icon = crate::icons::nick(&t().name);
    let mut spans = if l.highlight {
        let (a, b) = caps();
        let k = GLOW_LOW + (GLOW_HIGH - GLOW_LOW) * pulse;
        let glow = theme::mix(t().warning, t().bg, k);
        vec![
            fg(format!(" {icon} "), t().warning),
            bold(format!("{a}{nick}{b}"), t().bright).bg(glow),
        ]
    } else {
        let mut v = vec![fg(format!(" {icon}  "), color)];
        v.extend(nick_spans(&nick, color));
        v
    };
    let nick_w = width_of(&spans[1..]);
    if l.bot {
        spans.push(dim("  bot").italic());
    }
    if timestamps {
        spans.push(dim(format!("  {}", clock(l.time))));
    }
    Row {
        nick: Some((0, 4 + nick_w, nick)),
        ..Row::new(Line::from(spans))
    }
}

// A message that mentions you: no background, but a glowing bar at the left and warm text. While
// the glow runs (pulse > 0), a shine sweeps over the text, once every 1.4 s.
pub(super) fn mention_rows(l: &model::Line, text_w: usize, pulse: f32, shine: bool) -> Vec<Row> {
    let bar = theme::mix(t().warning, t().bg, 0.55 + 0.45 * pulse);
    let warm = theme::mix(t().warning, t().bright, 0.45);
    // Where the shine is, from 0 to 1.
    let at = shine.then(|| {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        (ms % 1400) as f32 / 1400.0 * 1.4 - 0.2
    });
    let rows = wrap(&l.message, text_w).into_iter().map(|r| {
        let start = r.start;
        let (mut spans, links) = styled(l, r, Style::new().fg(warm));
        if let Some(at) = at {
            spans = shine_on(spans, &l.message, start, at, warm);
        }
        text_row(vec![Span::raw("  "), fg("┃ ", bar)], (spans, links))
    });
    rows.collect()
}

// Lights up the warm chars near the shine. start is the byte of the text where the spans begin.
fn shine_on(
    spans: Vec<Span<'static>>,
    text: &str,
    start: usize,
    at: f32,
    warm: Color,
) -> Vec<Span<'static>> {
    let total = text.chars().count().max(1) as f32;
    let mut i = text[..start].chars().count();
    let mut out = Vec::new();
    for s in spans {
        if s.style.fg != Some(warm) {
            i += s.content.chars().count();
            out.push(s);
            continue;
        }
        for c in s.content.chars() {
            let d = (i as f32 / total - at).abs();
            let k = (1.0 - d * 8.0).clamp(0.0, 1.0);
            let mut style = s.style.fg(theme::mix(t().bright, warm, k));
            if k > 0.4 {
                style = style.bold();
            }
            out.push(Span::styled(c.to_string(), style));
            i += 1;
        }
    }
    out
}

// Your own message as soft pills: each row of the text on a faint tint with round ends, all
// rows of one width.
pub(super) fn bubble(l: &model::Line, text_w: usize, c: Color) -> Vec<Row> {
    let rows = wrap(&l.message, text_w.saturating_sub(4).max(8));
    let widths = rows.iter().map(|r| l.message[r.clone()].width());
    let bw = widths.max().unwrap_or(0);
    let (a, b) = caps();
    let on = Style::new().bg(c);
    let row = |r: Range<usize>| {
        let pad = " ".repeat(bw - l.message[r.clone()].width() + 1);
        let (mut spans, links) = styled(l, r, Style::new().fg(t().fg));
        for s in &mut spans {
            s.style.bg = s.style.bg.or(Some(c));
        }
        spans.extend([Span::styled(pad, on), Span::styled(b, on)]);
        let lead = vec![
            Span::raw(" ".repeat(AVATAR_W - 2)),
            Span::styled(a, on),
            Span::styled(" ", on),
        ];
        text_row(lead, (spans, links))
    };
    rows.into_iter().map(row).collect()
}

fn styled(l: &model::Line, row: Range<usize>, base: Style) -> (Vec<Span<'static>>, Vec<Link>) {
    styled_range(&l.message, row, &l.urls, &l.paint, base)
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
        if c == "\n" {
            rows.push(start..idx);
            (start, width, space) = (idx + 1, 0, None);
            k += 1;
            continue;
        }
        if width + cw > w && width > 0 {
            if c == " " {
                rows.push(start..idx);
                k += 1;
                // The break after a full row and a space is the same break.
                k += usize::from(chars.get(k).is_some_and(|c| c.1 == "\n"));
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

// The text in one row.
pub(super) fn fit_left(s: &str, w: usize) -> String {
    let s = &s.replace('\n', " ");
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
