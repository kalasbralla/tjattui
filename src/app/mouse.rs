// The mouse: clicks, the wheel, and drags of edges, panels and text.
use super::*;

impl App {
    fn on_settings_mouse(&mut self, m: MouseEvent, page: Page) {
        let last = settings::rows(self, page.tab).len().saturating_sub(1);
        match m.kind {
            MouseEventKind::ScrollUp => {
                let row = page.row.saturating_sub(1);
                (self.editing, self.settings) = (None, Some(Page { row, ..page }));
            }
            MouseEventKind::ScrollDown => {
                let row = (page.row + 1).min(last);
                (self.editing, self.settings) = (None, Some(Page { row, ..page }));
            }
            MouseEventKind::Down(MouseButton::Left) => {
                let Some(hit) = find(&self.set_hits, Position::new(m.column, m.row)) else {
                    return;
                };
                self.editing = None;
                let to = |row: usize| Page { row, ..page };
                match hit {
                    Hit::Tab(tab) => self.settings = Some(Page { tab, row: 0 }),
                    Hit::Row(i) => self.settings = Some(to(i)),
                    Hit::Act(i) => {
                        self.settings = Some(to(i));
                        self.settings_act(to(i), 0);
                    }
                    Hit::Step(i, d) => {
                        self.settings = Some(to(i));
                        self.settings_act(to(i), d);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn on_mouse(&mut self, m: MouseEvent) {
        if m.kind == MouseEventKind::Moved {
            self.hover = Some(Position::new(m.column, m.row));
            return;
        }
        if let Some(page) = self.settings {
            self.on_settings_mouse(m, page);
            return;
        }
        if self.viewer.is_some() || self.video_full {
            if m.kind == MouseEventKind::Down(MouseButton::Left) {
                self.viewer = None;
                self.video_full = false;
            }
            return;
        }
        let pos = Position::new(m.column, m.row);
        match m.kind {
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(d) = self.drag.clone() {
                    self.drag_to(&d, pos);
                } else if let Some((a, _)) = self.selection {
                    self.selection = Some((a, clamp_to(self.chat_rect, pos)));
                }
                return;
            }
            MouseEventKind::Up(MouseButton::Left) => {
                if let Some(d) = self.drag.take() {
                    if let Drag::Move(name) = d {
                        self.drop_panel(&name, pos);
                    }
                    self.save();
                } else if let Some((a, b)) = self.selection.take()
                    && a != b
                {
                    let text = selected_text(&self.screen, self.chat_rect, a, b);
                    if !text.trim().is_empty() {
                        copy_osc52(&text);
                        self.toast(format!("copied {} characters", text.chars().count()));
                    }
                }
                return;
            }
            _ => {}
        }
        // An open popup takes each click, so nothing behind it gets one.
        if self.popup_open() {
            if m.kind == MouseEventKind::Down(MouseButton::Left) {
                self.hint = None;
                self.click_popup(pos);
            }
            return;
        }
        if m.kind == MouseEventKind::Down(MouseButton::Left) {
            if let Some(name) = find(&self.closers, pos) {
                self.close_panel(&name);
                return;
            }
            if let Some(d) = find(&self.edges, pos) {
                self.drag = Some(d);
                return;
            }
        }
        // The tabs of the pages, and nicks and buffers on the stats pages, work on each page.
        if m.kind == MouseEventKind::Down(MouseButton::Left)
            && let Some(t) = find(&self.hits, pos)
            && matches!(t, Target::View(_) | Target::Nick(_) | Target::Buffer(_))
        {
            self.open_target(t, false);
            return;
        }
        if self.daily.is_some() {
            return;
        }
        // The wheel over a panel scrolls the panel, not the chat.
        let up = m.kind == MouseEventKind::ScrollUp;
        if (up || m.kind == MouseEventKind::ScrollDown)
            && let Some(key) = find(&self.scroll_rects, pos)
        {
            let step = if key == "gallery" { 4 } else { 1 };
            let v = self.panel_scroll.entry(key).or_insert(0);
            *v = if up {
                v.saturating_sub(step)
            } else {
                *v + step
            };
            return;
        }
        if self.gallery {
            if m.kind == MouseEventKind::Down(MouseButton::Left)
                && let Some(t) = find(&self.hits, pos)
            {
                self.open_target(t, false);
            }
            return;
        }
        if let Some(p) = self.profile.as_mut() {
            match m.kind {
                MouseEventKind::ScrollUp => p.scroll += 3,
                MouseEventKind::ScrollDown => p.scroll = p.scroll.saturating_sub(3),
                MouseEventKind::Down(MouseButton::Left) => {
                    if let Some(tab) = find(&self.tab_hits, pos) {
                        p.tab = tab;
                    } else if let Some(t) = find(&self.hits, pos) {
                        self.open_target(t, false);
                    }
                }
                _ => {}
            }
            return;
        }
        match m.kind {
            MouseEventKind::ScrollUp => self.scroll += 3,
            MouseEventKind::ScrollDown => self.scroll = self.scroll.saturating_sub(3),
            MouseEventKind::Down(MouseButton::Right) if self.chat_rect.contains(pos) => {
                let line = self.line_at(m.row).zip(self.buffer());
                if let Some((i, b)) = line {
                    copy_osc52(&b.lines[i].message);
                    self.toast("copied the message");
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                self.hint = None;
                let target = self
                    .hits
                    .iter()
                    .find(|(r, _)| r.contains(pos))
                    .map(|(_, t)| t.clone());
                let nick = self
                    .nick_hits
                    .iter()
                    .find(|(r, _)| r.contains(pos))
                    .map(|(_, n)| n.clone());
                let buffer = self
                    .buffer_hits
                    .iter()
                    .find(|(r, _)| r.contains(pos))
                    .map(|(_, n)| n.clone());
                if let Some(t) = target {
                    self.open_target(t, false);
                } else if let Some(n) = nick {
                    self.open_profile(n);
                } else if let Some(name) = buffer {
                    self.select(name);
                } else if self.jump_rect.is_some_and(|r| r.contains(pos)) {
                    self.scroll = 0;
                } else if self.chat_rect.contains(pos) {
                    self.selection = Some((pos, pos));
                    let now = std::time::Instant::now();
                    let double = self
                        .last_click
                        .replace((pos, now))
                        .is_some_and(|(p, t)| p == pos && (now - t).as_millis() < 400);
                    if double && let Some(i) = self.line_at(m.row) {
                        self.reply_to(i);
                    }
                }
            }
            _ => {}
        }
    }

    fn click_popup(&mut self, pos: Position) {
        if self.search.is_some() {
            match self.menu_rect {
                Some(r) if r.contains(pos) => {
                    self.go_hit(self.menu_skip + ((pos.y - r.y) / 2) as usize)
                }
                _ => self.search = None,
            }
            return;
        }
        if self.switcher.is_some() {
            match self.menu_rect {
                Some(r) if r.contains(pos) => {
                    let i = (pos.y - r.y) as usize;
                    let name = self.switcher_hits().get(i).map(|b| b.full_name.clone());
                    self.switcher = None;
                    if let Some(name) = name {
                        self.select(name);
                    }
                }
                _ => self.switcher = None,
            }
            return;
        }
        if self.theme_picker.is_some() {
            if let Some(r) = self.menu_rect
                && r.contains(pos)
            {
                theme::select(self.menu_skip + (pos.y - r.y) as usize);
                self.keep_theme();
            }
            return;
        }
        if self.topic_view {
            if self.info_rect.is_some_and(|r| r.contains(pos)) {
                if self.topic_edit.is_none() {
                    self.start_topic_edit();
                }
            } else {
                self.topic_edit = None;
                self.topic_view = false;
            }
            return;
        }
        if self.link_info.is_some() {
            match find(&self.info_hits, pos) {
                Some(h) => self.info_act(h),
                None if self.info_rect.is_some_and(|r| r.contains(pos)) => {}
                None => self.link_info = None,
            }
            return;
        }
        if self.menu {
            match self.menu_rect {
                Some(r) if r.contains(pos) => self.menu_action((pos.y - r.y) as usize),
                _ => self.menu = false,
            }
        }
    }

    fn close_panel(&mut self, name: &str) {
        if name == "gallery:open" {
            self.gallery = true;
            return;
        }
        if name == "gallery" {
            self.gallery = false;
            return;
        }
        if name == "reply" {
            self.reply = None;
            return;
        }
        if name == "profile" {
            self.profile = None;
            return;
        }
        if name == "daily" {
            self.daily = None;
            return;
        }
        if name == "list" {
            self.ui.buffer_list = false;
        } else {
            self.ui.panels.retain(|p| p != name);
        }
        self.toast(format!("{name} hidden: F1 shows it again"));
        self.save();
    }

    fn drag_to(&mut self, d: &Drag, pos: Position) {
        let body = self.body;
        match d {
            Drag::List => {
                self.ui.list_width = pos.x.saturating_sub(body.x).max(16).min(body.width / 3);
            }
            Drag::Side => {
                self.ui.side_width = body
                    .right()
                    .saturating_sub(pos.x + 1)
                    .max(28)
                    .min(body.width * 6 / 10);
            }
            Drag::Panel(i) => {
                let (Some((a, an)), Some((b, bn))) = (
                    self.panel_rects.get(*i).cloned(),
                    self.panel_rects.get(i + 1).cloned(),
                ) else {
                    return;
                };
                // The sizes become the rows of each panel now, so only these two change.
                for (r, n) in &self.panel_rects {
                    self.ui.panel_sizes.insert(n.clone(), r.height);
                }
                let total = a.height + b.height;
                if total < 6 {
                    return;
                }
                let top = pos.y.saturating_sub(a.y).clamp(3, total.saturating_sub(3));
                self.ui.panel_sizes.insert(an, top);
                self.ui.panel_sizes.insert(bn, total - top);
            }
            Drag::Move(_) => {}
            Drag::Gutter => {
                let x = pos.x.saturating_sub(self.chat_rect.x);
                let w = match self.ui.style {
                    MsgStyle::Classic if self.ui.timestamps => x.saturating_sub(6),
                    MsgStyle::Classic => x,
                    _ => x + 1,
                };
                if self.side_shown {
                    self.ui.nick_width = w.clamp(3, 20);
                } else {
                    self.ui.nick_width_full = w.clamp(3, 20);
                }
            }
        }
    }

    // A panel dropped on another panel takes its place.
    fn drop_panel(&mut self, name: &str, pos: Position) {
        let Some(target) = find(&self.panel_rects, pos) else {
            return;
        };
        let p = &mut self.ui.panels;
        if let (Some(a), Some(b)) = (
            p.iter().position(|x| x == name),
            p.iter().position(|x| *x == target),
        ) {
            p.swap(a, b);
        }
    }
}

fn clamp_to(r: Rect, p: Position) -> Position {
    Position::new(
        p.x.clamp(r.x, r.right().saturating_sub(1)),
        p.y.clamp(r.y, r.bottom().saturating_sub(1)),
    )
}

// The cells from a to b in reading order, inside area, as a terminal selects: the first row from
// a, the full rows between, the last row up to b. The ends of the rows lose their spaces.
pub fn selected_text(
    screen: &ratatui::buffer::Buffer,
    area: Rect,
    a: Position,
    b: Position,
) -> String {
    let (a, b) = if (a.y, a.x) <= (b.y, b.x) {
        (a, b)
    } else {
        (b, a)
    };
    let mut rows = Vec::new();
    for y in a.y..=b.y {
        let x0 = if y == a.y { a.x } else { area.x };
        let x1 = if y == b.y { b.x + 1 } else { area.right() };
        let mut row = String::new();
        let mut x = x0;
        while x < x1 {
            let Some(c) = screen.cell(Position::new(x, y)) else {
                break;
            };
            row.push_str(c.symbol());
            // A wide symbol covers the cells after it.
            x += ratatui::buffer::CellWidth::cell_width(c).max(1);
        }
        rows.push(row.trim_end().to_string());
    }
    rows.join("\n")
}

pub(super) fn find<T: Clone>(list: &[(Rect, T)], pos: Position) -> Option<T> {
    list.iter()
        .find(|(r, _)| r.contains(pos))
        .map(|(_, t)| t.clone())
}
