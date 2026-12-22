use std::collections::{HashMap, HashSet, VecDeque};
use std::io::ErrorKind;
use std::path::PathBuf;

use anyhow::Result;
use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Matcher, Utf32String};
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Position, Rect};
use ratatui_image::FontSize;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::StatefulProtocol;
use tokio::sync::mpsc::UnboundedSender;

use crate::config::{self, MsgStyle, UiConfig};
use crate::model::{Buffer, Effect, FIRST_START, Kind, Line, State};
use crate::preview::{
    self, Cache, Card, CardView, Fetch, Fetched, Preview, VIDEO_COLS, VIDEO_ROWS,
};
use crate::proto::Obj;
use crate::relay::{self, Event};
use crate::settings::{self, Flag, Hit, Page, Value};
use crate::term::{copy_osc52, notify, xdg_open};
use crate::theme;
use crate::ui::Anchor;
use crate::video::{self, FRAME_H, FRAME_W, Player, VideoEvent, VideoMsg};

mod input;
mod keys;
mod media;
mod mouse;
mod options;
#[cfg(test)]
mod tests;

use options::mtime;

pub const MENU: [(&str, &str); 10] = [
    ("settings and keys", "F1"),
    ("sidebar", "F2"),
    ("channel list", "F3"),
    ("minimal mode", "F4"),
    ("dashboard", "F5"),
    ("hints on links", "C-o"),
    ("theme", "F6"),
    ("random theme", "F8"),
    ("daily stats", "F7"),
    ("quit", "C-c"),
];

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Url(String),
    Menu,
    Topic,
    // The fuzzy switcher of buffers (C-k).
    Switcher,
    // The popup with the facts of a link and where it was posted.
    Info(String),
    // A page: chat, gallery or daily.
    View(&'static str),
    Nick(String),
    // A buffer by its full name, else by its short name.
    Buffer(String),
    // A reaction on a message: its id, its nick and the emoji.
    React(Option<String>, String, String),
    // A message of the open buffer, by its time and text.
    Jump(i64, String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum InfoHit {
    Open,
    Copy,
    // A line by its time and text.
    Jump(i64, String),
}

const HINT_KEYS: &str = "asdfghjklqwertyuiopzxcvbnm";

// One letter for each target when they fit, else two letters for each target.
pub fn hint_label(i: usize, n: usize) -> String {
    let k: Vec<char> = HINT_KEYS.chars().collect();
    if n <= k.len() {
        k[i].to_string()
    } else {
        format!("{}{}", k[i / k.len() % k.len()], k[i % k.len()])
    }
}

// The image view. items are the images of the buffer, oldest first, as in a lightbox.
pub struct Viewer {
    pub url: String,
    pub size: (u32, u32),
    pub proto: StatefulProtocol,
    pub items: Vec<String>,
    pub index: usize,
}

// What the left mouse button holds.
#[derive(Debug, Clone, PartialEq)]
pub enum Drag {
    // The edge between the channel list and the chat.
    List,
    // The edge between the chat and the sidebar.
    Side,
    // The gap under the sidebar panel with this index.
    Panel(usize),
    // A sidebar panel, by its title.
    Move(String),
    // The edge between the nick column and the text of the chat.
    Gutter,
}

// The default share of the sidebar for each panel.
pub fn panel_size(ui: &UiConfig, name: &str) -> u16 {
    ui.panel_sizes.get(name).copied().unwrap_or(match name {
        "stats" => 9,
        "nicks" | "mentions" => 20,
        _ => 30,
    })
}

// The page of a nick: its stats, messages, links and images. A narrow window shows one tab.
pub struct Profile {
    pub nick: String,
    pub tab: usize,
    // The rows that the messages are scrolled up.
    pub scroll: usize,
}

pub const PROFILE_TABS: [&str; 3] = ["messages", "links", "images"];

// C-f: a text in the lines of this buffer or of all buffers, or M-l: a part of a link.
#[derive(Default)]
pub struct Search {
    pub query: String,
    pub scope: Scope,
    pub sel: usize,
    // The cards of the links that are only on the disk.
    pub cards: HashMap<String, Card>,
}

#[derive(Default, Clone, Copy, PartialEq)]
pub enum Scope {
    #[default]
    Here,
    All,
    Links,
}

// A link of the search. `at` has the places of the letters that match, counted in graphemes, in
// the title, a space, the address, a space and the nick.
pub struct LinkHit {
    pub url: String,
    pub title: String,
    pub address: String,
    pub video: bool,
    pub full: String,
    pub name: String,
    pub nick: String,
    pub time: i64,
    pub at: Vec<u32>,
}

pub struct SearchHit {
    pub full: String,
    pub name: String,
    pub time: i64,
    pub nick: String,
    pub message: String,
}

// The matches of the last Tab: where they start in the input, the length of the one there now.
pub struct Completion {
    start: usize,
    len: usize,
    choices: Vec<String>,
    idx: usize,
}

#[derive(Default)]
pub struct Switcher {
    pub query: String,
    pub sel: usize,
}

// The message that the input answers.
#[derive(Clone)]
pub struct Reply {
    pub nick: String,
    pub time: i64,
    pub text: String,
    // Without an id (no IRCv3 tags on this network) the answer is only "<nick>: <text>".
    pub id: Option<String>,
}

struct Pending {
    // The pointer of the buffer.
    buffer: String,
    to: Reply,
    text: String,
    // Typed as a reply, not clicked.
    typed: bool,
}

// The buffer that the last /query or /join opens.
struct Follow {
    server: String,
    name: String,
    sent: std::time::Instant,
}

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
    follow: Option<Follow>,
    // The place of the scrolled back chat, from the last draw.
    pub anchor: Option<Anchor>,
    pub chat_height: usize,
    pub conn: Conn,
    pub ui: UiConfig,
    pub settings: Option<Page>,
    pub set_hits: Vec<(Rect, Hit)>,
    pub notice: Option<String>,
    pub quit: bool,
    pub previews: Cache,
    pub visible_urls: Vec<String>,
    // The screen areas of the menu button, links and images, from the last draw.
    pub hits: Vec<(Rect, Target)>,
    // The cells where the hint labels go.
    pub spots: Vec<(u16, u16, Target)>,
    // The rows that the open list left out at its top.
    pub menu_skip: usize,
    // The posts of the link popup, for the keys 1 to 9.
    pub info_posts: Vec<InfoHit>,
    // The buffer that the channel list scrolled to.
    pub list_at: Option<String>,
    // The targets that get a hint label: the menu, then the URLs, the newest first.
    pub hint_targets: Vec<Target>,
    // The letters typed in hint mode.
    pub hint: Option<String>,
    pub viewer: Option<Viewer>,
    pub menu: bool,
    // The popup with the full topic and its history.
    pub topic_view: bool,
    pub link_info: Option<String>,
    // The topic while it is edited in its popup, and the cursor in chars.
    pub topic_edit: Option<(String, usize)>,
    pub info_hits: Vec<(Rect, InfoHit)>,
    pub info_rect: Option<Rect>,
    pub menu_rect: Option<Rect>,
    pub buffer_hits: Vec<(Rect, String)>,
    // From the last draw: the body, the edges that a drag moves, the sidebar panels, and the
    // close buttons of the panels ("list" is the channel list).
    pub body: Rect,
    pub edges: Vec<(Rect, Drag)>,
    pub panel_rects: Vec<(Rect, String)>,
    pub closers: Vec<(Rect, String)>,
    pub drag: Option<Drag>,
    pub jump_rect: Option<Rect>,
    pub switcher: Option<Switcher>,
    pub player: Option<Player>,
    // The playing video fills the screen.
    pub video_full: bool,
    next_video: u64,
    videos: UnboundedSender<VideoMsg>,
    // A short message in the footer, with the time it came.
    pub toast: Option<(String, std::time::Instant)>,
    // The sent lines, oldest first, and the place in them while Up and Down browse.
    pub history: Vec<String>,
    pub hist: Option<usize>,
    pub nick_filter: Option<String>,
    // The screen areas of the nicks in the chat and the nick list, from the last draw.
    pub nick_hits: Vec<(Rect, String)>,
    // The mouse position, and the nick that glows under it.
    pub hover: Option<Position>,
    pub hover_nick: Option<String>,
    // The pointer shape is a hand over a target (OSC 22).
    pub pointer: bool,
    pub profile: Option<Profile>,
    // How many items each panel skips, and the areas where the wheel scrolls a panel (from the
    // last draw).
    pub panel_scroll: std::collections::HashMap<String, usize>,
    pub scroll_rects: Vec<(Rect, String)>,
    // The page with all images of the buffer.
    pub gallery: bool,
    // The width of a tile in the images grid, set by the images panel.
    pub tile_cols: u16,
    // The identicons of nicks, by nick and theme.
    pub avatars: std::collections::HashMap<String, preview::Mini>,
    // The last drawn screen, the inner area of the chat, and the start and end of a text
    // selection that a drag makes there.
    pub screen: ratatui::buffer::Buffer,
    // The running animations, the time of the last frame, and what starts one at the next draw.
    pub fx: tachyonfx::EffectManager<&'static str>,
    pub fx_last: std::time::Instant,
    pub fx_new_line: bool,
    pub fx_theme: Option<(ratatui::style::Color, ratatui::style::Color)>,
    pub fx_popup: bool,
    pub fx_started: bool,
    // The page and the buffer of the last frame, and the time of the last toast.
    pub fx_at: Option<(&'static str, Option<String>)>,
    pub fx_toast: Option<std::time::Instant>,
    // False while the terminal says that its window has no focus.
    pub focused: bool,
    // The mention bubbles glow until then.
    pub pulse_until: Option<std::time::Instant>,
    pub chat_rect: Rect,
    // The number of the line on each row of the chat (Buffer::pushed counts them).
    pub chat_lines: Vec<Option<i64>>,
    pub reply: Option<Reply>,
    // The reactions that wait for the rules of the network.
    pending: VecDeque<Pending>,
    // The buffer and the time of the last typing notice that went out.
    typed: Option<(String, std::time::Instant)>,
    // The text of the input before Up brought back a sent line.
    draft: String,
    // The time of the last Esc.
    esc: Option<std::time::Instant>,
    last_click: Option<(Position, std::time::Instant)>,
    // The sidebar was on screen in the last draw.
    pub side_shown: bool,
    // A mention was on screen in the last draw.
    pub mention_shown: bool,
    pub selection: Option<(Position, Position)>,
    pub search: Option<Search>,
    // The line that the next draw puts in the middle, and the one that it lights up.
    pub jump: Option<(i64, String)>,
    pub flash: Option<(i64, String, std::time::Instant)>,
    // The text of the settings row that is in edit.
    pub editing: Option<String>,
    // The [ui] that the file has, and the time the file changed, to see edits by hand.
    saved: UiConfig,
    config_mtime: Option<std::time::SystemTime>,
    // The time of the last line read in each buffer, and the one of the open buffer.
    read_marks: std::collections::HashMap<String, i64>,
    pub marker: Option<i64>,
    comp: Option<Completion>,
    ticks: u64,
    // The daily stats page: how many days back from the newest day.
    pub daily: Option<usize>,
    pub tab_hits: Vec<(Rect, usize)>,
    // The index of the theme before the picker opened.
    pub theme_picker: Option<usize>,
    // Minimal mode is on, or the window is too small for the full layout. Set by each draw.
    pub compact: bool,
    config_path: PathBuf,
    cmd: UnboundedSender<String>,
    picker: Picker,
    http: reqwest::Client,
    images: UnboundedSender<Fetched>,
    fetches: tokio::task::JoinSet<()>,
}

fn pattern(q: &str) -> Pattern {
    Pattern::new(
        q,
        CaseMatching::Ignore,
        Normalization::Smart,
        AtomKind::Fuzzy,
    )
}

impl App {
    pub fn new(
        cmd: UnboundedSender<String>,
        ui: UiConfig,
        config_path: PathBuf,
        picker: Picker,
        http: reqwest::Client,
        images: UnboundedSender<Fetched>,
        videos: UnboundedSender<VideoMsg>,
    ) -> Self {
        let saved = ui.clone();
        let mut read_marks = config::load_marks(&config::marks_path());
        read_marks
            .entry(FIRST_START.to_string())
            .or_insert_with(|| chrono::Local::now().timestamp());
        Self {
            state: State::default(),
            current: None,
            input: String::new(),
            cursor: 0,
            scroll: 0,
            anchor: None,
            follow: None,
            chat_height: 10,
            conn: Conn::Connecting,
            ui,
            settings: None,
            set_hits: Vec::new(),
            notice: None,
            quit: false,
            previews: Cache::default(),
            visible_urls: Vec::new(),
            hits: Vec::new(),
            spots: Vec::new(),
            menu_skip: 0,
            info_posts: Vec::new(),
            list_at: None,
            hint_targets: Vec::new(),
            hint: None,
            viewer: None,
            menu: false,
            topic_view: false,
            link_info: None,
            topic_edit: None,
            info_hits: Vec::new(),
            info_rect: None,
            menu_rect: None,
            buffer_hits: Vec::new(),
            body: Rect::default(),
            edges: Vec::new(),
            panel_rects: Vec::new(),
            closers: Vec::new(),
            drag: None,
            jump_rect: None,
            switcher: None,
            history: Vec::new(),
            hist: None,
            player: None,
            video_full: false,
            next_video: 0,
            videos,
            toast: None,
            nick_filter: None,
            nick_hits: Vec::new(),
            profile: None,
            panel_scroll: Default::default(),
            scroll_rects: Vec::new(),
            gallery: false,
            tile_cols: crate::preview::TILE_COLS,
            avatars: Default::default(),
            hover: None,
            hover_nick: None,
            pointer: false,
            screen: Default::default(),
            fx: Default::default(),
            fx_last: std::time::Instant::now(),
            fx_new_line: false,
            fx_theme: None,
            fx_popup: false,
            fx_started: false,
            fx_at: None,
            fx_toast: None,
            focused: true,
            pulse_until: Some(std::time::Instant::now() + std::time::Duration::from_secs(6)),
            chat_rect: Rect::default(),
            chat_lines: Vec::new(),
            reply: None,
            pending: VecDeque::new(),
            typed: None,
            draft: String::new(),
            esc: None,
            last_click: None,
            side_shown: true,
            mention_shown: false,
            selection: None,
            search: None,
            jump: None,
            flash: None,
            editing: None,
            saved,
            config_mtime: mtime(&config_path),
            read_marks,
            marker: None,
            comp: None,
            ticks: 0,
            daily: None,
            tab_hits: Vec::new(),
            theme_picker: None,
            compact: false,
            config_path,
            cmd,
            picker,
            http,
            images,
            fetches: Default::default(),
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

    pub(super) fn send(&self, cmd: String) {
        let _ = self.cmd.send(cmd);
    }

    pub fn on_relay(&mut self, ev: Event) {
        match ev {
            Event::Connected(version) => {
                self.conn = Conn::Up(version);
                self.state = State::default();
                self.pending.clear();
            }
            Event::Down(reason) => {
                if matches!(self.conn, Conn::Up(_)) {
                    self.save_marks();
                }
                self.conn = Conn::Down(reason);
            }
            Event::Message(m) if m.id == "tagdeny" => {
                if let Some(Obj::Inf(_, deny)) = m.objects.first() {
                    self.on_tagdeny(deny.as_deref().unwrap_or(""));
                }
            }
            Event::Message(m) => {
                let before = self.buffer().map(|b| b.pushed);
                let effect = self.state.apply(
                    &m,
                    self.current.as_deref(),
                    &self.ui.ignored_nicks,
                    &self.read_marks,
                );
                self.on_effect(effect);
                self.follow_renames();
                self.follow_sync();
                self.notify_alerts();
                self.show_new_lines(before);
                self.follow_opened();
                if self.buffer().is_none() {
                    self.leave_closed_buffer();
                }
            }
        }
    }

    fn on_effect(&mut self, effect: Effect) {
        match effect {
            Effect::None => {}
            Effect::RefetchBuffers => self.send(relay::BUFFERS.to_string()),
            Effect::FetchLines(mut ptrs) => {
                // The open buffer first, so that it shows at once.
                let open = self.buffer().map(|b| &b.ptr);
                ptrs.sort_by_key(|p| Some(p) != open);
                ptrs.iter().for_each(|p| self.send(relay::lines(p)));
            }
            Effect::Resync => {
                self.save_marks();
                self.state = State::default();
                relay::sync_commands()
                    .into_iter()
                    .for_each(|c| self.send(c));
            }
        }
    }

    // A nick change renames a private buffer.
    fn follow_renames(&mut self) {
        for (old, new) in std::mem::take(&mut self.state.renames) {
            if self.current.as_ref() == Some(&old) {
                self.current = Some(new.clone());
            }
            if let Some(mark) = self.read_marks.remove(&old) {
                self.read_marks.insert(new.clone(), mark);
            }
            if self.ui.hidden_buffers.contains(&old) {
                self.ui.hidden_buffers.retain(|n| *n != old);
                self.set_hidden(&new, true);
            }
        }
    }

    // The lines of the open buffer came again, as after a reconnect.
    fn follow_sync(&mut self) {
        if self.state.synced.take() == self.current
            && let Some(name) = &self.current
        {
            self.marker = self.marker_of(name);
            if let Some(mut a) = self.anchor.take()
                && let Some(b) = self.buffer()
            {
                a.renumber(b);
                self.anchor = Some(a);
            }
        }
    }

    fn notify_alerts(&mut self) {
        for a in std::mem::take(&mut self.state.alerts) {
            let buffer = self.shown().find(|b| b.full_name == a.buffer);
            let on = buffer.is_some_and(|b| match b.kind.as_str() {
                "private" => self.ui.notify_private,
                _ => self.ui.notify_mentions,
            });
            if self.ui.notify && on {
                notify(&a.title, &a.text);
            }
        }
    }

    // One to three new lines in the open buffer fade in, more are a sync. A mention glows.
    fn show_new_lines(&mut self, before: Option<u64>) {
        let Some((b, before)) = self.buffer().zip(before) else {
            return;
        };
        if (1..=3).contains(&b.pushed.saturating_sub(before)) {
            let mention = b.lines.last().is_some_and(|l| l.highlight);
            self.fx_new_line = true;
            if mention {
                self.glow();
            }
        }
    }

    // The open buffer is gone, or none is open yet.
    fn leave_closed_buffer(&mut self) {
        let pick = self
            .shown()
            .find(|b| b.kind == "channel")
            .or_else(|| self.shown().next())
            .map(|b| b.full_name.clone());
        let Some(name) = pick else { return };
        // The text was for the buffer that is gone, not for the next one.
        if self.current.is_some() && !self.input.is_empty() {
            self.history.push(std::mem::take(&mut self.input));
            self.cursor = 0;
            self.toast("the buffer is gone, Up brings your text back");
        }
        self.select(name);
    }

    fn glow(&mut self) {
        self.pulse_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(6));
    }

    pub fn pulsing(&self) -> bool {
        self.ui.effects
            && self.ui.mention_glow
            && self
                .pulse_until
                .is_some_and(|u| std::time::Instant::now() < u)
    }

    // The glow of mentions: a wave from 0 to 1 every 1.4 s in the 6 s after a new mention or a
    // change of buffer, else a slow soft breath of 3 s up to 0.35.
    pub fn pulse(&self) -> f32 {
        if !self.ui.effects || !self.ui.mention_glow {
            return 0.0;
        }
        let s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| (d.as_millis() % 4_200_000) as f32 / 1000.0);
        let wave = |p: f32| (1.0 - (s * std::f32::consts::TAU / p).cos()) / 2.0;
        if self.pulsing() {
            wave(1.4)
        } else if !self.focused {
            0.0
        } else {
            0.35 * wave(3.0)
        }
    }

    // A mention is on screen and breathes, so the loop draws 10 times a second. A window
    // with no focus is often hidden, so it rests.
    pub fn breathing(&self) -> bool {
        self.ui.effects && self.ui.mention_glow && self.mention_shown && self.focused
    }

    // The read mark of a buffer, when lines came after it.
    fn marker_of(&self, full_name: &str) -> Option<i64> {
        let mark = self.read_marks.get(full_name).copied()?;
        let mut all = self.state.buffers.iter();
        let last = all.find(|b| b.full_name == full_name)?.lines.last()?;
        (last.time > mark).then_some(mark)
    }

    pub(super) fn select(&mut self, full_name: String) {
        self.follow = None;
        self.anchor = None;
        self.reply = None;
        self.glow();
        // The buffer that we leave is read up to its last line. The marker of the new one is
        // where we left it, if lines came after that.
        if self.current.is_some() {
            self.save_marks();
        }
        self.marker = self.marker_of(&full_name);
        let mut all = self.state.buffers.iter_mut();
        if let Some(b) = all.find(|b| b.full_name == full_name) {
            (b.unread, b.highlights) = (0, 0);
            let _ = self.cmd.send(crate::relay::multiline(&b.ptr));
        }
        self.current = Some(full_name);
        self.scroll = 0;
        self.hint = None;
        self.nick_filter = None;
    }

    // At exit the open buffer counts as read up to its last line.
    pub fn save_marks(&mut self) {
        if let Some(b) = self.buffer()
            && let Some(last) = b.lines.last()
        {
            let (name, time) = (b.full_name.clone(), last.time);
            self.read_marks.insert(name, time);
        }
        let _ = config::save_marks(&config::marks_path(), &self.read_marks);
    }

    // The buffer with this number in WeeChat. Merged buffers share one, and take turns.
    pub(super) fn select_number(&mut self, n: i64) {
        let same: Vec<&String> = self
            .shown()
            .filter(|b| b.number == n)
            .map(|b| &b.full_name)
            .collect();
        let open = same.iter().position(|b| self.current.as_ref() == Some(b));
        let i = open.map_or(0, |i| (i + 1) % same.len());
        let name = same.get(i).map(|b| b.to_string());
        if let Some(name) = name {
            self.select(name);
        }
    }

    pub(super) fn step(&mut self, delta: isize) {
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

    // The private buffers with unread messages, the newest message first.
    pub fn unread_private(&self) -> Vec<&Buffer> {
        let mut v: Vec<&Buffer> = self
            .shown()
            .filter(|b| b.kind == "private" && b.highlights > 0)
            .filter(|b| self.current.as_ref() != Some(&b.full_name))
            .collect();
        v.sort_by_key(|b| std::cmp::Reverse(b.lines.last().map_or(0, |l| l.time)));
        v
    }

    pub(super) fn next_active(&mut self) {
        let pick = self
            .unread_private()
            .into_iter()
            .chain(self.shown().filter(|b| b.highlights > 0))
            .chain(self.shown().filter(|b| b.unread > 0))
            .next()
            .map(|b| b.full_name.clone());
        if let Some(name) = pick {
            self.select(name);
        }
    }

    // Each second. A closed window kills the client without an exit, so the read marks are also
    // saved each 30 seconds.
    pub fn on_tick(&mut self) {
        self.check_config();
        self.ticks += 1;
        if self.ticks.is_multiple_of(30) {
            self.save_marks();
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), std::time::Instant::now()));
    }

    pub(super) fn open_target(&mut self, t: Target, browser: bool) {
        match t {
            Target::Url(u) => self.open_url(&u, browser),
            Target::Menu => self.menu = true,
            Target::Topic => self.topic_view = true,
            Target::Switcher => self.switcher = Some(Switcher::default()),
            Target::Info(u) => self.link_info = Some(u),
            Target::View(v) => self.go_view(v),
            Target::Jump(time, text) => self.jump_to(time, text),
            Target::React(id, nick, emoji) => {
                let to = Reply {
                    nick,
                    time: 0,
                    text: String::new(),
                    id,
                };
                self.react(to, emoji, false);
            }
            Target::Nick(n) => {
                self.daily = None;
                self.gallery = false;
                self.open_profile(n);
            }
            Target::Buffer(name) => {
                let all = &self.state.buffers;
                let full = all
                    .iter()
                    .find(|b| b.full_name == name)
                    .or_else(|| all.iter().find(|b| b.name() == name))
                    .map(|b| b.full_name.clone());
                if let Some(full) = full {
                    self.go_view("chat");
                    self.select(full);
                }
            }
        }
    }

    pub(super) fn menu_action(&mut self, i: usize) {
        self.menu = false;
        match i {
            0 => self.open_settings(),
            1 => self.flip(|u| &mut u.side_panels),
            2 => self.flip(|u| &mut u.buffer_list),
            3 => self.flip(|u| &mut u.minimal),
            4 => self.flip(|u| &mut u.stats),
            5 => self.hint = Some(String::new()),
            6 => self.theme_picker = Some(theme::index()),
            7 => self.random_theme(),
            8 => self.daily = Some(0),
            _ => self.quit = true,
        }
    }

    pub(super) fn open_settings(&mut self) {
        self.notice = None;
        self.settings = Some(Page::default());
    }

    // Only for a nick of the nick list, so no other text goes into the command.
    pub fn ask_account(&self, nick: &str) {
        if let Some(b) = self.buffer().filter(|b| !b.server.is_empty())
            && let Some(n) = b.nick(nick)
        {
            self.send(crate::relay::account(
                &b.ptr, &b.server, &b.channel, &n.name,
            ));
        }
    }

    pub fn open_profile(&mut self, nick: String) {
        self.ask_account(&nick);
        self.profile = Some(Profile {
            nick,
            tab: 0,
            scroll: 0,
        });
    }

    // The newest 40 lines with the text of the search, without case.
    pub fn search_hits(&self) -> Vec<SearchHit> {
        let Some(s) = &self.search else {
            return Vec::new();
        };
        let q = s.query.to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<(&Buffer, &Line)> = self
            .shown()
            .filter(|b| {
                s.scope == Scope::All || Some(b.full_name.as_str()) == self.current.as_deref()
            })
            .flat_map(|b| b.lines.iter().map(move |l| (b, l)))
            .filter(|(_, l)| l.message.to_lowercase().contains(&q))
            .collect();
        hits.sort_by_key(|(_, l)| std::cmp::Reverse(l.time));
        // Copies only the hits that show: a short text can match each line of each buffer.
        hits.into_iter()
            .take(40)
            .map(|(b, l)| SearchHit {
                full: b.full_name.clone(),
                name: b.name().to_string(),
                time: l.time,
                nick: l.nick.clone().unwrap_or_default(),
                message: l.message.clone(),
            })
            .collect()
    }

    pub fn go_view(&mut self, v: &str) {
        self.gallery = v == "gallery";
        self.daily = (v == "daily").then_some(0);
        if v != "profile" {
            self.profile = None;
        }
    }

    // The page that shows now.
    pub fn view(&self) -> &'static str {
        if self.daily.is_some() {
            "daily"
        } else if self.gallery {
            "gallery"
        } else if self.profile.is_some() {
            "profile"
        } else {
            "chat"
        }
    }

    pub(super) fn info_act(&mut self, h: InfoHit) {
        let Some(url) = self.link_info.clone() else {
            return;
        };
        match h {
            InfoHit::Open => {
                self.link_info = None;
                self.open_url(&url, false);
            }
            InfoHit::Copy => {
                copy_osc52(&url);
                self.toast("link copied");
            }
            InfoHit::Jump(time, message) => {
                self.link_info = None;
                self.scroll = 0;
                self.jump_to(time, message);
            }
        }
    }

    // Puts a message of the open buffer in the middle of the chat and lights it up.
    fn jump_to(&mut self, time: i64, text: String) {
        self.jump = Some((time, text.clone()));
        self.flash = Some((time, text, std::time::Instant::now()));
    }

    // The line on a row of the chat, by its index in the open buffer.
    pub(super) fn line_at(&self, row: u16) -> Option<usize> {
        let n = (*self.chat_lines.get((row - self.chat_rect.y) as usize)?)?;
        let b = self.buffer()?;
        let i = n - (b.pushed as i64 - b.lines.len() as i64);
        usize::try_from(i).ok().filter(|i| *i < b.lines.len())
    }

    pub(super) fn open_search(&mut self, scope: Scope) {
        let query = self.search.take().map_or(String::new(), |s| s.query);
        let mut cards = HashMap::new();
        if scope == Scope::Links {
            let lines = self.shown().flat_map(|b| b.lines.iter());
            let urls: HashSet<&str> = lines.flat_map(|l| l.links()).collect();
            for url in urls {
                if !matches!(self.previews.get(url), Some(Preview::Card(_)))
                    && let Some(c) = preview::kept_card(url, self.ui.preview_videos)
                {
                    cards.insert(url.to_string(), c);
                }
            }
        }
        self.search = Some(Search {
            query,
            scope,
            sel: 0,
            cards,
        });
    }

    // The links of all buffers that match, the best first, or the newest with no query. A link
    // that was posted more than once is there once, with its newest post.
    pub fn link_hits(&self) -> Vec<LinkHit> {
        let Some(s) = &self.search else {
            return Vec::new();
        };
        let mut posts: Vec<(&Buffer, &Line, &str)> = self
            .shown()
            .flat_map(|b| b.lines.iter().map(move |l| (b, l)))
            .flat_map(|(b, l)| l.links().map(move |u| (b, l, u)))
            .collect();
        posts.sort_by_key(|(_, l, _)| std::cmp::Reverse(l.time));
        let mut seen = HashSet::new();
        posts.retain(|(_, _, u)| seen.insert(*u));
        let query = pattern(&s.query);
        let mut matcher = Matcher::new(nucleo_matcher::Config::DEFAULT);
        let mut hits: Vec<(u32, LinkHit)> = posts
            .into_iter()
            .filter_map(|(b, l, url)| {
                let card = match self.previews.get(url) {
                    Some(Preview::Card(c)) => Some(&c.card),
                    _ => s.cards.get(url),
                };
                // A link with no card has the text of its message as the title.
                let title = match card {
                    Some(c) => c.title.clone(),
                    None => l.message.replace(url, "").trim().to_string(),
                };
                let address = url.split_once("://").map_or(url, |(_, r)| r);
                let address = address.strip_prefix("www.").unwrap_or(address);
                let address = address.trim_end_matches('/');
                let nick = l.nick.as_deref().unwrap_or("");
                let mut at = Vec::new();
                let text = Utf32String::from(format!("{title} {address} {nick}"));
                let score = query.indices(text.slice(..), &mut matcher, &mut at)?;
                let hit = LinkHit {
                    url: url.to_string(),
                    title,
                    address: address.to_string(),
                    video: card.is_some_and(|c| c.video),
                    full: b.full_name.clone(),
                    name: b.name().to_string(),
                    nick: nick.to_string(),
                    time: l.time,
                    at,
                };
                Some((score, hit))
            })
            .collect();
        hits.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        // Letters that are far apart match nearly each long address, so weak hits stay out.
        let best = hits.first().map_or(0, |h| h.0);
        hits.into_iter()
            .take_while(|(score, _)| score * 2 >= best)
            .map(|(_, h)| h)
            .take(40)
            .collect()
    }

    pub(super) fn go_hit(&mut self, i: usize) {
        if self
            .search
            .as_ref()
            .is_some_and(|s| s.scope == Scope::Links)
        {
            if let Some(h) = self.link_hits().into_iter().nth(i) {
                self.search = None;
                if self.current.as_deref() != Some(h.full.as_str()) {
                    self.select(h.full);
                }
                self.link_info = Some(h.url);
            }
            return;
        }
        let Some(h) = self.search_hits().into_iter().nth(i) else {
            return;
        };
        self.search = None;
        if self.current.as_deref() != Some(h.full.as_str()) {
            self.select(h.full);
        }
        self.jump_to(h.time, h.message);
    }

    // The buffers that match the query of the switcher, each with the places of the letters that
    // match, counted in graphemes. With no query, the active ones first.
    pub fn switcher_hits(&self) -> Vec<(&Buffer, Vec<u32>)> {
        let q = self.switcher.as_ref().map_or("", |s| s.query.as_str());
        let query = pattern(q);
        let mut config = nucleo_matcher::Config::DEFAULT;
        config.prefer_prefix = true;
        let mut matcher = Matcher::new(config);
        let mut hits: Vec<(u32, &Buffer, Vec<u32>)> = self
            .shown()
            .filter_map(|b| {
                let mut at = Vec::new();
                let score = if q.is_empty() {
                    (b.highlights > 0) as u32 * 2 + (b.unread > 0) as u32
                } else {
                    let name = Utf32String::from(b.name());
                    query.indices(name.slice(..), &mut matcher, &mut at)?
                };
                Some((score, b, at))
            })
            .collect();
        hits.sort_by_key(|(s, b, _)| (std::cmp::Reverse(*s), b.number));
        hits.into_iter()
            .map(|(_, b, at)| (b, at))
            .take(12)
            .collect()
    }

    pub(super) fn go_switch(&mut self, i: usize) {
        let name = self
            .switcher_hits()
            .get(i)
            .map(|(b, _)| b.full_name.clone());
        self.switcher = None;
        if let Some(name) = name {
            self.select(name);
        }
    }

    pub fn popup_open(&self) -> bool {
        self.menu
            || self.topic_view
            || self.switcher.is_some()
            || self.theme_picker.is_some()
            || self.search.is_some()
            || self.link_info.is_some()
    }
}
