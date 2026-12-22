// The keys: on_key gives each key to the popup or the page that is open, else to the chat.
use super::*;

impl App {
    fn on_video_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => self.quit = true,
            KeyCode::Char(' ') | KeyCode::Char('p') => {
                if let Some(p) = self.player.as_mut() {
                    p.toggle_pause();
                }
            }
            KeyCode::Char('m') => {
                if let Some(p) = &self.player {
                    video::open_mpv(&p.url);
                }
                self.stop_video();
            }
            KeyCode::Char('o') => {
                if let Some(p) = &self.player {
                    xdg_open(&p.url);
                }
            }
            KeyCode::Char('q') => self.stop_video(),
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('f') => self.video_full = false,
            _ => {}
        }
    }

    fn on_menu_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => self.quit = true,
            KeyCode::Esc | KeyCode::F(10) => self.menu = false,
            KeyCode::Char(c) => {
                let n = MENU.len();
                if let Some(i) = (0..n).position(|i| hint_label(i, n) == c.to_string()) {
                    self.menu_action(i);
                }
            }
            _ => {}
        }
    }

    fn on_profile_key(&mut self, k: KeyEvent) {
        let Some(p) = self.profile.as_mut() else {
            return;
        };
        let nick = p.nick.clone();
        let n = PROFILE_TABS.len();
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        match k.code {
            KeyCode::Char('c') if ctrl => self.quit = true,
            KeyCode::Char('o') if ctrl => self.hint = Some(String::new()),
            KeyCode::Tab | KeyCode::Right => p.tab = (p.tab + 1) % n,
            KeyCode::BackTab | KeyCode::Left => p.tab = (p.tab + n - 1) % n,
            KeyCode::Up => p.scroll += 1,
            KeyCode::Down => p.scroll = p.scroll.saturating_sub(1),
            KeyCode::PageUp => p.scroll += 10,
            KeyCode::PageDown => p.scroll = p.scroll.saturating_sub(10),
            KeyCode::Char('l') => {
                self.nick_filter = Some(nick);
                self.profile = None;
            }
            // A private conversation. A draft in the input stays.
            KeyCode::Char('d') => {
                self.profile = None;
                let draft = std::mem::replace(&mut self.input, format!("/query {nick}"));
                self.submit();
                self.input = draft;
                self.cursor = self.input.chars().count();
            }
            KeyCode::Char('m') => {
                let text = if self.input.is_empty() {
                    format!("{nick}: ")
                } else {
                    format!("{nick} ")
                };
                let at = self.byte_at(self.cursor);
                self.input.insert_str(at, &text);
                self.cursor += text.chars().count();
                self.comp = None;
                self.profile = None;
            }
            KeyCode::Esc | KeyCode::Char('q') => self.profile = None,
            _ => {}
        }
    }

    fn on_picker_key(&mut self, k: KeyEvent, original: usize) {
        let n = theme::all().len();
        let i = theme::index();
        match k.code {
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => self.quit = true,
            KeyCode::Up | KeyCode::Char('k') => theme::select((i + n - 1) % n),
            KeyCode::Down | KeyCode::Char('j') => theme::select((i + 1) % n),
            KeyCode::Enter | KeyCode::Char(' ') => self.keep_theme(),
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::F(6) => {
                theme::select(original);
                self.theme_picker = None;
            }
            _ => {}
        }
    }

    fn on_search_key(&mut self, k: KeyEvent) {
        let n = self.search_hits().len().max(1);
        let Some(s) = self.search.as_mut() else {
            return;
        };
        match k.code {
            KeyCode::Char('c') if ctrl_of(&k) => self.quit = true,
            KeyCode::Esc => self.search = None,
            KeyCode::Char('f') if ctrl_of(&k) => self.search = None,
            KeyCode::Tab => {
                s.all = !s.all;
                s.sel = 0;
            }
            KeyCode::Up => s.sel = (s.sel + n - 1) % n,
            KeyCode::Down => s.sel = (s.sel + 1) % n,
            KeyCode::Backspace => {
                s.query.pop();
                s.sel = 0;
            }
            KeyCode::Char(c) => {
                s.query.push(c);
                s.sel = 0;
            }
            KeyCode::Enter => {
                let sel = s.sel;
                self.go_hit(sel);
            }
            _ => {}
        }
    }

    fn on_switcher_key(&mut self, k: KeyEvent) {
        let n = self.switcher_hits().len();
        let Some(sw) = self.switcher.as_mut() else {
            return;
        };
        match k.code {
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => self.quit = true,
            KeyCode::Esc => self.switcher = None,
            KeyCode::Char('k') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                self.switcher = None
            }
            KeyCode::Up => sw.sel = (sw.sel + n.max(1) - 1) % n.max(1),
            KeyCode::Down | KeyCode::Tab => sw.sel = (sw.sel + 1) % n.max(1),
            KeyCode::Backspace => {
                sw.query.pop();
                sw.sel = 0;
            }
            KeyCode::Char(c) => {
                sw.query.push(c);
                sw.sel = 0;
            }
            KeyCode::Enter => {
                let sel = sw.sel;
                let name = self.switcher_hits().get(sel).map(|b| b.full_name.clone());
                self.switcher = None;
                if let Some(name) = name {
                    self.select(name);
                }
            }
            _ => {}
        }
    }

    fn on_viewer_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => self.quit = true,
            KeyCode::Char('o') => {
                if let Some(v) = &self.viewer {
                    xdg_open(&v.url);
                }
            }
            KeyCode::Left | KeyCode::Char('h') => self.step_image(-1),
            KeyCode::Right | KeyCode::Char('l') => self.step_image(1),
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::Char(' ') => {
                self.viewer = None
            }
            _ => {}
        }
    }

    fn on_hint_key(&mut self, k: KeyEvent, mut typed: String) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        self.hint = None;
        match k.code {
            KeyCode::Char('c') if ctrl => self.quit = true,
            KeyCode::Char('o') if ctrl => self.open_link(),
            KeyCode::Enter => self.open_link(),
            KeyCode::Backspace => {
                typed.pop();
                self.hint = Some(typed);
            }
            KeyCode::Char(c) if c.is_ascii_alphabetic() && !ctrl => {
                typed.push(c.to_ascii_lowercase());
                let n = self.hint_targets.len();
                let labels: Vec<String> = (0..n).map(|i| hint_label(i, n)).collect();
                if let Some(i) = labels.iter().position(|l| *l == typed) {
                    let t = self.hint_targets[i].clone();
                    self.open_target(t, c.is_ascii_uppercase());
                } else if labels.iter().any(|l| l.starts_with(&typed)) {
                    self.hint = Some(typed);
                }
            }
            _ => {}
        }
    }

    pub fn on_key(&mut self, k: KeyEvent) {
        if k.kind != KeyEventKind::Press {
            return;
        }
        if let Some(page) = self.settings
            && self.editing.is_some()
        {
            self.on_edit_key(k, page);
            return;
        }
        if let Some(page) = self.settings {
            if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                self.quit = true;
            }
            self.on_settings_key(k, page);
            return;
        }
        if self.viewer.is_some() {
            self.on_viewer_key(k);
            return;
        }
        if self.video_full {
            self.on_video_key(k);
            return;
        }
        if self.switcher.is_some() {
            self.on_switcher_key(k);
            return;
        }
        if self.search.is_some() {
            self.on_search_key(k);
            return;
        }
        if let Some(original) = self.theme_picker {
            self.on_picker_key(k, original);
            return;
        }
        if self.menu {
            self.on_menu_key(k);
            return;
        }
        if self.link_info.is_some() {
            let jumps = self.info_posts.clone();
            match k.code {
                KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.quit = true
                }
                KeyCode::Char('o') | KeyCode::Enter => self.info_act(InfoHit::Open),
                KeyCode::Char('y') => self.info_act(InfoHit::Copy),
                KeyCode::Char('j') => {
                    if let Some(h) = jumps.into_iter().next() {
                        self.info_act(h);
                    }
                }
                KeyCode::Char(c @ '1'..='9') => {
                    if let Some(h) = jumps.into_iter().nth(c as usize - '1' as usize) {
                        self.info_act(h);
                    }
                }
                KeyCode::Esc | KeyCode::Char('q') => self.link_info = None,
                _ => {}
            }
            return;
        }
        if self.topic_view {
            if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                self.quit = true;
                return;
            }
            let ready = self.ready();
            if let Some((text, cur)) = self.topic_edit.as_mut() {
                let at = |s: &str, c: usize| s.char_indices().nth(c).map_or(s.len(), |(i, _)| i);
                let n = text.chars().count();
                match k.code {
                    KeyCode::Enter => {
                        if !ready {
                            self.toast("not connected, the topic is not sent");
                            return;
                        }
                        let topic = match text.trim() {
                            "" => "-delete".to_string(),
                            t => t.to_string(),
                        };
                        // The channel goes first, as a topic can start with the name of another.
                        if let Some(b) = self.buffer() {
                            self.send(format!("input {} /topic {} {topic}", b.ptr, b.channel));
                        }
                        self.toast("topic sent".to_string());
                        self.topic_edit = None;
                        self.topic_view = false;
                    }
                    KeyCode::Esc => self.topic_edit = None,
                    KeyCode::Left => *cur = cur.saturating_sub(1),
                    KeyCode::Right => *cur = (*cur + 1).min(n),
                    KeyCode::Home => *cur = 0,
                    KeyCode::End => *cur = n,
                    KeyCode::Backspace if *cur > 0 => {
                        let i = at(text, *cur - 1);
                        text.remove(i);
                        *cur -= 1;
                    }
                    KeyCode::Delete if *cur < n => {
                        let i = at(text, *cur);
                        text.remove(i);
                    }
                    KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                        text.clear();
                        *cur = 0;
                    }
                    KeyCode::Char(c)
                        if !k
                            .modifiers
                            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                    {
                        let i = at(text, *cur);
                        text.insert(i, c);
                        *cur += 1;
                    }
                    _ => {}
                }
                return;
            }
            if k.code == KeyCode::Char('e') {
                self.start_topic_edit();
                return;
            }
            self.topic_view = false;
            return;
        }
        if let Some(back) = self.daily {
            let n = self.buffer().map_or(0, |b| crate::daily::days(b).len());
            match k.code {
                KeyCode::Char('c') if ctrl_of(&k) => self.quit = true,
                KeyCode::Left | KeyCode::Char('h') => {
                    self.daily = Some((back + 1).min(n.saturating_sub(1)))
                }
                KeyCode::Right | KeyCode::Char('l') => self.daily = Some(back.saturating_sub(1)),
                KeyCode::Esc | KeyCode::Char('q') | KeyCode::F(7) => self.daily = None,
                _ => {}
            }
            return;
        }
        if self.gallery && self.hint.is_none() {
            let v = self.panel_scroll.entry("gallery".to_string()).or_insert(0);
            match k.code {
                KeyCode::Char('c') if ctrl_of(&k) => self.quit = true,
                KeyCode::Char('o') if ctrl_of(&k) => self.hint = Some(String::new()),
                KeyCode::Esc | KeyCode::Char('q') => self.gallery = false,
                KeyCode::Char('g') if k.modifiers.contains(KeyModifiers::ALT) => {
                    self.gallery = false
                }
                KeyCode::Up => *v = v.saturating_sub(4),
                KeyCode::Down => *v += 4,
                KeyCode::PageUp => *v = v.saturating_sub(16),
                KeyCode::PageDown => *v += 16,
                _ => {}
            }
            return;
        }
        if self.profile.is_some() && self.hint.is_none() {
            self.on_profile_key(k);
            return;
        }
        if let Some(typed) = self.hint.clone() {
            self.on_hint_key(k, typed);
            return;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let page = (self.chat_height / 2).max(1);
        if k.code != KeyCode::Tab {
            self.comp = None;
        }
        match k.code {
            KeyCode::Char('c') if ctrl => self.quit = true,
            KeyCode::Char('n') if ctrl => self.step(1),
            KeyCode::Char('p') if ctrl => self.step(-1),
            KeyCode::Down if alt => self.step(1),
            KeyCode::Up if alt => self.step(-1),
            KeyCode::Char('a') if alt => self.next_active(),
            KeyCode::Char(d @ '0'..='9') if alt => {
                self.select_index((d as usize - '0' as usize + 9) % 10);
            }
            KeyCode::Char('o') if ctrl => self.hint = Some(String::new()),
            KeyCode::F(10) => self.menu = true,
            KeyCode::Char('g') if alt => self.gallery = true,
            KeyCode::Char('k') if ctrl => self.switcher = Some(Switcher::default()),
            KeyCode::Char('f') if ctrl => self.search = Some(Search::default()),
            KeyCode::Up if !alt => self.recall(true),
            KeyCode::Down if !alt => self.recall(false),
            KeyCode::F(6) => self.theme_picker = Some(theme::index()),
            KeyCode::F(8) => self.random_theme(),
            KeyCode::F(7) => self.daily = Some(0),
            KeyCode::Char('u') if alt => self.filter_word(),
            KeyCode::Char('r') if alt => self.reply_older(),
            KeyCode::Esc if self.reply.is_some() => self.reply = None,
            KeyCode::Esc if self.player.is_some() => self.stop_video(),
            KeyCode::Esc => self.nick_filter = None,
            KeyCode::Char('v') if alt => {
                if let Some(url) = self.player.as_ref().map(|p| p.url.clone()) {
                    self.play(&url);
                }
            }
            KeyCode::Char('p') if alt => {
                if let Some(p) = self.player.as_mut() {
                    p.toggle_pause();
                }
            }
            KeyCode::Char('h') if alt => self.hide_current(),
            KeyCode::F(1) => {
                self.notice = None;
                self.settings = Some(Page::default());
            }
            KeyCode::F(2) => self.flip(|u| &mut u.side_panels),
            KeyCode::F(3) => self.flip(|u| &mut u.buffer_list),
            KeyCode::F(4) => self.flip(|u| &mut u.minimal),
            KeyCode::F(5) => self.flip(|u| &mut u.stats),
            KeyCode::PageUp => self.scroll += page,
            KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(page),
            KeyCode::Enter => self.submit(),
            KeyCode::Tab => self.complete(),
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.input.chars().count()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::Char('a') if ctrl => self.cursor = 0,
            KeyCode::End => self.cursor = self.input.chars().count(),
            KeyCode::Char('e') if ctrl => self.cursor = self.input.chars().count(),
            KeyCode::Char('u') if ctrl => {
                let at = self.byte_at(self.cursor);
                self.input.drain(..at);
                self.cursor = 0;
            }
            KeyCode::Char('w') if ctrl => {
                let end = self.byte_at(self.cursor);
                let start = self.input[..end].trim_end().rfind(' ').map_or(0, |i| i + 1);
                self.cursor -= self.input[start..end].chars().count();
                self.input.drain(start..end);
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                let at = self.byte_at(self.cursor);
                self.input.remove(at);
            }
            KeyCode::Delete if self.cursor < self.input.chars().count() => {
                let at = self.byte_at(self.cursor);
                self.input.remove(at);
            }
            KeyCode::Char(c) if !ctrl && !alt => {
                let at = self.byte_at(self.cursor);
                self.input.insert(at, c);
                self.cursor += 1;
                if c == ':' {
                    self.emoji_code();
                }
            }
            _ => {}
        }
    }
}

fn ctrl_of(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::CONTROL)
}
