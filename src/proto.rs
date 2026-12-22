use std::collections::HashMap;
use std::io::Read;
use std::ops::Range;

use anyhow::{Context, Result, bail};

// Wire format: https://weechat.org/files/doc/weechat/stable/weechat_relay_weechat.en.html#messages
#[derive(Debug, Clone, PartialEq)]
pub enum Obj {
    Chr(i8),
    Int(i32),
    Lon(i64),
    Str(Option<String>),
    Buf(Option<Vec<u8>>),
    Ptr(String),
    Tim(i64),
    Htb(Vec<(Obj, Obj)>),
    Hda(Hdata),
    Inf(Option<String>, Option<String>),
    Inl(Vec<Vec<(String, Obj)>>),
    Arr(Vec<Obj>),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hdata {
    pub path: Vec<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub pointers: Vec<String>,
    pub values: HashMap<String, Obj>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: String,
    pub objects: Vec<Obj>,
}

impl Obj {
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Obj::Chr(v) => Some(*v as i64),
            Obj::Int(v) => Some(*v as i64),
            Obj::Lon(v) | Obj::Tim(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Obj::Str(Some(s)) | Obj::Ptr(s) => Some(s),
            _ => None,
        }
    }
}

impl Item {
    pub fn str(&self, key: &str) -> Option<&str> {
        self.values.get(key)?.as_str()
    }

    pub fn int(&self, key: &str) -> Option<i64> {
        self.values.get(key)?.as_int()
    }

    pub fn strs(&self, key: &str) -> Vec<&str> {
        match self.values.get(key) {
            Some(Obj::Arr(v)) => v.iter().filter_map(Obj::as_str).collect(),
            _ => Vec::new(),
        }
    }

    pub fn map(&self, key: &str) -> Option<HashMap<String, String>> {
        match self.values.get(key)? {
            Obj::Htb(pairs) => Some(
                pairs
                    .iter()
                    .filter_map(|(k, v)| Some((k.as_str()?.to_string(), v.as_str()?.to_string())))
                    .collect(),
            ),
            _ => None,
        }
    }
}

impl Message {
    pub fn hdata(&self) -> Option<&Hdata> {
        match self.objects.first()? {
            Obj::Hda(h) => Some(h),
            _ => None,
        }
    }
}

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
    depth: u8,
}

// A frame and its inflated body. WeeChat sends a few MB for the first sync of a big setup.
const MAX_FRAME: usize = 64 << 20;
// WeeChat nests at most hda, then arr or htb, then a scalar.
const MAX_DEPTH: u8 = 8;

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.pos.checked_add(n).is_none_or(|end| end > self.b.len()) {
            bail!("truncated message");
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into()?))
    }

    fn count(&mut self) -> Result<usize> {
        Ok(self.i32()?.max(0) as usize)
    }

    fn bytes(&mut self) -> Result<Option<Vec<u8>>> {
        let n = self.i32()?;
        if n < 0 {
            return Ok(None);
        }
        Ok(Some(self.take(n as usize)?.to_vec()))
    }

    fn str(&mut self) -> Result<Option<String>> {
        Ok(self
            .bytes()?
            .map(|b| String::from_utf8_lossy(&b).into_owned()))
    }

    fn short(&mut self) -> Result<String> {
        let n = self.u8()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }

    fn kind(&mut self) -> Result<String> {
        Ok(String::from_utf8_lossy(self.take(3)?).into_owned())
    }

    fn obj(&mut self, kind: &str) -> Result<Obj> {
        if self.depth == MAX_DEPTH {
            bail!("objects nested too deep");
        }
        self.depth += 1;
        let o = self.scalar_or_nested(kind);
        self.depth -= 1;
        o
    }

    fn scalar_or_nested(&mut self, kind: &str) -> Result<Obj> {
        Ok(match kind {
            "chr" => Obj::Chr(self.u8()? as i8),
            "int" => Obj::Int(self.i32()?),
            "lon" => Obj::Lon(self.short()?.parse().context("bad lon")?),
            "str" => Obj::Str(self.str()?),
            "buf" => Obj::Buf(self.bytes()?),
            "ptr" => Obj::Ptr(format!("0x{}", self.short()?)),
            "tim" => Obj::Tim(self.short()?.parse().context("bad tim")?),
            "htb" => {
                let (kt, vt) = (self.kind()?, self.kind()?);
                let n = self.count()?;
                let mut pairs = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    pairs.push((self.obj(&kt)?, self.obj(&vt)?));
                }
                Obj::Htb(pairs)
            }
            "hda" => Obj::Hda(self.hda()?),
            "inf" => Obj::Inf(self.str()?, self.str()?),
            "inl" => {
                self.str()?;
                let n = self.count()?;
                let mut items = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    let vars = self.count()?;
                    let mut item = Vec::with_capacity(vars.min(1024));
                    for _ in 0..vars {
                        let name = self.str()?.unwrap_or_default();
                        let t = self.kind()?;
                        item.push((name, self.obj(&t)?));
                    }
                    items.push(item);
                }
                Obj::Inl(items)
            }
            "arr" => {
                let t = self.kind()?;
                let n = self.count()?;
                let mut v = Vec::with_capacity(n.min(1024));
                for _ in 0..n {
                    v.push(self.obj(&t)?);
                }
                Obj::Arr(v)
            }
            other => bail!("unknown object type {other:?}"),
        })
    }

    fn hda(&mut self) -> Result<Hdata> {
        let path = self.str()?;
        let keys = self.str()?;
        let n = self.count()?;
        let (Some(path), Some(keys)) = (path, keys) else {
            return Ok(Hdata::default());
        };
        let path: Vec<String> = path.split('/').map(String::from).collect();
        let keys: Vec<(String, String)> = keys
            .split(',')
            .filter_map(|k| k.split_once(':'))
            .map(|(n, t)| (n.to_string(), t.to_string()))
            .collect();
        let mut items = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            let mut item = Item::default();
            for _ in 0..path.len() {
                item.pointers.push(format!("0x{}", self.short()?));
            }
            for (name, t) in &keys {
                item.values.insert(name.clone(), self.obj(t)?);
            }
            items.push(item);
        }
        Ok(Hdata { path, items })
    }
}

pub fn decode(frame: &[u8]) -> Result<Message> {
    let mut r = Reader {
        b: frame,
        pos: 0,
        depth: 0,
    };
    let len = r.i32()? as usize;
    if len != frame.len() {
        bail!(
            "length field {len} does not match frame size {}",
            frame.len()
        );
    }
    // https://weechat.org/files/doc/weechat/stable/weechat_relay_weechat.en.html#messages
    let body = match r.u8()? {
        0 => frame[5..].to_vec(),
        1 => {
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(&frame[5..])
                .take(MAX_FRAME as u64 + 1)
                .read_to_end(&mut out)?;
            if out.len() > MAX_FRAME {
                bail!("message is larger than {MAX_FRAME} bytes");
            }
            out
        }
        c => bail!("compressed message (type {c}) not supported"),
    };
    let mut r = Reader {
        b: &body,
        pos: 0,
        depth: 0,
    };
    let id = r.str()?.unwrap_or_default();
    let mut objects = Vec::new();
    while r.pos < body.len() {
        let kind = r.kind()?;
        objects.push(r.obj(&kind)?);
    }
    Ok(Message { id, objects })
}

pub fn next_frame(acc: &mut Vec<u8>) -> Result<Option<Vec<u8>>> {
    if acc.len() < 4 {
        return Ok(None);
    }
    let len = u32::from_be_bytes(acc[..4].try_into()?) as usize;
    if !(5..=MAX_FRAME).contains(&len) {
        if acc.starts_with(b"HTTP") {
            bail!(
                "the server answered with HTTP, not the weechat relay protocol: use ws:// or \
                 wss:// for a web proxy, and make the relay with `/relay add weechat <port>`, \
                 not `api`"
            );
        }
        // A TLS record starts with its type (20 to 23) and the major version 3, RFC 8446 5.1.
        if (0x14..=0x17).contains(&acc[0]) && acc[1] == 0x03 {
            bail!(
                "the relay uses TLS: tjattui has no TLS over tcp://, so put the relay behind a \
                 TLS proxy and use wss://, or use a relay without tls."
            );
        }
        bail!("bad message length {len}");
    }
    if acc.len() < len {
        return Ok(None);
    }
    Ok(Some(acc.drain(..len).collect()))
}

// Color code grammar: https://weechat.org/files/doc/weechat/stable/weechat_dev.en.html#color_codes_in_strings
pub fn strip_colors(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\x19' => match it.next() {
                Some('F' | '*') => {
                    skip_color(&mut it);
                    if matches!(it.peek(), Some(',' | '~')) {
                        it.next();
                        skip_color(&mut it);
                    }
                }
                Some('B') => skip_color(&mut it),
                Some('b') => {
                    it.next();
                }
                Some('@') => {
                    skip_attrs(&mut it);
                    skip_digits(&mut it, 5);
                }
                Some(d) if d.is_ascii_digit() => skip_digits(&mut it, 1),
                _ => {}
            },
            '\x1a' | '\x1b' => {
                it.next();
            }
            '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

// A color of WeeChat: one of its 16 colors (1 to 16), or an extended color of the terminal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ink {
    Std(u8),
    Ext(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Paint {
    pub fg: Option<Ink>,
    pub bg: Option<Ink>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub reverse: bool,
}

impl Paint {
    fn attr(&mut self, c: char, on: bool) {
        match c {
            '\x01' | '*' => self.bold = on,
            '\x02' | '!' => self.reverse = on,
            '\x03' | '/' => self.italic = on,
            '\x04' | '_' => self.underline = on,
            _ => {}
        }
    }
}

// The text without color codes, as strip_colors, and the ranges of it that have a paint.
// Grammar: https://weechat.org/files/doc/weechat/stable/weechat_dev.en.html#color_codes_in_strings
pub fn parse_colors(s: &str) -> (String, Vec<(Range<usize>, Paint)>) {
    let mut out = String::with_capacity(s.len());
    let mut runs: Vec<(Range<usize>, Paint)> = Vec::new();
    let mut paint = Paint::default();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\x19' => match it.next() {
                Some('F' | '*') => {
                    paint.fg = read_color(&mut it, &mut paint);
                    if matches!(it.peek(), Some(',' | '~')) {
                        it.next();
                        let mut skip = Paint::default();
                        paint.bg = read_color(&mut it, &mut skip);
                    }
                }
                Some('B') => {
                    let mut skip = Paint::default();
                    paint.bg = read_color(&mut it, &mut skip);
                }
                Some('b') => {
                    it.next();
                }
                Some('@') => {
                    skip_attrs(&mut it);
                    skip_digits(&mut it, 5);
                }
                // The color of an option, such as the chat text: back to the default color.
                Some(d) if d.is_ascii_digit() => {
                    skip_digits(&mut it, 1);
                    paint.fg = None;
                }
                Some('\x1c') => {
                    paint.fg = None;
                    paint.bg = None;
                }
                _ => {}
            },
            '\x1a' => {
                if let Some(a) = it.next() {
                    paint.attr(a, true);
                }
            }
            '\x1b' => {
                if let Some(a) = it.next() {
                    paint.attr(a, false);
                }
            }
            '\x1c' => paint = Paint::default(),
            '\t' => out.push(' '),
            c if c.is_control() => {}
            c => {
                let at = out.len();
                out.push(c);
                if paint != Paint::default() {
                    match runs.last_mut() {
                        Some((r, p)) if r.end == at && *p == paint => r.end = out.len(),
                        _ => runs.push((at..out.len(), paint)),
                    }
                }
            }
        }
    }
    (out, runs)
}

// The attributes before a color go into paint. A color 0 is the default color.
fn read_color(it: &mut Chars, paint: &mut Paint) -> Option<Ink> {
    while let Some(&c) = it.peek() {
        if !matches!(c, '%' | '.' | '*' | '!' | '/' | '_' | '|') {
            break;
        }
        paint.attr(c, true);
        it.next();
    }
    let ext = it.peek() == Some(&'@');
    if ext {
        it.next();
        while matches!(it.peek(), Some('%' | '.' | '*' | '!' | '/' | '_' | '|')) {
            let c = it.next().unwrap();
            paint.attr(c, true);
        }
    }
    let mut n = 0u32;
    for _ in 0..if ext { 5 } else { 2 } {
        match it.peek().and_then(|c| c.to_digit(10)) {
            Some(d) => {
                n = n * 10 + d;
                it.next();
            }
            None => break,
        }
    }
    match (ext, n) {
        (true, n) if n < 256 => Some(Ink::Ext(n as u8)),
        (false, 1..=16) => Some(Ink::Std(n as u8)),
        _ => None,
    }
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

fn skip_attrs(it: &mut Chars) {
    while matches!(it.peek(), Some('%' | '.' | '*' | '!' | '/' | '_' | '|')) {
        it.next();
    }
}

fn skip_digits(it: &mut Chars, n: usize) {
    for _ in 0..n {
        if it.peek().is_some_and(char::is_ascii_digit) {
            it.next();
        }
    }
}

fn skip_color(it: &mut Chars) {
    skip_attrs(it);
    if it.peek() == Some(&'@') {
        it.next();
        skip_attrs(it);
        skip_digits(it, 5);
    } else {
        skip_digits(it, 2);
    }
}

pub fn find_urls(s: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = [s[from..].find("https://"), s[from..].find("http://")]
        .into_iter()
        .flatten()
        .min()
    {
        let start = from + i;
        let mut end = s[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .map_or(s.len(), |e| start + e);
        while end > start {
            let last = s[..end].chars().next_back().unwrap();
            let count = |c: char| s[start..end].matches(c).count();
            let unbalanced = (last == ')' && count(')') > count('('))
                || (last == ']' && count(']') > count('['));
            if matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'') || unbalanced {
                end -= last.len_utf8();
            } else {
                break;
            }
        }
        if end - start > "https://".len() {
            out.push(start..end);
        }
        from = end.max(start + 1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_lose_only_the_brackets_around_them() {
        let url = |s: &str| s[find_urls(s)[0].clone()].to_string();
        assert_eq!(url("[https://x.example/a]"), "https://x.example/a");
        assert_eq!(url("(http://y.example/a_(b))."), "http://y.example/a_(b)");
        assert_eq!(url("http://y.example/a[1]"), "http://y.example/a[1]");
    }

    #[test]
    fn names_http_and_tls_answers() {
        let mut http = b"HTTP/1.1 400 Bad Request\r\n".to_vec();
        let e = next_frame(&mut http).unwrap_err().to_string();
        assert!(e.contains("HTTP"), "{e}");
        assert!(e.contains("/relay add weechat"), "{e}");
        let mut tls = vec![0x15, 0x03, 0x03, 0x00, 0x02, 0x02, 0x46];
        let e = next_frame(&mut tls).unwrap_err().to_string();
        assert!(e.contains("TLS"), "{e}");
    }

    #[test]
    fn rejects_huge_frame() {
        let mut acc = vec![0xff, 0xff, 0xff, 0xff, 0];
        assert!(next_frame(&mut acc).is_err());
    }

    fn nested(levels: usize) -> Vec<u8> {
        let mut body = Vec::new();
        s(&mut body, "id");
        body.extend(b"arr");
        for _ in 1..levels {
            body.extend(b"arr");
            body.extend(1i32.to_be_bytes());
        }
        body.extend(b"int");
        body.extend(1i32.to_be_bytes());
        body.extend(7i32.to_be_bytes());
        let mut frame = ((body.len() + 5) as i32).to_be_bytes().to_vec();
        frame.push(0);
        frame.extend(body);
        frame
    }

    #[test]
    fn rejects_deep_nesting() {
        assert!(decode(&nested(3)).is_ok());
        assert!(decode(&nested(20)).is_err());
    }

    fn s(b: &mut Vec<u8>, v: &str) {
        b.extend((v.len() as i32).to_be_bytes());
        b.extend(v.as_bytes());
    }

    fn short(b: &mut Vec<u8>, v: &str) {
        b.push(v.len() as u8);
        b.extend(v.as_bytes());
    }

    fn frame(body: Vec<u8>) -> Vec<u8> {
        let mut f = ((body.len() + 5) as u32).to_be_bytes().to_vec();
        f.push(0);
        f.extend(body);
        f
    }

    #[test]
    fn decodes_scalars() {
        let mut b = Vec::new();
        s(&mut b, "id");
        b.extend(b"chr");
        b.push(b'A');
        b.extend(b"int");
        b.extend((-5i32).to_be_bytes());
        b.extend(b"lon");
        short(&mut b, "-1234567890");
        b.extend(b"str");
        b.extend((-1i32).to_be_bytes());
        b.extend(b"ptr");
        short(&mut b, "1a2b");
        b.extend(b"tim");
        short(&mut b, "1700000000");
        let m = decode(&frame(b)).unwrap();
        assert_eq!(m.id, "id");
        assert_eq!(
            m.objects,
            vec![
                Obj::Chr(65),
                Obj::Int(-5),
                Obj::Lon(-1234567890),
                Obj::Str(None),
                Obj::Ptr("0x1a2b".into()),
                Obj::Tim(1700000000),
            ]
        );
    }

    #[test]
    fn decodes_htb_and_hda() {
        let mut b = Vec::new();
        s(&mut b, "handshake");
        b.extend(b"htbstrstr");
        b.extend(1i32.to_be_bytes());
        s(&mut b, "password_hash_algo");
        s(&mut b, "plain");
        b.extend(b"hda");
        s(&mut b, "buffer");
        s(&mut b, "number:int,full_name:str,tags_array:arr");
        b.extend(1i32.to_be_bytes());
        short(&mut b, "abc");
        b.extend(3i32.to_be_bytes());
        s(&mut b, "irc.libera.#x");
        b.extend(b"str");
        b.extend(2i32.to_be_bytes());
        s(&mut b, "irc_privmsg");
        s(&mut b, "nick_ann");
        let m = decode(&frame(b)).unwrap();
        let Obj::Htb(pairs) = &m.objects[0] else {
            panic!()
        };
        assert_eq!(pairs[0].1.as_str(), Some("plain"));
        let Obj::Hda(h) = &m.objects[1] else { panic!() };
        assert_eq!(h.path, vec!["buffer"]);
        let item = &h.items[0];
        assert_eq!(item.pointers, vec!["0xabc"]);
        assert_eq!(item.int("number"), Some(3));
        assert_eq!(item.str("full_name"), Some("irc.libera.#x"));
        assert_eq!(item.strs("tags_array"), vec!["irc_privmsg", "nick_ann"]);
    }

    #[test]
    fn empty_hda() {
        let mut b = Vec::new();
        s(&mut b, "");
        b.extend(b"hda");
        b.extend((-1i32).to_be_bytes());
        b.extend((-1i32).to_be_bytes());
        b.extend(0i32.to_be_bytes());
        let m = decode(&frame(b)).unwrap();
        assert_eq!(m.hdata().unwrap().items.len(), 0);
    }

    #[test]
    fn parses_colors() {
        let (text, runs) =
            parse_colors("a\x19F04red\x1c b\x1a\x01bold\x1b\x01 \x19*@*_00214,@00017x");
        assert_eq!(text, "ared bbold x");
        assert_eq!(
            text,
            strip_colors("a\x19F04red\x1c b\x1a\x01bold\x1b\x01 \x19*@*_00214,@00017x")
        );
        assert_eq!(&text[runs[0].0.clone()], "red");
        assert_eq!(runs[0].1.fg, Some(Ink::Std(4)));
        assert_eq!(&text[runs[1].0.clone()], "bold");
        assert!(runs[1].1.bold && runs[1].1.fg.is_none());
        let last = runs.last().unwrap();
        assert_eq!(&text[last.0.clone()], "x");
        assert_eq!(last.1.fg, Some(Ink::Ext(214)));
        assert_eq!(last.1.bg, Some(Ink::Ext(17)));
        assert!(last.1.bold && last.1.underline);
        assert!(parse_colors("plain").1.is_empty());
    }

    #[test]
    fn decodes_zlib() {
        use std::io::Write;
        let mut b = Vec::new();
        s(&mut b, "lines");
        b.extend(b"chr");
        b.push(b'Z');
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&b).unwrap();
        let z = z.finish().unwrap();
        let mut f = ((z.len() + 5) as u32).to_be_bytes().to_vec();
        f.push(1);
        f.extend(z);
        let m = decode(&f).unwrap();
        assert_eq!(m.id, "lines");
        assert_eq!(m.objects.len(), 1);
    }

    #[test]
    fn frames_split_and_joined() {
        let one = frame({
            let mut b = Vec::new();
            s(&mut b, "a");
            b
        });
        let mut acc = one[..3].to_vec();
        assert!(next_frame(&mut acc).unwrap().is_none());
        acc.extend(&one[3..]);
        acc.extend(&one);
        assert_eq!(next_frame(&mut acc).unwrap().unwrap(), one);
        assert_eq!(next_frame(&mut acc).unwrap().unwrap(), one);
        assert!(acc.is_empty());
    }

    #[test]
    fn strips_colors() {
        assert_eq!(strip_colors("\x19F05ann\x1c"), "ann");
        assert_eq!(strip_colors("\x19*/12~03a\x19@00123b"), "ab");
        assert_eq!(strip_colors("\x1a\x01bold\x1b\x01 \x19F@*00214x"), "bold x");
        assert_eq!(strip_colors("\x19bFhi\x1912\x19\x1c!"), "hi!");
    }

    #[test]
    fn finds_urls() {
        let t = "see https://x.se/a.png, and (http://y.com/b) ok";
        let u: Vec<&str> = find_urls(t).into_iter().map(|r| &t[r]).collect();
        assert_eq!(u, vec!["https://x.se/a.png", "http://y.com/b"]);
        let w = "https://en.wikipedia.org/wiki/Rust_(language).";
        assert_eq!(
            &w[find_urls(w)[0].clone()],
            "https://en.wikipedia.org/wiki/Rust_(language)"
        );
        assert!(find_urls("https:// nope").is_empty());
    }
}
