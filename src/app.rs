use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::Result;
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
use crate::preview::{self, Cache, CardView, Fetch, Fetched, Preview, VIDEO_COLS, VIDEO_ROWS};
use crate::relay::{self, Event};
use crate::settings::{self, Flag, Hit, Page, Value};
use crate::theme;
use crate::transfer::{self, Transfer};
use crate::ui::Anchor;
use crate::video::{self, FRAME_H, FRAME_W, Player, VideoEvent, VideoMsg};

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
    // Text for the input, as a reaction.
    Insert(String),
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

// What a click on the transfer strip does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum XAct {
    Accept,
    Decline,
    Open,
    Dismiss,
}

// C-f: a text in the lines of this buffer, or of all buffers.
#[derive(Default)]
pub struct Search {
    pub query: String,
    pub all: bool,
    pub sel: usize,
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

// A rough fuzzy score: the characters of the query in order. Earlier and closer is better.
pub fn fuzzy(query: &str, name: &str) -> Option<i32> {
    let name = name.to_lowercase();
    let mut score = 0;
    let mut at = 0;
    for q in query.to_lowercase().chars() {
        let i = name[at..].find(q)?;
        score += 10 - (i as i32).min(9);
        at += i + q.len_utf8();
    }
    Some(score - at as i32 / 4)
}

// The message that the input answers.
#[derive(Clone)]
pub struct Reply {
    pub nick: String,
    pub time: i64,
    pub text: String,
    // Without an id (no IRCv3 tags on this network) the answer is only "<nick>: <text>".
    id: Option<String>,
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
    // The mention bubbles glow until then.
    pub pulse_until: Option<std::time::Instant>,
    pub chat_rect: Rect,
    // The number of the line on each row of the chat (Buffer::pushed counts them).
    pub chat_lines: Vec<Option<i64>>,
    pub reply: Option<Reply>,
    // The text of the input before Up brought back a sent line.
    draft: String,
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
    // File transfers between tjattis users, oldest first, and the clicks of the strip.
    pub transfers: Vec<Transfer>,
    pub xfer_hits: Vec<(Rect, (u64, XAct))>,
    xfers: UnboundedSender<transfer::Finished>,
    seen_codes: std::collections::HashSet<String>,
    next_xfer: u64,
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

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cmd: UnboundedSender<String>,
        ui: UiConfig,
        config_path: PathBuf,
        picker: Picker,
        http: reqwest::Client,
        images: UnboundedSender<Fetched>,
        videos: UnboundedSender<VideoMsg>,
        xfers: UnboundedSender<transfer::Finished>,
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
            pulse_until: Some(std::time::Instant::now() + std::time::Duration::from_secs(6)),
            chat_rect: Rect::default(),
            chat_lines: Vec::new(),
            reply: None,
            draft: String::new(),
            last_click: None,
            side_shown: true,
            mention_shown: false,
            selection: None,
            search: None,
            jump: None,
            flash: None,
            transfers: Vec::new(),
            xfer_hits: Vec::new(),
            xfers,
            seen_codes: Default::default(),
            next_xfer: 0,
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

    fn send(&self, cmd: String) {
        let _ = self.cmd.send(cmd);
    }

    pub fn on_relay(&mut self, ev: Event) {
        match ev {
            Event::Connected(version) => {
                self.conn = Conn::Up(version);
                self.state = State::default();
            }
            Event::Down(reason) => {
                if matches!(self.conn, Conn::Up(_)) {
                    self.save_marks();
                }
                self.conn = Conn::Down(reason);
            }
            Event::Message(m) => {
                let before = self.buffer().map(|b| b.pushed);
                match self.state.apply(
                    &m,
                    self.current.as_deref(),
                    &self.ui.ignored_nicks,
                    &self.read_marks,
                ) {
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
                self.scan_offers();
                // A nick change renames a private buffer.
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
                let after = self.buffer().map(|b| b.pushed);
                if let (Some(a), Some(b)) = (before, after)
                    && (1..=3).contains(&b.saturating_sub(a))
                {
                    self.fx_new_line = true;
                    if self
                        .buffer()
                        .and_then(|b| b.lines.last())
                        .is_some_and(|l| l.highlight)
                    {
                        self.glow();
                    }
                }
                self.follow_opened();
                if self.buffer().is_none() {
                    let pick = self
                        .shown()
                        .find(|b| b.kind == "channel")
                        .or_else(|| self.shown().next())
                        .map(|b| b.full_name.clone());
                    if let Some(name) = pick {
                        // The text was for the buffer that is gone, not for the next one.
                        if self.current.is_some() && !self.input.is_empty() {
                            self.history.push(std::mem::take(&mut self.input));
                            self.cursor = 0;
                            self.toast("the buffer is gone, Up brings your text back");
                        }
                        self.select(name);
                    }
                }
            }
        }
    }

    pub fn request_previews(&mut self) {
        while self.fetches.try_join_next().is_some() {}
        if !self.ui.previews {
            if !self.fetches.is_empty() {
                self.fetches.abort_all();
                self.previews.drop_loading();
            }
            return;
        }
        let Some(b) = self.buffer() else {
            return;
        };
        // An open profile wants the 60 newest links of its nick too.
        let mut want = self.visible_urls.clone();
        if let Some(p) = &self.profile {
            let mine = b.lines.iter().rev().filter(|l| {
                l.nick
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&p.nick))
            });
            want.extend(
                mine.flat_map(|l| l.urls.iter().map(|r| l.message[r.clone()].to_string()))
                    .take(60),
            );
        }
        let urls = preview::wanted(b, &want);
        for url in self.previews.want(urls) {
            self.previews.insert(url.clone(), Preview::Loading);
            let (http, images) = (self.http.clone(), self.images.clone());
            let videos = self.ui.preview_videos;
            self.fetches.spawn(preview::load(http, url, videos, images));
        }
    }

    pub fn on_preview(&mut self, url: String, res: Result<Fetch>) {
        let p = match res {
            Ok(Fetch::Image(p)) => Preview::Image(Box::new(preview::image_thumb(
                &self.picker,
                p.full,
                self.ui.image_size,
            ))),
            Ok(Fetch::Card(card, pics)) => {
                // Only a video file has a big slot under its card, for the poster and the player.
                // Each other card shows the small copy of its image beside its text.
                let file = card.video && !preview::is_video_site(&url);
                let thumb = pics.map(|p| preview::make_thumb(&self.picker, p, file));
                let rows = match &thumb {
                    _ if !file => 0,
                    Some(t) => t.rows,
                    None => preview::fit_rows(
                        FRAME_W,
                        FRAME_H,
                        self.picker.font_size(),
                        VIDEO_COLS,
                        VIDEO_ROWS,
                    ),
                };
                Preview::Card(Box::new(CardView { card, thumb, rows }))
            }
            Ok(Fetch::Other) => Preview::Skip,
            Err(_) => Preview::Failed,
        };
        self.previews.insert(url, p);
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
        } else {
            0.35 * wave(3.0)
        }
    }

    // A mention is on screen and breathes, so the loop draws 10 times a second.
    pub fn breathing(&self) -> bool {
        self.ui.effects && self.ui.mention_glow && self.mention_shown
    }

    // The read mark of a buffer, when lines came after it.
    fn marker_of(&self, full_name: &str) -> Option<i64> {
        let mark = self.read_marks.get(full_name).copied()?;
        let mut all = self.state.buffers.iter();
        let last = all.find(|b| b.full_name == full_name)?.lines.last()?;
        (last.time > mark).then_some(mark)
    }

    fn select(&mut self, full_name: String) {
        self.follow = None;
        self.anchor = None;
        self.reply = None;
        self.glow();
        // The buffer that we leave is read up to its last line. The marker of the new one is
        // where we left it, if lines came after that.
        if let Some(b) = self.buffer()
            && let Some(last) = b.lines.last()
        {
            let (name, time) = (b.full_name.clone(), last.time);
            self.read_marks.insert(name, time);
            let _ = config::save_marks(&config::marks_path(), &self.read_marks);
        }
        self.marker = self.marker_of(&full_name);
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

    pub fn font_size(&self) -> FontSize {
        self.picker.font_size()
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

    fn next_active(&mut self) {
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

    // A change of the file by hand applies at once. The check runs on each tick.
    pub fn check_config(&mut self) {
        let now = mtime(&self.config_path);
        if now == self.config_mtime {
            return;
        }
        self.config_mtime = now;
        let ui = match config::load_ui(&self.config_path) {
            Ok(ui) => ui,
            // toml puts the line and the reason on several rows, a toast has one.
            Err(e) => {
                let e = format!("{:#}", e.root_cause()).replace('\n', " ");
                self.toast(format!("config not applied: {e}"));
                return;
            }
        };
        if ui == self.saved {
            return;
        }
        if ui.theme != self.saved.theme
            && let Some(i) = ui.theme.as_deref().and_then(theme::position)
        {
            theme::select(i);
        }
        let old = std::mem::replace(&mut self.ui, ui.clone());
        self.saved = ui;
        self.follow_ui(&old);
        self.toast("config changed, applied");
    }

    fn save(&mut self) {
        let res = config::save_ui(&self.config_path, &self.saved, &self.ui);
        if res.is_ok() {
            self.saved = self.ui.clone();
            self.config_mtime = mtime(&self.config_path);
        }
        self.notice = Some(match res {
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

    // A change on the settings page or with a key applies at once and goes to the file.
    fn change(&mut self, f: impl FnOnce(&mut UiConfig)) {
        let old = self.ui.clone();
        f(&mut self.ui);
        // A sidebar with no panels left gets the default panels again.
        if self.ui.side_panels && !old.side_panels && self.ui.panels.is_empty() {
            self.ui.panels = config::PANELS.iter().map(|p| p.to_string()).collect();
        }
        self.follow_ui(&old);
        self.save();
    }

    // What a new [ui] changes beside the next drawing.
    fn follow_ui(&mut self, old: &UiConfig) {
        // The thumbnails are made again from the copy for the big view.
        if old.image_size != self.ui.image_size {
            for th in self.previews.images_mut() {
                **th = preview::image_thumb(&self.picker, th.full.clone(), self.ui.image_size);
            }
        }
        if self.ui.preview_videos && !old.preview_videos {
            self.previews.drop_skipped();
        }
        // The model has no ignored lines, so it asks for the lines of each buffer again.
        if old.ignored_nicks != self.ui.ignored_nicks {
            self.state.buffers.iter_mut().for_each(|b| b.asked = false);
            self.send(relay::BUFFERS.to_string());
        }
    }

    fn flip(&mut self, flag: Flag) {
        self.change(|u| {
            let v = flag(u);
            *v = !*v;
        });
    }

    fn set_hidden(&mut self, full_name: &str, hidden: bool) {
        self.change(|u| {
            u.hidden_buffers.retain(|n| n != full_name);
            if hidden {
                u.hidden_buffers.push(full_name.to_string());
            }
        });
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

    fn toggle_panel(&mut self, name: &str) {
        if self.ui.panels.iter().any(|p| p == name) {
            self.ui.panels.retain(|p| p != name);
        } else {
            self.ui.panels.push(name.to_string());
        }
        self.save();
    }

    // The name and the icon of the header.
    pub fn identity(&self) -> (String, String) {
        (self.ui.app_name.clone(), self.ui.app_icon.clone())
    }

    fn random_theme(&mut self) {
        let old = theme::get();
        self.fx_theme = Some((old.fg, old.bg));
        theme::select(theme::random_other());
        let name = theme::get().name.clone();
        self.toast(format!("theme {name}"));
        self.ui.theme = Some(name);
        self.save();
    }

    // The settings row in edit takes the typed text.
    fn on_edit_key(&mut self, k: KeyEvent, page: Page) {
        let Some(text) = self.editing.as_mut() else {
            return;
        };
        match k.code {
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => text.push(c),
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Esc => self.editing = None,
            KeyCode::Enter => {
                let v = text.trim().to_string();
                self.editing = None;
                if v.is_empty() {
                    return;
                }
                match self.settings_row(page).map(|r| r.value) {
                    Some(Value::Text(field)) => self.change(|u| *field(u) = v),
                    Some(Value::Ignore) => self.change(|u| {
                        if !u.ignored_nicks.iter().any(|n| n.eq_ignore_ascii_case(&v)) {
                            u.ignored_nicks.push(v);
                        }
                    }),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    // A buffer can close while the page is open, so the row can be gone.
    fn settings_row(&self, page: Page) -> Option<settings::Row> {
        let mut rows = settings::rows(self, page.tab);
        (page.row < rows.len()).then(|| rows.swap_remove(page.row))
    }

    // Enter (0) or a step to the left (-1) or the right (1) on a row.
    fn settings_act(&mut self, page: Page, step: i32) {
        let Some(row) = self.settings_row(page) else {
            return;
        };
        match (row.value, step) {
            (Value::Switch(flag), 0) => self.flip(flag),
            (Value::Switch(flag), d) => {
                if *flag(&mut self.ui) != (d > 0) {
                    self.flip(flag);
                }
            }
            (Value::Step(_, f), d) => self.change(|u| f(u, if d == 0 { 1 } else { d })),
            (Value::Theme, d) => {
                let n = theme::all().len() as i32;
                let d = if d == 0 { 1 } else { d };
                theme::select((theme::index() as i32 + d).rem_euclid(n) as usize);
                self.keep_theme();
            }
            (Value::Panel(name), 0) => {
                self.toggle_panel(name);
                self.settings_panel(page, name);
            }
            (Value::Panel(name), d) => {
                self.change(|u| {
                    if let Some(i) = u.panels.iter().position(|p| p == name) {
                        let to = (i as i32 + d).clamp(0, u.panels.len() as i32 - 1);
                        u.panels.swap(i, to as usize);
                    }
                });
                self.settings_panel(page, name);
            }
            (Value::Buffer(name), d) => {
                let hidden = self.ui.hidden_buffers.contains(&name);
                if d == 0 || hidden == (d > 0) {
                    self.set_hidden(&name, !hidden);
                }
            }
            (Value::Text(field), 0) => self.editing = Some(field(&mut self.ui).clone()),
            (Value::Ignore, 0) => self.editing = Some(String::new()),
            (Value::Ignored(nick), 0) => self.change(|u| u.ignored_nicks.retain(|n| *n != nick)),
            _ => {}
        }
    }

    // The cursor stays on a panel that moved.
    fn settings_panel(&mut self, page: Page, name: &str) {
        let rows = settings::rows(self, page.tab);
        let at = |r: &settings::Row| matches!(r.value, Value::Panel(p) if p == name);
        if let Some(row) = rows.iter().position(at) {
            self.settings = Some(Page { row, ..page });
        }
    }

    fn on_settings_key(&mut self, k: KeyEvent, page: Page) {
        let last = settings::rows(self, page.tab).len().saturating_sub(1);
        let tab = |d: usize| Page {
            tab: (page.tab + d) % settings::SECTIONS.len(),
            row: 0,
        };
        let to = |row: usize| Some(Page { row, ..page });
        match k.code {
            KeyCode::Esc | KeyCode::F(1) | KeyCode::Char('q') => self.settings = None,
            KeyCode::Tab => self.settings = Some(tab(1)),
            KeyCode::BackTab => self.settings = Some(tab(settings::SECTIONS.len() - 1)),
            KeyCode::Up | KeyCode::Char('k') => self.settings = to(page.row.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => self.settings = to((page.row + 1).min(last)),
            KeyCode::Left | KeyCode::Char('h') => self.settings_act(page, -1),
            KeyCode::Right | KeyCode::Char('l') => self.settings_act(page, 1),
            KeyCode::Enter | KeyCode::Char(' ') => self.settings_act(page, 0),
            _ => {}
        }
    }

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
        // /send <nick> <path> offers a file to a tjattis user. It does not go to WeeChat.
        if let Some(rest) = text.trim().strip_prefix("/send ") {
            if !transfer::ENABLED {
                self.toast("file transfer is paused");
                return;
            }
            if self.history.last() != Some(&text) {
                self.history.push(text.clone());
            }
            match rest.trim().split_once(' ') {
                Some((nick, path)) => self.send_file(nick, path.trim()),
                None => self.toast("use: /send <nick> <path>"),
            }
            return;
        }
        // The relay task drops the commands of a lost connection, and a new one has no buffers
        // before the first answer. So the text stays in the input.
        if !matches!(self.conn, Conn::Up(_)) || self.buffer().is_none() {
            self.cursor = text.chars().count();
            self.input = text;
            self.toast("not connected, the message is not sent");
            return;
        }
        if self.history.last() != Some(&text) {
            self.history.push(text.clone());
        }
        self.hist = None;
        if let Some(b) = self.buffer() {
            let line = match &self.reply {
                Some(r) => answer(b, r, &text),
                None => text.clone(),
            };
            self.send(format!("input {} {line}", b.ptr));
            self.follow = opens(&text).map(|(server, name)| Follow {
                server: server.unwrap_or_else(|| b.server.clone()),
                name,
                sent: std::time::Instant::now(),
            });
            self.follow_opened();
            if !is_command(&text) {
                self.reply = None;
            }
        }
    }

    // Opens the buffer of the last /query or /join, once WeeChat has made it.
    fn follow_opened(&mut self) {
        let Some(Follow { server, name, sent }) = &self.follow else {
            return;
        };
        if sent.elapsed().as_secs() >= 15 {
            self.follow = None;
            return;
        }
        let full = self
            .state
            .buffers
            .iter()
            .filter(|b| b.kind == "private" || b.kind == "channel")
            .find(|b| b.server == *server && b.name().eq_ignore_ascii_case(name))
            .map(|b| b.full_name.clone());
        if let Some(full) = full {
            self.select(full);
        }
    }

    // The new offers of the last lines of each buffer, also the hidden server buffers, where
    // WeeChat shows an unknown CTCP.
    fn scan_offers(&mut self) {
        if !transfer::ENABLED {
            return;
        }
        let now = chrono::Local::now().timestamp();
        let mut new = Vec::new();
        for b in &self.state.buffers {
            for l in b.lines.iter().rev().take(5) {
                if now - l.time < transfer::FRESH
                    && let Some(o) = transfer::parse_offer(l)
                    && !self.seen_codes.contains(&o.code)
                {
                    new.push(o);
                }
            }
        }
        for o in new {
            self.seen_codes.insert(o.code.clone());
            self.next_xfer += 1;
            self.toast(format!(
                "{} sends you {} ({}): M-y accept, M-n no",
                o.nick,
                o.name,
                transfer::human(o.size)
            ));
            self.transfers.push(Transfer {
                id: self.next_xfer,
                incoming: true,
                nick: o.nick,
                name: o.name,
                size: o.size,
                code: o.code,
                state: transfer::State::Offered,
            });
        }
    }

    fn send_file(&mut self, nick: &str, path: &str) {
        let path = match path.strip_prefix("~/") {
            Some(rest) => {
                std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(rest)
            }
            None => std::path::PathBuf::from(path),
        };
        let size = match std::fs::metadata(&path) {
            Ok(m) if m.is_file() => m.len(),
            _ => {
                self.toast(format!("no file {}", path.display()));
                return;
            }
        };
        let Some(ptr) = self.buffer().map(|b| b.ptr.clone()) else {
            return;
        };
        let name = transfer::safe_name(
            &path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
        );
        let code = transfer::new_code();
        self.next_xfer += 1;
        let id = self.next_xfer;
        transfer::send(id, &path, &code, &name, self.xfers.clone());
        self.send(format!(
            "input {ptr} /ctcp {nick} {} {code} {size} {name}",
            transfer::CTCP
        ));
        self.seen_codes.insert(code.clone());
        self.transfers.push(Transfer {
            id,
            incoming: false,
            nick: nick.to_string(),
            name,
            size,
            code,
            state: transfer::State::Running,
        });
        self.toast(format!("offered to {nick}, waiting"));
    }

    pub fn on_transfer(&mut self, id: u64, res: Result<std::path::PathBuf, String>) {
        let Some(t) = self.transfers.iter_mut().find(|t| t.id == id) else {
            return;
        };
        let msg = match &res {
            Ok(p) if t.incoming => format!("saved {}", p.display()),
            Ok(_) => format!("{} has {}", t.nick, t.name),
            Err(e) => format!("{}: {e}", t.name),
        };
        t.state = match res {
            Ok(p) => transfer::State::Done(p),
            Err(e) => transfer::State::Failed(e),
        };
        self.toast(msg);
    }

    // The newest offer that waits, for M-y and M-n.
    fn pending(&self) -> Option<u64> {
        self.transfers
            .iter()
            .rev()
            .find(|t| t.state == transfer::State::Offered)
            .map(|t| t.id)
    }

    pub fn xfer_act(&mut self, id: u64, act: XAct) {
        let Some(i) = self.transfers.iter().position(|t| t.id == id) else {
            return;
        };
        match act {
            XAct::Accept if self.transfers[i].state == transfer::State::Offered => {
                let t = &mut self.transfers[i];
                t.state = transfer::State::Running;
                transfer::receive(id, &t.code, &t.name, self.xfers.clone());
            }
            XAct::Decline if self.transfers[i].state == transfer::State::Offered => {
                self.transfers[i].state = transfer::State::Declined;
            }
            XAct::Open => {
                if let transfer::State::Done(p) = self.transfers[i].state.clone() {
                    self.open_file(&p);
                }
            }
            XAct::Dismiss => {
                self.transfers.remove(i);
            }
            _ => {}
        }
    }

    // An image opens in the big view, each other file with xdg-open.
    fn open_file(&mut self, path: &std::path::Path) {
        let key = format!("file://{}", path.display());
        if !self.previews.contains(&key)
            && let Some(img) = preview::load_local(path)
        {
            let th = preview::image_thumb(&self.picker, img, self.ui.image_size);
            self.previews
                .insert(key.clone(), Preview::Image(Box::new(th)));
        }
        if matches!(self.previews.get(&key), Some(Preview::Image(_))) {
            self.show_image(vec![key], 0);
        } else {
            xdg_open(&path.to_string_lossy());
        }
    }

    // Tab: a command at the start, :name for an emoji, else a nick. Tab again gives the next
    // match in place of the last one.
    fn complete(&mut self) {
        let end = self.byte_at(self.cursor);
        if let Some(c) = self.comp.as_mut()
            && c.start + c.len == end
            && c.choices.len() > 1
        {
            c.idx = (c.idx + 1) % c.choices.len();
            let next = c.choices[c.idx].clone();
            let (start, len) = (c.start, c.len);
            c.len = next.len();
            self.input.replace_range(start..start + len, &next);
            self.cursor = self.input[..start + next.len()].chars().count();
            return;
        }
        let start = self.input[..end].rfind(' ').map_or(0, |i| i + 1);
        let word = self.input[start..end].to_lowercase();
        if word.is_empty() {
            return;
        }
        let choices: Vec<String> = if start == 0 && word.starts_with('/') {
            crate::emoji::COMMANDS
                .iter()
                .filter(|c| c.starts_with(&word))
                .map(|c| format!("{c} "))
                .collect()
        } else if let Some(name) = word.strip_prefix(':') {
            crate::emoji::starting(name)
                .into_iter()
                .map(String::from)
                .collect()
        } else {
            let suffix = if start == 0 { ": " } else { " " };
            self.buffer()
                .map(|b| {
                    b.nicks
                        .iter()
                        .filter(|n| n.name.to_lowercase().starts_with(&word))
                        .map(|n| format!("{}{suffix}", n.name))
                        .collect()
                })
                .unwrap_or_default()
        };
        let Some(first) = choices.first().cloned() else {
            return;
        };
        self.input.replace_range(start..end, &first);
        self.cursor = self.input[..start + first.len()].chars().count();
        self.comp = Some(Completion {
            start,
            len: first.len(),
            choices,
            idx: 0,
        });
    }

    // A typed ":name:" becomes its emoji.
    fn emoji_code(&mut self) {
        let end = self.byte_at(self.cursor);
        let start = self.input[..end].rfind(' ').map_or(0, |i| i + 1);
        let word = &self.input[start..end];
        if let Some(name) = word.strip_prefix(':').and_then(|w| w.strip_suffix(':'))
            && let Some(e) = crate::emoji::get(&name.to_lowercase())
        {
            self.input.replace_range(start..end, e);
            self.cursor = self.input[..start + e.len()].chars().count();
        }
    }

    fn open_link(&self) {
        let url = self.buffer().and_then(|b| {
            b.lines
                .iter()
                .rev()
                .find_map(|l| l.urls.last().map(|r| l.message[r.clone()].to_string()))
        });
        if let Some(url) = url {
            xdg_open(&url);
        }
    }

    pub fn is_video(&self, url: &str) -> bool {
        matches!(self.previews.get(url), Some(Preview::Card(c)) if c.card.video)
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), std::time::Instant::now()));
    }

    // A video plays in its slot. The second time it fills the screen.
    fn play(&mut self, url: &str) {
        if self.player.as_ref().is_some_and(|p| p.url == url) {
            self.video_full = true;
            return;
        }
        self.next_video += 1;
        self.video_full = false;
        self.player = Some(Player::start(
            url.to_string(),
            self.next_video,
            self.videos.clone(),
        ));
        self.toast("loading the video");
    }

    pub fn stop_video(&mut self) {
        self.player = None;
        self.video_full = false;
    }

    pub fn on_video(&mut self, id: u64, ev: VideoEvent) {
        let Some(p) = self.player.as_mut().filter(|p| p.id == id) else {
            return;
        };
        match ev {
            VideoEvent::Frame(img) => {
                if p.frame.is_none() {
                    self.toast = None;
                }
                p.frame = Some(self.picker.new_resize_protocol(img));
            }
            VideoEvent::End(err) => {
                self.stop_video();
                if let Some(e) = err {
                    self.toast(format!("video: {e}"));
                }
            }
        }
    }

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

    // An image with a preview opens in the big view, a video plays, each other link opens in
    // the browser.
    fn open_url(&mut self, url: &str, browser: bool) {
        if !browser && self.is_video(url) {
            // A video site opens in mpv, which gets the stream with yt-dlp. A video file plays
            // in its slot.
            if preview::is_video_site(url) {
                video::open_mpv(url);
                self.toast("opening the video in mpv");
            } else {
                self.play(url);
            }
            return;
        }
        if !browser && matches!(self.previews.get(url), Some(Preview::Image(_))) {
            let items = self.image_urls();
            let index = items.iter().position(|u| u == url).unwrap_or(0);
            self.show_image(items, index);
            if self.viewer.is_none() {
                xdg_open(url);
            }
            return;
        }
        xdg_open(url);
    }

    // The URLs of the buffer that have an image preview, oldest first.
    pub fn image_urls(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        if let Some(b) = self.buffer() {
            for l in &b.lines {
                for r in &l.urls {
                    let u = &l.message[r.clone()];
                    if matches!(self.previews.get(u), Some(Preview::Image(_)))
                        && !out.iter().any(|o| o == u)
                    {
                        out.push(u.to_string());
                    }
                }
            }
        }
        out
    }

    fn show_image(&mut self, items: Vec<String>, index: usize) {
        let Some(url) = items.get(index).cloned() else {
            return;
        };
        let Some(Preview::Image(th)) = self.previews.get(&url) else {
            return;
        };
        let full = th.full.clone();
        self.viewer = Some(Viewer {
            url,
            size: (full.width(), full.height()),
            proto: self.picker.new_resize_protocol(full),
            items,
            index,
        });
    }

    fn step_image(&mut self, delta: isize) {
        let Some(v) = self.viewer.take() else { return };
        let n = v.items.len().max(1) as isize;
        let i = (v.index as isize + delta).rem_euclid(n) as usize;
        let items = v.items.clone();
        self.viewer = Some(v);
        self.show_image(items, i);
    }

    fn open_target(&mut self, t: Target, browser: bool) {
        match t {
            Target::Url(u) => self.open_url(&u, browser),
            Target::Menu => self.menu = true,
            Target::Topic => self.topic_view = true,
            Target::Switcher => self.switcher = Some(Switcher::default()),
            Target::Info(u) => self.link_info = Some(u),
            Target::View(v) => self.go_view(v),
            Target::Jump(time, text) => self.jump_to(time, text),
            Target::Insert(text) => {
                self.comp = None;
                self.input = text;
                self.cursor = self.input.chars().count();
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

    fn menu_action(&mut self, i: usize) {
        self.menu = false;
        match i {
            0 => {
                self.notice = None;
                self.settings = Some(Page::default());
            }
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

    pub fn open_profile(&mut self, nick: String) {
        self.profile = Some(Profile {
            nick,
            tab: 0,
            scroll: 0,
        });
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

    fn keep_theme(&mut self) {
        self.theme_picker = None;
        self.ui.theme = Some(theme::get().name.clone());
        self.save();
    }

    // The word before the cursor selects the nick of the links panel. No word clears it.
    fn filter_word(&mut self) {
        let end = self.byte_at(self.cursor);
        let start = self.input[..end].trim_end().rfind(' ').map_or(0, |i| i + 1);
        let word = self.input[start..end].trim().trim_end_matches([':', ',']);
        self.nick_filter = (!word.is_empty()).then(|| {
            self.buffer()
                .and_then(|b| b.nicks.iter().find(|n| n.name.eq_ignore_ascii_case(word)))
                .map_or_else(|| word.to_string(), |n| n.name.clone())
        });
    }

    fn recall(&mut self, older: bool) {
        let n = self.history.len();
        let next = match (self.hist, older) {
            (None, true) if n > 0 => Some(n - 1),
            (Some(i), true) => Some(i.saturating_sub(1)),
            (Some(i), false) if i + 1 < n => Some(i + 1),
            _ => None,
        };
        if next.is_none() && self.hist.is_none() {
            return;
        }
        if self.hist.is_none() {
            self.draft = self.input.clone();
        }
        self.hist = next;
        self.input = match next {
            Some(i) => self.history[i].clone(),
            None => std::mem::take(&mut self.draft),
        };
        self.cursor = self.input.chars().count();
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
            .filter(|b| s.all || Some(b.full_name.as_str()) == self.current.as_deref())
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

    // The topic becomes editable in its popup; Enter sends it as /topic.
    fn start_topic_edit(&mut self) {
        let topic = self
            .buffer()
            .map(|b| b.title.split_whitespace().collect::<Vec<_>>().join(" "))
            .unwrap_or_default();
        let n = topic.chars().count();
        self.topic_edit = Some((topic, n));
    }

    fn info_act(&mut self, h: InfoHit) {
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
                self.toast("link copied".to_string());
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
    fn line_at(&self, row: u16) -> Option<usize> {
        let n = (*self.chat_lines.get((row - self.chat_rect.y) as usize)?)?;
        let b = self.buffer()?;
        let i = n - (b.pushed as i64 - b.lines.len() as i64);
        usize::try_from(i).ok().filter(|i| *i < b.lines.len())
    }

    fn reply_to(&mut self, i: usize) {
        let Some(l) = self.buffer().and_then(|b| b.lines.get(i)) else {
            return;
        };
        if let (Kind::Msg | Kind::Action, Some(nick)) = (l.kind, l.nick.clone()) {
            self.reply = Some(Reply {
                nick,
                time: l.time,
                text: l.message.clone(),
                id: l.id.clone(),
            });
        }
    }

    // Replies to the newest message of another nick, then to the one before it.
    fn reply_older(&mut self) {
        let Some(b) = self.buffer() else { return };
        let (_, hidden) = crate::react::reactions(&b.lines);
        let from = self.reply.as_ref().and_then(|r| {
            let at = |l: &Line| l.time == r.time && l.message == r.text;
            b.lines.iter().rposition(at)
        });
        let older = (0..from.unwrap_or(b.lines.len())).rev().find(|i| {
            let l = &b.lines[*i];
            matches!(l.kind, Kind::Msg | Kind::Action) && !l.own && !hidden.contains(i)
        });
        if let Some(i) = older {
            self.reply_to(i);
            self.jump = self.reply.as_ref().map(|r| (r.time, r.text.clone()));
        }
    }

    fn go_hit(&mut self, i: usize) {
        let Some(h) = self.search_hits().into_iter().nth(i) else {
            return;
        };
        self.search = None;
        if self.current.as_deref() != Some(h.full.as_str()) {
            self.select(h.full);
        }
        self.jump_to(h.time, h.message);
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

    // The buffers that match the query of the switcher. With no query, the active ones first.
    pub fn switcher_hits(&self) -> Vec<&Buffer> {
        let q = self.switcher.as_ref().map_or("", |s| s.query.as_str());
        let mut hits: Vec<(i32, &Buffer)> = self
            .shown()
            .filter_map(|b| {
                let s = if q.is_empty() {
                    (b.highlights > 0) as i32 * 2 + (b.unread > 0) as i32
                } else {
                    fuzzy(q, b.name())?
                };
                Some((s, b))
            })
            .collect();
        hits.sort_by_key(|(s, b)| (std::cmp::Reverse(*s), b.number));
        hits.into_iter().map(|(_, b)| b).take(12).collect()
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
                if let Some((id, act)) = find(&self.xfer_hits, pos) {
                    self.xfer_act(id, act);
                    return;
                }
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

    pub fn popup_open(&self) -> bool {
        self.menu
            || self.topic_view
            || self.switcher.is_some()
            || self.theme_picker.is_some()
            || self.search.is_some()
            || self.link_info.is_some()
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

    // Make the tiles of these images cols wide in the bg of the theme, when they are not.
    pub fn tiles(&mut self, urls: &[String], cols: u16) {
        let bg = theme::get().bg;
        for url in urls {
            if let Some(Preview::Image(th)) = self.previews.get_mut(url)
                && th
                    .mini
                    .as_ref()
                    .is_none_or(|m| m.cols != cols || m.bg != Some(bg))
            {
                th.mini = Some(preview::tile(&self.picker, &th.full, cols, bg));
            }
        }
    }

    pub fn avatar(&mut self, nick: &str, cols: u16) -> &mut preview::Mini {
        let th = theme::get();
        let key = format!("{}:{}:{cols}", nick.to_lowercase(), th.name);
        let (fg, bg) = (th.nick(nick), theme::mix(th.nick(nick), th.bg, 0.14));
        let picker = &self.picker;
        self.avatars
            .entry(key)
            .or_insert_with(|| preview::identicon(picker, nick, fg, bg, cols))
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

    // A paste is one text in the field that is open. A line break becomes a space, so it never
    // sends a message.
    pub fn on_paste(&mut self, text: &str) {
        let text: String = text
            .replace("\r\n", " ")
            .chars()
            .map(|c| {
                if matches!(c, '\n' | '\r' | '\t') {
                    ' '
                } else {
                    c
                }
            })
            .filter(|c| !c.is_control())
            .collect();
        let insert = |s: &mut String, cur: &mut usize| {
            let at = s.char_indices().nth(*cur).map_or(s.len(), |(i, _)| i);
            s.insert_str(at, &text);
            *cur += text.chars().count();
        };
        if let Some(s) = self.editing.as_mut().filter(|_| self.settings.is_some()) {
            s.push_str(&text);
        } else if let Some(s) = self.switcher.as_mut() {
            s.query.push_str(&text);
            s.sel = 0;
        } else if let Some(s) = self.search.as_mut() {
            s.query.push_str(&text);
            s.sel = 0;
        } else if let Some((s, cur)) = self.topic_edit.as_mut() {
            insert(s, cur);
        } else if !self.popup_open()
            && self.settings.is_none()
            && self.viewer.is_none()
            && self.profile.is_none()
            && self.daily.is_none()
            && self.hint.is_none()
            && !self.video_full
            && !self.gallery
        {
            self.comp = None;
            insert(&mut self.input, &mut self.cursor);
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
            if let Some((text, cur)) = self.topic_edit.as_mut() {
                let at = |s: &str, c: usize| s.char_indices().nth(c).map_or(s.len(), |(i, _)| i);
                let n = text.chars().count();
                match k.code {
                    KeyCode::Enter => {
                        if !matches!(self.conn, Conn::Up(_)) {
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
            KeyCode::Char('y') if alt => {
                if let Some(id) = self.pending() {
                    self.xfer_act(id, XAct::Accept);
                }
            }
            KeyCode::Char('n') if alt => {
                if let Some(id) = self.pending() {
                    self.xfer_act(id, XAct::Decline);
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

// "//text" is the text "/text", as in WeeChat.
fn is_command(text: &str) -> bool {
    text.starts_with('/') && !text.starts_with("//")
}

// The value of a message tag (https://ircv3.net/specs/extensions/message-tags#escaping-values).
fn escape_tag(v: &str) -> String {
    v.chars().fold(String::new(), |mut s, c| {
        match c {
            ';' => s.push_str("\\:"),
            ' ' => s.push_str("\\s"),
            '\\' => s.push_str("\\\\"),
            '\r' => s.push_str("\\r"),
            '\n' => s.push_str("\\n"),
            _ => s.push(c),
        }
        s
    })
}

// The input for WeeChat that answers a message. In a channel the text names the nick, for the
// clients that do not show replies.
fn answer(b: &Buffer, r: &Reply, text: &str) -> String {
    if is_command(text) {
        return text.to_string();
    }
    let named = b.kind != "private" && crate::model::strip_me(text, &r.nick) == text;
    let text = if named {
        format!("{}: {}", r.nick, text.strip_prefix('/').unwrap_or(text))
    } else {
        text.to_string()
    };
    // WeeChat shows an own message of /quote only when the server echoes it. An echo has an id.
    let mine = b.lines.iter().rev().find(|l| l.own && l.kind == Kind::Msg);
    match &r.id {
        Some(id) if mine.is_none_or(|l| l.id.is_some()) && !b.channel.is_empty() => format!(
            "/quote @+draft/reply={} PRIVMSG {} :{}",
            escape_tag(id),
            b.channel,
            if named {
                &text
            } else {
                text.strip_prefix('/').unwrap_or(&text)
            }
        ),
        _ => text,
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

// The mouse pointer of the terminal: a hand over a target, else the default (OSC 22, foot
// and kitty, https://codeberg.org/dnkl/foot/src/branch/master/osc-22.md).
pub fn set_pointer(hand: bool) {
    use std::io::Write;
    let mut out = std::io::stdout();
    let shape = if hand { "pointer" } else { "default" };
    let _ = write!(out, "\x1b]22;{shape}\x1b\\");
    let _ = out.flush();
}

// OSC 52 puts the text on the clipboard of the terminal: foot, kitty and tmux know it.
fn copy_osc52(text: &str) {
    use std::io::Write;
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{}\x07", base64(text.as_bytes()));
    let _ = out.flush();
}

// The server (from -server) and the name of the buffer that a /query or a /join opens. /q and
// /j are the default aliases of WeeChat. Of a list of names, the first one opens.
fn opens(text: &str) -> Option<(Option<String>, String)> {
    let mut words = text.split_whitespace();
    let cmd = words.next()?.to_lowercase();
    if !["/query", "/q", "/join", "/j"].contains(&cmd.as_str()) {
        return None;
    }
    let mut server = None;
    while let Some(w) = words.next() {
        match w {
            "-server" => server = Some(words.next()?.to_string()),
            "-noswitch" => return None,
            _ => {
                let name = w.split(',').next().filter(|n| !n.is_empty())?;
                let bare = cmd.starts_with("/j") && !name.starts_with(['#', '&', '+', '!']);
                let name = if bare {
                    format!("#{name}")
                } else {
                    name.to_string()
                };
                return Some((server, name));
            }
        }
    }
    None
}

// OSC 777 asks the terminal for a desktop notification. foot shows it only when its window
// has no focus (foot.ini(5), desktop-notifications). The text comes from others: no control codes.
fn notify(title: &str, body: &str) {
    use std::io::Write;
    // The title ends at the first ";", the text may have more (foot osc.c, OSC 777).
    let clean = |s: &str, max: usize| -> String {
        s.chars().filter(|c| !c.is_control()).take(max).collect()
    };
    let mut out = std::io::stdout();
    let _ = write!(
        out,
        "\x1b]777;notify;{};{}\x1b\\",
        clean(title, 60).replace(';', ","),
        clean(body, 200)
    );
    let _ = out.flush();
}

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn mtime(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn ctrl_of(k: &KeyEvent) -> bool {
    k.modifiers.contains(KeyModifiers::CONTROL)
}

fn find<T: Clone>(list: &[(Rect, T)], pos: Position) -> Option<T> {
    list.iter()
        .find(|(r, _)| r.contains(pos))
        .map(|(_, t)| t.clone())
}

fn xdg_open(url: &str) {
    detach(Command::new("xdg-open").arg(url));
}

// A thread waits for the child, so it does not stay as a zombie.
pub fn detach(cmd: &mut Command) -> bool {
    match cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // An app with the open private buffer irc.x.kim and the channel irc.x.#a.
    fn app() -> (App, tokio::sync::mpsc::UnboundedReceiver<String>) {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let (cmd, sent) = tokio::sync::mpsc::unbounded_channel();
        let mut a = App::new(
            cmd,
            UiConfig::default(),
            // No folder can be made there, so a test never writes a config.
            "/dev/null/config.toml".into(),
            Picker::halfblocks(),
            preview::client().unwrap(),
            tokio::sync::mpsc::unbounded_channel().0,
            tokio::sync::mpsc::unbounded_channel().0,
            tokio::sync::mpsc::unbounded_channel().0,
        );
        a.conn = Conn::Up("4".into());
        for (ptr, name, kind) in [("0x1", "#a", "channel"), ("0x2", "kim", "private")] {
            a.state.buffers.push(Buffer {
                ptr: ptr.into(),
                full_name: format!("irc.x.{name}"),
                short_name: name.into(),
                channel: name.into(),
                kind: kind.into(),
                asked: true,
                ..Default::default()
            });
        }
        a.current = Some("irc.x.kim".into());
        (a, sent)
    }

    fn buffer_event(id: &str, ptr: &str, name: &str) -> Event {
        use crate::proto::{Hdata, Item, Message, Obj};
        Event::Message(Message {
            id: id.into(),
            objects: vec![Obj::Hda(Hdata {
                path: vec!["buffer".into()],
                items: vec![Item {
                    pointers: vec![ptr.into()],
                    values: [("full_name".to_string(), Obj::Str(Some(name.into())))].into(),
                }],
            })],
        })
    }

    fn press(a: &mut App, code: KeyCode, mods: KeyModifiers) {
        a.on_key(KeyEvent::new(code, mods));
    }

    #[test]
    fn a_private_draft_never_goes_to_another_buffer() {
        let (mut a, _sent) = app();
        a.on_paste("only for kim");
        a.on_relay(buffer_event("_buffer_renamed", "0x2", "irc.x.kim_away"));
        assert_eq!(a.current.as_deref(), Some("irc.x.kim_away"));
        assert_eq!(a.input, "only for kim");
        a.on_relay(buffer_event("_buffer_closing", "0x2", "irc.x.kim_away"));
        assert_eq!(a.current.as_deref(), Some("irc.x.#a"));
        assert_eq!(a.input, "");
        press(&mut a, KeyCode::Up, KeyModifiers::NONE);
        assert_eq!(a.input, "only for kim");
    }

    #[test]
    fn a_text_without_a_buffer_stays_in_the_input() {
        let (mut a, mut rx) = app();
        a.on_relay(Event::Connected("4".into()));
        while rx.try_recv().is_ok() {}
        a.input = "hello".into();
        a.submit();
        assert_eq!(a.input, "hello");
        assert!(a.toast.is_some());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_broken_config_says_why() {
        let (mut a, _rx) = app();
        a.config_path = std::env::temp_dir().join(format!("tjattui-bad-{}", std::process::id()));
        std::fs::write(&a.config_path, "[ui]\nstatz = false\n").unwrap();
        a.check_config();
        std::fs::remove_file(&a.config_path).unwrap();
        let toast = a.toast.unwrap().0;
        assert!(toast.contains("statz") && !toast.contains('\n'), "{toast}");
    }

    #[test]
    fn a_paste_does_not_send() {
        let (mut a, mut sent) = app();
        a.on_paste("one\r\ntwo\nthree\u{1b}[31m");
        assert_eq!(a.input, "one two three[31m");
        assert!(sent.try_recv().is_err());
        a.search = Some(Search::default());
        a.on_paste("find");
        assert_eq!(a.search.as_ref().unwrap().query, "find");
        assert_eq!(a.input, "one two three[31m");
    }

    #[test]
    fn down_brings_the_draft_back() {
        let (mut a, _sent) = app();
        a.history = vec!["old".into()];
        a.on_paste("draft");
        press(&mut a, KeyCode::Up, KeyModifiers::NONE);
        assert_eq!(a.input, "old");
        press(&mut a, KeyCode::Down, KeyModifiers::NONE);
        assert_eq!(a.input, "draft");
    }

    #[test]
    fn the_topic_goes_to_its_own_channel() {
        let (mut a, mut sent) = app();
        a.current = Some("irc.x.#a".into());
        for (text, want) in [
            ("#rust is nice", "input 0x1 /topic #a #rust is nice"),
            ("", "input 0x1 /topic #a -delete"),
        ] {
            a.topic_view = true;
            a.topic_edit = Some((text.into(), 0));
            press(&mut a, KeyCode::Char('a'), KeyModifiers::CONTROL);
            press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
            assert_eq!(sent.try_recv().unwrap(), want);
        }
        a.conn = Conn::Down("gone".into());
        a.topic_view = true;
        a.topic_edit = Some(("new".into(), 0));
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert!(sent.try_recv().is_err());
        assert!(a.topic_edit.is_some());
    }

    #[test]
    fn popups_take_keys_and_clicks_before_the_page_behind_them() {
        let (mut a, _sent) = app();
        a.gallery = true;
        a.menu = true;
        press(&mut a, KeyCode::Esc, KeyModifiers::NONE);
        assert!(a.gallery && !a.menu);
        a.gallery = false;
        let panels = a.ui.panels.clone();
        a.closers = vec![(Rect::new(0, 0, 9, 9), panels[0].clone())];
        a.link_info = Some("https://x.example".into());
        a.on_mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 1,
            row: 1,
            modifiers: KeyModifiers::NONE,
        });
        assert_eq!(a.ui.panels, panels);
        assert!(a.link_info.is_none());
    }

    #[test]
    fn the_settings_page_outlives_a_buffer() {
        let (mut a, _sent) = app();
        a.settings = Some(Page { tab: 6, row: 1 });
        a.state.buffers.clear();
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert!(a.settings.is_some());
    }

    fn row_at(a: &App, tab: &str, label: &str) -> Page {
        let tab = settings::SECTIONS.iter().position(|s| *s == tab).unwrap();
        let rows = settings::rows(a, tab);
        let row = rows.iter().position(|r| r.label == label).unwrap();
        Page { tab, row }
    }

    #[test]
    fn each_settings_row_changes_its_value() {
        let (mut a, _sent) = app();
        for tab in 0..settings::SECTIONS.len() {
            for row in 0..settings::rows(&a, tab).len() {
                let page = Page { tab, row };
                a.settings = Some(page);
                let r = settings::rows(&a, tab).swap_remove(row);
                assert!(r.label.chars().count() <= 34, "{}", r.label);
                assert!(!r.help.is_empty());
                match r.value {
                    Value::Switch(flag) => {
                        press(&mut a, KeyCode::Left, KeyModifiers::NONE);
                        assert!(!*flag(&mut a.ui), "{}", r.label);
                        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
                        assert!(*flag(&mut a.ui), "{}", r.label);
                    }
                    Value::Step(show, _) => {
                        let old = show(&a.ui);
                        press(&mut a, KeyCode::Right, KeyModifiers::NONE);
                        assert_ne!(show(&a.ui), old, "{}", r.label);
                        press(&mut a, KeyCode::Left, KeyModifiers::NONE);
                        assert_eq!(show(&a.ui), old, "{}", r.label);
                    }
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn settings_move_a_panel_and_follow_it() {
        let (mut a, _sent) = app();
        a.settings = Some(row_at(&a, "sidebar", "panel: images"));
        press(&mut a, KeyCode::Right, KeyModifiers::NONE);
        assert_eq!(a.ui.panels[..2], ["links", "images"]);
        assert_eq!(a.settings, Some(row_at(&a, "sidebar", "panel: images")));
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert!(!a.ui.panels.contains(&"images".to_string()));
        assert_eq!(a.settings, Some(row_at(&a, "sidebar", "panel: images")));
    }

    #[test]
    fn settings_ignore_a_nick_and_ask_for_the_lines_again() {
        let (mut a, mut sent) = app();
        a.settings = Some(row_at(&a, "ignored", "ignore a nick"));
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        a.on_paste("linkbot");
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(a.ui.ignored_nicks, ["linkbot"]);
        assert_eq!(sent.try_recv().unwrap(), relay::BUFFERS);
        assert!(a.state.buffers.iter().all(|b| !b.asked));
        a.settings = Some(row_at(&a, "ignored", "linkbot"));
        press(&mut a, KeyCode::Enter, KeyModifiers::NONE);
        assert!(a.ui.ignored_nicks.is_empty());
        assert_eq!(sent.try_recv().unwrap(), relay::BUFFERS);
    }

    #[test]
    fn copies_wide_text_without_gaps() {
        let area = Rect::new(0, 0, 12, 1);
        let mut screen = ratatui::buffer::Buffer::empty(area);
        screen.set_string(0, 0, "日本👍ok", ratatui::style::Style::new());
        let (from, to) = (Position::new(0, 0), Position::new(11, 0));
        assert_eq!(selected_text(&screen, area, from, to), "日本👍ok");
    }

    #[test]
    fn scores_fuzzy() {
        assert!(fuzzy("sty", "#stylesroom").is_some());
        assert!(fuzzy("srm", "#stylesroom").is_some());
        assert!(fuzzy("xyz", "#stylesroom").is_none());
        assert!(fuzzy("lin", "#linux.se") > fuzzy("lin", "#libera-ninjas"));
    }

    #[test]
    fn finds_the_buffer_that_a_command_opens() {
        let name = |s: &str| opens(s).map(|(srv, n)| (srv.unwrap_or_default(), n));
        let some = |srv: &str, n: &str| Some((srv.to_string(), n.to_string()));
        assert_eq!(name("/query zed hi there"), some("", "zed"));
        assert_eq!(name("/q zed"), some("", "zed"));
        assert_eq!(name("/query -server oftc zed"), some("oftc", "zed"));
        assert_eq!(name("/join #a,#b key"), some("", "#a"));
        assert_eq!(name("/j rust"), some("", "#rust"));
        assert_eq!(name("/query -noswitch zed"), None);
        assert_eq!(name("/join"), None);
        assert_eq!(name("/msg zed hi"), None);
        assert_eq!(name("say /query zed"), None);
    }

    #[test]
    fn encodes_base64() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64("hej ♥".as_bytes()), "aGVqIOKZpQ==");
    }

    #[test]
    fn selects_like_a_terminal() {
        let area = Rect::new(0, 0, 6, 3);
        let mut b = ratatui::buffer::Buffer::empty(area);
        b.set_string(0, 0, "abc", ratatui::style::Style::new());
        b.set_string(0, 1, "defgh", ratatui::style::Style::new());
        b.set_string(0, 2, "ij", ratatui::style::Style::new());
        let t = selected_text(&b, area, Position::new(1, 0), Position::new(0, 2));
        assert_eq!(t, "bc\ndefgh\ni");
        let back = selected_text(&b, area, Position::new(0, 2), Position::new(1, 0));
        assert_eq!(back, t);
    }

    #[test]
    fn answers_a_message() {
        let mut b = Buffer {
            kind: "channel".into(),
            channel: "#lab".into(),
            ..Default::default()
        };
        let mut r = Reply {
            nick: "kim".into(),
            time: 1,
            text: "hi".into(),
            id: Some("a;b c".into()),
        };
        let tag = "/quote @+draft/reply=a\\:b\\sc PRIVMSG";
        assert_eq!(answer(&b, &r, "yes"), format!("{tag} #lab :kim: yes"));
        assert_eq!(answer(&b, &r, "Kim, yes"), format!("{tag} #lab :Kim, yes"));
        assert_eq!(answer(&b, &r, "//etc"), format!("{tag} #lab :kim: /etc"));
        assert_eq!(answer(&b, &r, "/me waves"), "/me waves");
        // Without an echo of the server, WeeChat does not show the text of /quote.
        b.lines = crate::preview::tests::buffer(&["mine"]).lines;
        (b.lines[0].own, b.lines[0].kind) = (true, Kind::Msg);
        assert_eq!(answer(&b, &r, "yes"), "kim: yes");
        b.lines.clear();
        (b.kind, b.channel) = ("private".into(), "kim".into());
        assert_eq!(answer(&b, &r, "//etc"), format!("{tag} kim :/etc"));
        r.id = None;
        assert_eq!(answer(&b, &r, "yes"), "yes");
    }

    #[test]
    fn labels_hints() {
        assert_eq!(hint_label(0, 3), "a");
        assert_eq!(hint_label(2, 3), "d");
        assert_eq!(hint_label(25, 26), "m");
        assert_eq!(hint_label(0, 27), "aa");
        assert_eq!(hint_label(27, 30), "ss");
    }
}
