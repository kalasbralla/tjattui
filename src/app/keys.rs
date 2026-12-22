// The keys: on_key gives each key to the popup or the page that is open, else to the chat.
use super::input::{edit_text, insert_text};
use super::*;

impl App {
    pub fn on_key(&mut self, k: KeyEvent) {
        if k.kind != KeyEventKind::Press {
            return;
        }
        if ctrl(&k) && k.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if k.code == KeyCode::Esc {
            self.esc = Some(std::time::Instant::now());
        }
        if let Some(page) = self.settings {
            if self.editing.is_some() {
                self.on_edit_key(k, page);
            } else {
                self.on_settings_key(k, page);
            }
        } else if self.viewer.is_some() {
            self.on_viewer_key(k);
        } else if self.video_full {
            self.on_video_key(k);
        } else if self.switcher.is_some() {
            self.on_switcher_key(k);
        } else if self.search.is_some() {
            self.on_search_key(k);
        } else if let Some(original) = self.theme_picker {
            self.on_picker_key(k, original);
        } else if self.menu {
            self.on_menu_key(k);
        } else if self.link_info.is_some() {
            self.on_link_key(k);
        } else if self.topic_view {
            self.on_topic_key(k);
        } else if let Some(back) = self.daily {
            self.on_daily_key(k, back);
        } else if let Some(typed) = self.hint.take() {
            self.on_hint_key(k, typed);
        } else if self.gallery {
            self.on_gallery_key(k);
        } else if self.profile.is_some() {
            self.on_profile_key(k);
        } else {
            self.on_chat_key(k);
        }
    }

    fn on_chat_key(&mut self, k: KeyEvent) {
        let (ctrl, alt) = (ctrl(&k), k.modifiers.contains(KeyModifiers::ALT));
        let page = (self.chat_height / 2).max(1);
        if k.code != KeyCode::Tab {
            self.comp = None;
        }
        let before = self.input.clone();
        // Esc and then a digit, as in WeeChat and irssi. A later digit is text.
        let esc = k.code != KeyCode::Esc
            && self.esc.take().is_some_and(|t| t.elapsed().as_secs() < 1)
            && k.modifiers.is_empty();
        match k.code {
            KeyCode::Char('n') if ctrl => self.step(1),
            KeyCode::Char('p') if ctrl => self.step(-1),
            KeyCode::Down if alt => self.step(1),
            KeyCode::Up if alt => self.step(-1),
            KeyCode::Char('a') if alt => self.next_active(),
            KeyCode::Char(d @ '0'..='9') if alt || esc => {
                self.select_number((d as i64 - '0' as i64 + 9) % 10 + 1);
            }
            KeyCode::Char('o') if ctrl => self.hint = Some(String::new()),
            KeyCode::Char('k') if ctrl => self.switcher = Some(Switcher::default()),
            KeyCode::Char('f') if ctrl => self.open_search(Scope::Here),
            KeyCode::Char('l') if alt => self.open_search(Scope::Links),
            KeyCode::Char('g') if alt => self.gallery = true,
            KeyCode::Char('u') if alt => self.filter_word(),
            KeyCode::Char('r') if alt => self.reply_older(),
            KeyCode::Char('h') if alt => self.hide_current(),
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
            KeyCode::F(1) => self.open_settings(),
            KeyCode::F(2) => self.flip(|u| &mut u.side_panels),
            KeyCode::F(3) => self.flip(|u| &mut u.buffer_list),
            KeyCode::F(4) => self.flip(|u| &mut u.minimal),
            KeyCode::F(5) => self.flip(|u| &mut u.stats),
            KeyCode::F(6) => self.theme_picker = Some(theme::index()),
            KeyCode::F(7) => self.daily = Some(0),
            KeyCode::F(8) => self.random_theme(),
            KeyCode::F(10) => self.menu = true,
            KeyCode::Esc if self.reply.is_some() => self.reply = None,
            KeyCode::Esc if self.player.is_some() => self.stop_video(),
            KeyCode::Esc => self.nick_filter = None,
            KeyCode::PageUp => self.scroll += page,
            KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(page),
            KeyCode::Up => self.recall(true),
            KeyCode::Down => self.recall(false),
            KeyCode::Enter if alt || k.modifiers.contains(KeyModifiers::SHIFT) => self.line_break(),
            KeyCode::Enter => self.submit(),
            KeyCode::Tab => self.complete(),
            _ => {
                edit_text(&mut self.input, &mut self.cursor, &k);
                if k.code == KeyCode::Char(':') && !ctrl && !alt {
                    self.emoji_code();
                }
            }
        }
        if self.input != before {
            self.tell_typing();
        }
    }

    fn on_video_key(&mut self, k: KeyEvent) {
        match k.code {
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

    fn on_viewer_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Char('o') => {
                if let Some(v) = &self.viewer {
                    xdg_open(&v.url);
                }
            }
            KeyCode::Left | KeyCode::Char('h') => self.step_image(-1),
            KeyCode::Right | KeyCode::Char('l') => self.step_image(1),
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | ' ') => self.viewer = None,
            _ => {}
        }
    }

    fn on_menu_key(&mut self, k: KeyEvent) {
        match k.code {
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

    fn on_picker_key(&mut self, k: KeyEvent, original: usize) {
        let n = theme::all().len();
        let i = theme::index();
        match k.code {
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
        let Some(scope) = self.search.as_ref().map(|s| s.scope) else {
            return;
        };
        if k.code == KeyCode::Tab {
            return self.open_search(match scope {
                Scope::Here => Scope::All,
                Scope::All => Scope::Links,
                Scope::Links => Scope::Here,
            });
        }
        let n = match scope {
            Scope::Links => self.link_hits().len(),
            _ => self.search_hits().len(),
        }
        .max(1);
        let Some(s) = self.search.as_mut() else {
            return;
        };
        match k.code {
            KeyCode::Esc => self.search = None,
            KeyCode::Char('f') if ctrl(&k) => self.search = None,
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
        let n = self.switcher_hits().len().max(1);
        let Some(s) = self.switcher.as_mut() else {
            return;
        };
        match k.code {
            KeyCode::Esc => self.switcher = None,
            KeyCode::Char('k') if ctrl(&k) => self.switcher = None,
            KeyCode::Up => s.sel = (s.sel + n - 1) % n,
            KeyCode::Down | KeyCode::Tab => s.sel = (s.sel + 1) % n,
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
                self.go_switch(sel);
            }
            _ => {}
        }
    }

    // The popup of a link.
    fn on_link_key(&mut self, k: KeyEvent) {
        let post = |a: &Self, i: usize| a.info_posts.get(i).cloned();
        let hit = match k.code {
            KeyCode::Char('o') | KeyCode::Enter => Some(InfoHit::Open),
            KeyCode::Char('y') => Some(InfoHit::Copy),
            KeyCode::Char('j') => post(self, 0),
            KeyCode::Char(c @ '1'..='9') => post(self, c as usize - '1' as usize),
            KeyCode::Esc | KeyCode::Char('q') => {
                self.link_info = None;
                None
            }
            _ => None,
        };
        if let Some(h) = hit {
            self.info_act(h);
        }
    }

    fn on_topic_key(&mut self, k: KeyEvent) {
        match (self.topic_edit.as_mut(), k.code) {
            (Some(_), KeyCode::Enter) => self.send_topic(),
            (Some(_), KeyCode::Esc) => self.topic_edit = None,
            (Some((text, cursor)), _) => edit_text(text, cursor, &k),
            (None, KeyCode::Char('e')) => self.start_topic_edit(),
            (None, _) => self.topic_view = false,
        }
    }

    fn on_daily_key(&mut self, k: KeyEvent, back: usize) {
        let n = self.buffer().map_or(0, |b| crate::daily::days(b).len());
        match k.code {
            KeyCode::Left | KeyCode::Char('h') => {
                self.daily = Some((back + 1).min(n.saturating_sub(1)));
            }
            KeyCode::Right | KeyCode::Char('l') => self.daily = Some(back.saturating_sub(1)),
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::F(7) => self.daily = None,
            _ => {}
        }
    }

    fn on_gallery_key(&mut self, k: KeyEvent) {
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let v = self.panel_scroll.entry("gallery".to_string()).or_insert(0);
        match k.code {
            KeyCode::Char('o') if ctrl(&k) => self.hint = Some(String::new()),
            KeyCode::Esc | KeyCode::Char('q') => self.gallery = false,
            KeyCode::Char('g') if alt => self.gallery = false,
            KeyCode::Up => *v = v.saturating_sub(4),
            KeyCode::Down => *v += 4,
            KeyCode::PageUp => *v = v.saturating_sub(16),
            KeyCode::PageDown => *v += 16,
            _ => {}
        }
    }

    fn on_profile_key(&mut self, k: KeyEvent) {
        let Some(p) = self.profile.as_mut() else {
            return;
        };
        let nick = p.nick.clone();
        let n = PROFILE_TABS.len();
        match k.code {
            KeyCode::Char('o') if ctrl(&k) => self.hint = Some(String::new()),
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
                let end = if self.input.is_empty() { ": " } else { " " };
                insert_text(&mut self.input, &mut self.cursor, &format!("{nick}{end}"));
                self.comp = None;
                self.profile = None;
            }
            KeyCode::Esc | KeyCode::Char('q') => self.profile = None,
            _ => {}
        }
    }

    // A capital letter opens the target in the browser.
    fn on_hint_key(&mut self, k: KeyEvent, mut typed: String) {
        match k.code {
            KeyCode::Char('o') if ctrl(&k) => self.open_link(),
            KeyCode::Enter => self.open_link(),
            KeyCode::Backspace => {
                typed.pop();
                self.hint = Some(typed);
            }
            KeyCode::Char(c) if c.is_ascii_alphabetic() && !ctrl(&k) => {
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
}

fn ctrl(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::CONTROL)
}
