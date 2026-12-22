// What the client asks of the terminal and the desktop.
use std::io::Write;
use std::process::{Command, Stdio};

// The mouse pointer of the terminal: a hand over a target, else the default (OSC 22, foot
// and kitty, https://codeberg.org/dnkl/foot/src/branch/master/osc-22.md).
pub fn set_pointer(hand: bool) {
    let mut out = std::io::stdout();
    let shape = if hand { "pointer" } else { "default" };
    let _ = write!(out, "\x1b]22;{shape}\x1b\\");
    let _ = out.flush();
}

// OSC 52 puts the text on the clipboard of the terminal: foot, kitty and tmux know it.
pub fn copy_osc52(text: &str) {
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{}\x07", base64(text.as_bytes()));
    let _ = out.flush();
}

// OSC 777 asks the terminal for a desktop notification. foot shows it only when its window
// has no focus (foot.ini(5), desktop-notifications). The text comes from others: no control codes.
pub fn notify(title: &str, body: &str) {
    // The title ends at the first ";", the text may have more (foot osc.c, OSC 777).
    let clean = |s: &str, max: usize| -> String {
        let s = s.replace('\n', " ");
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

pub fn xdg_open(url: &str) {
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

    #[test]
    fn encodes_base64() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64("hej ♥".as_bytes()), "aGVqIOKZpQ==");
    }
}
