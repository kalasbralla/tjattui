// The rows of the F1 settings page. App changes the values, ui/popups.rs draws them.
use crate::app::App;
use crate::config::{Air, ImageSize, MsgStyle, PANELS, UiConfig};

pub const SECTIONS: [&str; 8] = [
    "layout", "sidebar", "messages", "previews", "alerts", "look", "buffers", "ignored",
];

// The open section and the row in it.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Page {
    pub tab: usize,
    pub row: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    Tab(usize),
    Row(usize),
    // The value of a row, as Enter.
    Act(usize),
    // An arrow beside the value of a row.
    Step(usize, i32),
}

pub type Flag = fn(&mut UiConfig) -> &mut bool;

pub enum Value {
    Switch(Flag),
    // A number or a choice: its text, and a step to the next or the one before.
    Step(fn(&UiConfig) -> String, fn(&mut UiConfig, i32)),
    Text(fn(&mut UiConfig) -> &mut String),
    Theme,
    Panel(&'static str),
    Buffer(String),
    Ignored(String),
    Ignore,
    // The triggers in WeeChat for the reactions and the typing notices.
    Trigger,
}

pub struct Row {
    pub label: String,
    pub help: &'static str,
    // The key that does the same outside of the page.
    pub key: &'static str,
    pub value: Value,
}

fn row(label: &str, key: &'static str, help: &'static str, value: Value) -> Row {
    Row {
        label: label.to_string(),
        help,
        key,
        value,
    }
}

fn cycle<T: Copy + PartialEq>(all: &[T], v: &mut T, d: i32) {
    let i = all.iter().position(|x| x == v).unwrap_or(0) as i32;
    *v = all[(i + d).rem_euclid(all.len() as i32) as usize];
}

fn bump(v: &mut u16, d: i32, min: i32, max: i32) {
    *v = (*v as i32 + d).clamp(min, max) as u16;
}

pub fn rows(app: &App, tab: usize) -> Vec<Row> {
    use Value::*;
    match SECTIONS[tab] {
        "layout" => vec![
            row(
                "minimal mode",
                "F4",
                "Only the chat and the sidebar: no channel list, stat row or footer.",
                Switch(|u| &mut u.minimal),
            ),
            row(
                "channel list",
                "F3",
                "The list of buffers at the left. Minimal mode hides it.",
                Switch(|u| &mut u.buffer_list),
            ),
            row(
                "channel list width",
                "",
                "In columns, at most a third of the window. You can also drag its edge.",
                Step(
                    |u| u.list_width.to_string(),
                    |u, d| bump(&mut u.list_width, d, 16, 80),
                ),
            ),
            row(
                "stat row",
                "F5",
                "The numbers above the chat. Minimal mode hides it.",
                Switch(|u| &mut u.stats),
            ),
            row(
                "channel name on a chip",
                "",
                "The name before the input gets a background in the color of the connection.",
                Switch(|u| &mut u.input_chip),
            ),
        ],
        "sidebar" => {
            let mut v = vec![
                row(
                    "sidebar",
                    "F2",
                    "The panels at the right of the chat.",
                    Switch(|u| &mut u.side_panels),
                ),
                row(
                    "sidebar width",
                    "",
                    "In columns. auto is 30 percent of the window. You can also drag its edge.",
                    Step(
                        |u| match u.side_width {
                            0 => "auto".into(),
                            w => w.to_string(),
                        },
                        |u, d| match (u.side_width, d) {
                            (0, d) if d > 0 => u.side_width = 28,
                            (0..=28, _) if d < 0 => u.side_width = 0,
                            _ => bump(&mut u.side_width, d, 28, 120),
                        },
                    ),
                ),
                row(
                    "images in a row",
                    "",
                    "The tiles in one row of the images panel. The gallery has the same tiles.",
                    Step(
                        |u| u.grid_cols.to_string(),
                        |u, d| bump(&mut u.grid_cols, d, 1, 8),
                    ),
                ),
                row(
                    "mentions of this buffer only",
                    "",
                    "The mentions panel leaves out the other buffers.",
                    Switch(|u| &mut u.mentions_here),
                ),
            ];
            let on = app.ui.panels.iter().map(String::as_str);
            let off = PANELS
                .into_iter()
                .filter(|p| !app.ui.panels.iter().any(|q| q == p));
            for name in on.chain(off) {
                if let Some(p) = PANELS.into_iter().find(|p| *p == name) {
                    let help =
                        "Enter shows or hides the panel. Left and Right move it up and down.";
                    v.push(row(&format!("panel: {p}"), "", help, Panel(p)));
                }
            }
            v
        }
        "messages" => vec![
            row(
                "style",
                "",
                "slack: a header row for each speaker. rail: the nick beside a line. classic: as in WeeChat.",
                Step(
                    |u| u.style.name().into(),
                    |u, d| cycle(&MsgStyle::ALL, &mut u.style, d),
                ),
            ),
            row(
                "timestamps",
                "",
                "The time of the messages.",
                Switch(|u| &mut u.timestamps),
            ),
            row(
                "joins, parts and quits",
                "",
                "Three or more in a row are one row.",
                Switch(|u| &mut u.joins_parts),
            ),
            row(
                "space between speakers",
                "",
                "An empty row: off, after a pause of 3 minutes, or at each new speaker.",
                Step(
                    |u| u.air.name().into(),
                    |u, d| cycle(&Air::ALL, &mut u.air, d),
                ),
            ),
            row(
                "nick column",
                "",
                "In columns, while the sidebar shows. For the styles rail and classic.",
                Step(
                    |u| u.nick_width.to_string(),
                    |u, d| bump(&mut u.nick_width, d, 3, 20),
                ),
            ),
            row(
                "nick column, no sidebar",
                "",
                "In columns, while the sidebar is hidden. For the styles rail and classic.",
                Step(
                    |u| u.nick_width_full.to_string(),
                    |u, d| bump(&mut u.nick_width_full, d, 3, 20),
                ),
            ),
            row(
                "reactions and typing of others",
                "",
                "IRCv3. on adds two triggers to your WeeChat, off removes them.",
                Trigger,
            ),
            row(
                "tell others when you type",
                "",
                "IRCv3 typing notices. WeeChat can then hold back your message for 2 seconds.",
                Switch(|u| &mut u.send_typing),
            ),
        ],
        "previews" => vec![
            row(
                "previews",
                "",
                "Downloads the links that others post. off: tjattui connects only to the relay.",
                Switch(|u| &mut u.previews),
            ),
            row(
                "previews of videos",
                "",
                "Cards of video sites and of video files. They need yt-dlp and ffmpeg.",
                Switch(|u| &mut u.preview_videos),
            ),
            row(
                "image size",
                "",
                "The size of an image in the chat.",
                Step(
                    |u| u.image_size.name().into(),
                    |u, d| cycle(&ImageSize::ALL, &mut u.image_size, d),
                ),
            ),
            row(
                "hide the links of images",
                "",
                "A link that shows as an image leaves the text of the message.",
                Switch(|u| &mut u.hide_image_urls),
            ),
        ],
        "alerts" => vec![
            row(
                "desktop notifications",
                "",
                "The main switch. The terminal decides if and how it shows them.",
                Switch(|u| &mut u.notify),
            ),
            row(
                "for private messages",
                "",
                "Needs desktop notifications to be on.",
                Switch(|u| &mut u.notify_private),
            ),
            row(
                "for mentions",
                "",
                "Your nick or a reply to you in a channel. Needs desktop notifications to be on.",
                Switch(|u| &mut u.notify_mentions),
            ),
            row(
                "glow of mentions",
                "",
                "A mention on the screen pulses slowly. Needs animations to be on.",
                Switch(|u| &mut u.mention_glow),
            ),
        ],
        "look" => vec![
            row(
                "theme",
                "F6",
                "F6 opens the list with a live preview.",
                Theme,
            ),
            row(
                "nerd font icons",
                "",
                "off: plain signs, for a terminal with no Nerd Font.",
                Switch(|u| &mut u.nerd_icons),
            ),
            row(
                "animations",
                "",
                "New lines fade in, popups sweep in, mentions glow.",
                Switch(|u| &mut u.effects),
            ),
            row(
                "name",
                "",
                "The name at the left of the header.",
                Text(|u| &mut u.app_name),
            ),
            row(
                "icon",
                "",
                "The sign after the name in the header.",
                Text(|u| &mut u.app_icon),
            ),
        ],
        "buffers" => app
            .state
            .visible()
            .map(|b| {
                let help =
                    "off: hidden in tjattui. WeeChat keeps the buffer. Alt-H hides the open one.";
                row(b.name(), "", help, Buffer(b.full_name.clone()))
            })
            .collect(),
        _ => {
            let help = "Enter shows the lines of this nick again.";
            let mut v: Vec<Row> = app
                .ui
                .ignored_nicks
                .iter()
                .map(|n| row(n, "", help, Ignored(n.clone())))
                .collect();
            let help = "Hides the lines of a nick. The name bot also hides bot_ and bot`, and * is any text, as in bot*.";
            v.push(row("ignore a nick", "", help, Ignore));
            v
        }
    }
}
