use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::Result;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind,
};
use ratatui_image::picker::Picker;
use tokio::sync::mpsc::UnboundedSender;

use crate::config::{self, UiConfig};
use crate::model::{Buffer, Effect, State};
use crate::preview::{self, Cache, Fetch, Fetched, Preview};
use crate::relay::{self, Event};

pub const TOGGLES: [(&str, &str); 6] = [
    ("minimal: chat and input only", "F4"),
    ("buffer list", "F3"),
    ("nicks and links", "F2"),
    ("stat row", ""),
    ("timestamps", ""),
    ("joins, parts and quits", ""),
];

pub enum Conn {
    Connecting,
    Up(String),
    Down(String),
}

pub struct App {
    pub state: State,
    pub current: Option<String>,
    pub input: String,
    pub cursor: usize,
    pub scroll: usize,
    pub chat_height: usize,
    pub conn: Conn,
    pub ui: UiConfig,
    pub settings: Option<usize>,
    pub notice: Option<String>,
    pub quit: bool,
    pub previews: Cache,
    pub visible_urls: Vec<String>,
    config_path: PathBuf,
    cmd: UnboundedSender<String>,
    picker: Picker,
    http: reqwest::Client,
    images: UnboundedSender<Fetched>,
}

impl App {
    pub fn new(
        cmd: UnboundedSender<String>,
        ui: UiConfig,
        config_path: PathBuf,
        picker: Picker,
        http: reqwest::Client,
        images: UnboundedSender<Fetched>,
    ) -> Self {
        Self {
            state: State::default(),
            current: None,
            input: String::new(),
            cursor: 0,
            scroll: 0,
            chat_height: 10,
            conn: Conn::Connecting,
            ui,
            settings: None,
            notice: None,
            quit: false,
            previews: Cache::default(),
            visible_urls: Vec::new(),
            config_path,
            cmd,
            picker,
            http,
            images,
        }
    }

    pub fn buffer(&self) -> Option<&Buffer> {
        let name = self.current.as_deref()?;
        self.state.buffers.iter().find(|b| b.full_name == name)
    }

    pub fn shown(&self) -> impl Iterator<Item = &Buffer> + '_ {
        self.state
            .visible()
            .filter(|b| !self.ui.hidden_buffers.contains(&b.full_name))
    }

    fn send(&self, cmd: String) {
        let _ = self.cmd.send(cmd);
    }

    pub fn on_relay(&mut self, ev: Event) {
        match ev {
            Event::Connected(version) => {
                self.conn = Conn::Up(version);
                self.state = State::default();
            }
            Event::Down(reason) => self.conn = Conn::Down(reason),
            Event::Message(m) => {
                match self
                    .state
                    .apply(&m, self.current.as_deref(), &self.ui.ignored_nicks)
                {
                    Effect::None => {}
                    Effect::RefetchBuffers => self.send(relay::BUFFERS.to_string()),
                    Effect::Resync => {
                        self.state = State::default();
                        relay::sync_commands()
                            .into_iter()
                            .for_each(|c| self.send(c));
                    }
                }
                if self.buffer().is_none() {
                    let pick = self
                        .shown()
                        .find(|b| b.kind == "channel")
                        .or_else(|| self.shown().next())
                        .map(|b| b.full_name.clone());
                    if let Some(name) = pick {
                        self.select(name);
                    }
                }
            }
        }
    }

    pub fn request_previews(&mut self) {
        let Some(b) = self.buffer() else {
            return;
        };
        for url in preview::wanted(b, &self.visible_urls, &self.previews) {
            self.previews.insert(url.clone(), Preview::Loading);
            preview::spawn(self.http.clone(), url, self.images.clone());
        }
    }

    pub fn on_preview(&mut self, url: String, res: Result<Fetch>) {
        let p = match res {
            Ok(Fetch::Image(img)) => {
                let rows = preview::image_rows(img.width(), img.height(), self.picker.font_size());
                Preview::Image(Box::new(self.picker.new_resize_protocol(img)), rows)
            }
            Ok(Fetch::Card(c)) => Preview::Card(c),
            Ok(Fetch::Other) => Preview::Skip,
            Err(_) => Preview::Failed,
        };
        self.previews.insert(url, p);
    }

    fn select(&mut self, full_name: String) {
        if let Some(b) = self
            .state
            .buffers
            .iter_mut()
            .find(|b| b.full_name == full_name)
        {
            b.unread = 0;
            b.highlights = 0;
        }
        self.current = Some(full_name);
        self.scroll = 0;
    }

    fn select_index(&mut self, i: usize) {
        let name = self.shown().nth(i).map(|b| b.full_name.clone());
        if let Some(name) = name {
            self.select(name);
        }
    }

    fn step(&mut self, delta: isize) {
        let names: Vec<&str> = self.shown().map(|b| b.full_name.as_str()).collect();
        if names.is_empty() {
            return;
        }
        let pos = names
            .iter()
            .position(|n| Some(*n) == self.current.as_deref())
            .unwrap_or(0);
        let next = (pos as isize + delta).rem_euclid(names.len() as isize) as usize;
        self.select(names[next].to_string());
    }

    fn next_active(&mut self) {
        let pick = self
            .shown()
            .filter(|b| b.highlights > 0)
            .chain(self.shown().filter(|b| b.unread > 0))
            .next()
            .map(|b| b.full_name.clone());
        if let Some(name) = pick {
            self.select(name);
        }
    }

    fn save(&mut self) {
        self.notice = Some(match config::save_ui(&self.config_path, &self.ui) {
            Ok(()) => format!("saved to {}", self.config_path.display()),
            // A config generated by Nix is a read-only file in the store.
            Err(e)
                if e.downcast_ref::<std::io::Error>().is_some_and(|e| {
                    matches!(
                        e.kind(),
                        ErrorKind::ReadOnlyFilesystem | ErrorKind::PermissionDenied
                    )
                }) =>
            {
                "config is read-only, change kept until exit".to_string()
            }
            Err(e) => format!("save failed: {e:#}"),
        });
    }

    pub fn toggle_value(&self, i: usize) -> bool {
        let u = &self.ui;
        [
            u.minimal,
            u.buffer_list,
            u.side_panels,
            u.stats,
            u.timestamps,
            u.joins_parts,
        ][i]
    }

    fn toggle(&mut self, i: usize) {
        let u = &mut self.ui;
        let v = [
            &mut u.minimal,
            &mut u.buffer_list,
            &mut u.side_panels,
            &mut u.stats,
            &mut u.timestamps,
            &mut u.joins_parts,
        ]
        .into_iter()
        .nth(i)
        .unwrap();
        *v = !*v;
        self.save();
    }

    pub fn settings_buffers(&self) -> Vec<&Buffer> {
        self.state.visible().collect()
    }

    fn set_hidden(&mut self, full_name: &str, hidden: bool) {
        self.ui.hidden_buffers.retain(|n| n != full_name);
        if hidden {
            self.ui.hidden_buffers.push(full_name.to_string());
        }
        self.save();
    }

    fn hide_current(&mut self) {
        let Some(name) = self.current.clone() else {
            return;
        };
        let pos = self.shown().position(|b| b.full_name == name).unwrap_or(0);
        self.set_hidden(&name, true);
        let next = self
            .shown()
            .map(|b| b.full_name.clone())
            .collect::<Vec<_>>();
        if let Some(n) = next.get(pos.min(next.len().saturating_sub(1))) {
            self.select(n.clone());
        }
    }

    fn on_settings_key(&mut self, k: KeyEvent, cursor: usize) {
        let rows = TOGGLES.len() + self.settings_buffers().len();
        match k.code {
            KeyCode::Esc | KeyCode::F(1) | KeyCode::Char('q') => self.settings = None,
            KeyCode::Up | KeyCode::Char('k') => self.settings = Some(cursor.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => {
                self.settings = Some((cursor + 1).min(rows.saturating_sub(1)))
            }
            KeyCode::Enter | KeyCode::Char(' ') if cursor < TOGGLES.len() => self.toggle(cursor),
            KeyCode::Enter | KeyCode::Char(' ') => {
                let b = self.settings_buffers()[cursor - TOGGLES.len()];
                let name = b.full_name.clone();
                let hidden = !self.ui.hidden_buffers.contains(&name);
                self.set_hidden(&name, hidden);
            }
            _ => {}
        }
    }

    fn byte_at(&self, cursor: usize) -> usize {
        self.input
            .char_indices()
            .nth(cursor)
            .map_or(self.input.len(), |(i, _)| i)
    }

    fn submit(&mut self) {
        let text = std::mem::take(&mut self.input);
        self.cursor = 0;
        self.scroll = 0;
        if text.trim().is_empty() {
            return;
        }
        if text.trim() == "/quit" {
            self.quit = true;
            return;
        }
        if let Some(b) = self.buffer() {
            self.send(format!("input {} {}", b.ptr, text));
        }
    }

    fn complete(&mut self) {
        let end = self.byte_at(self.cursor);
        let start = self.input[..end].rfind(' ').map_or(0, |i| i + 1);
        let word = self.input[start..end].to_lowercase();
        if word.is_empty() {
            return;
        }
        let Some(nick) = self
            .buffer()
            .and_then(|b| {
                b.nicks
                    .iter()
                    .find(|n| n.name.to_lowercase().starts_with(&word))
            })
            .map(|n| n.name.clone())
        else {
            return;
        };
        let suffix = if start == 0 { ": " } else { " " };
        self.input
            .replace_range(start..end, &format!("{nick}{suffix}"));
        self.cursor = self.input[..start].chars().count() + nick.chars().count() + suffix.len();
    }

    fn open_link(&self) {
        let url = self.buffer().and_then(|b| {
            b.lines
                .iter()
                .rev()
                .find_map(|l| l.urls.last().map(|r| l.message[r.clone()].to_string()))
        });
        if let Some(url) = url {
            let _ = Command::new("xdg-open")
                .arg(url)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    }

    pub fn on_mouse(&mut self, m: MouseEvent) {
        if self.settings.is_some() {
            return;
        }
        match m.kind {
            MouseEventKind::ScrollUp => self.scroll += 3,
            MouseEventKind::ScrollDown => self.scroll = self.scroll.saturating_sub(3),
            _ => {}
        }
    }

    pub fn on_key(&mut self, k: KeyEvent) {
        if k.kind != KeyEventKind::Press {
            return;
        }
        if let Some(cursor) = self.settings {
            if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
                self.quit = true;
            }
            self.on_settings_key(k, cursor);
            return;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);
        let page = (self.chat_height / 2).max(1);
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
            KeyCode::Char('o') if ctrl => self.open_link(),
            KeyCode::Char('h') if alt => self.hide_current(),
            KeyCode::F(1) => {
                self.notice = None;
                self.settings = Some(0);
            }
            KeyCode::F(2) => self.toggle(2),
            KeyCode::F(3) => self.toggle(1),
            KeyCode::F(4) => self.toggle(0),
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
            }
            _ => {}
        }
    }
}
