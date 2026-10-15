use std::process::{Command, Stdio};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use tokio::sync::mpsc::UnboundedSender;

use crate::model::{Buffer, Effect, State};
use crate::relay::{self, Event};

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
    pub show_side: bool,
    pub quit: bool,
    cmd: UnboundedSender<String>,
}

impl App {
    pub fn new(cmd: UnboundedSender<String>) -> Self {
        Self {
            state: State::default(),
            current: None,
            input: String::new(),
            cursor: 0,
            scroll: 0,
            chat_height: 10,
            conn: Conn::Connecting,
            show_side: true,
            quit: false,
            cmd,
        }
    }

    pub fn buffer(&self) -> Option<&Buffer> {
        let name = self.current.as_deref()?;
        self.state.buffers.iter().find(|b| b.full_name == name)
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
                match self.state.apply(&m, self.current.as_deref()) {
                    Effect::None => {}
                    Effect::RefetchBuffers => self.send(relay::BUFFERS.to_string()),
                    Effect::Resync => {
                        self.state = State::default();
                        relay::sync_commands().into_iter().for_each(|c| self.send(c));
                    }
                }
                if self.buffer().is_none() {
                    let pick = self
                        .state
                        .visible()
                        .find(|b| b.kind == "channel")
                        .or_else(|| self.state.visible().next())
                        .map(|b| b.full_name.clone());
                    if let Some(name) = pick {
                        self.select(name);
                    }
                }
            }
        }
    }

    fn select(&mut self, full_name: String) {
        if let Some(b) = self.state.buffers.iter_mut().find(|b| b.full_name == full_name) {
            b.unread = 0;
            b.highlights = 0;
        }
        self.current = Some(full_name);
        self.scroll = 0;
    }

    fn select_index(&mut self, i: usize) {
        let name = self.state.visible().nth(i).map(|b| b.full_name.clone());
        if let Some(name) = name {
            self.select(name);
        }
    }

    fn step(&mut self, delta: isize) {
        let names: Vec<&str> = self.state.visible().map(|b| b.full_name.as_str()).collect();
        if names.is_empty() {
            return;
        }
        let pos = names.iter().position(|n| Some(*n) == self.current.as_deref()).unwrap_or(0);
        let next = (pos as isize + delta).rem_euclid(names.len() as isize) as usize;
        self.select(names[next].to_string());
    }

    fn next_active(&mut self) {
        let pick = self
            .state
            .visible()
            .filter(|b| b.highlights > 0)
            .chain(self.state.visible().filter(|b| b.unread > 0))
            .next()
            .map(|b| b.full_name.clone());
        if let Some(name) = pick {
            self.select(name);
        }
    }

    fn byte_at(&self, cursor: usize) -> usize {
        self.input.char_indices().nth(cursor).map_or(self.input.len(), |(i, _)| i)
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
            .and_then(|b| b.nicks.iter().find(|n| n.name.to_lowercase().starts_with(&word)))
            .map(|n| n.name.clone())
        else {
            return;
        };
        let suffix = if start == 0 { ": " } else { " " };
        self.input.replace_range(start..end, &format!("{nick}{suffix}"));
        self.cursor = self.input[..start].chars().count() + nick.chars().count() + suffix.len();
    }

    fn open_link(&self) {
        let url = self.buffer().and_then(|b| {
            b.lines.iter().rev().find_map(|l| l.urls.last().map(|r| l.message[r.clone()].to_string()))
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

    pub fn on_key(&mut self, k: KeyEvent) {
        if k.kind != KeyEventKind::Press {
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
            KeyCode::F(2) => self.show_side = !self.show_side,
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
