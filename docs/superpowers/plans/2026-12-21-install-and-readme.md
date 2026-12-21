# Install, relay setup and README screenshots Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Linux user can install tjattui from source or Nix, connect a WeeChat relay with `tjattui setup`, and see the client in README screenshots.

**Architecture:** `relay::check` reuses the real login of `src/relay.rs`. A new `src/setup.rs` asks for the address and the password, tests them with `relay::check`, and writes the config and a password file. `scripts/screens.sh` starts `weechat-headless` with a made-up chat from `scripts/seed.py`, runs the client in tmux, and turns each screen into a PNG.

**Tech Stack:** Rust (tokio, toml_edit, anyhow), WeeChat Python API, bash, tmux, charm-freeze, rsvg-convert.

Spec: `docs/superpowers/specs/2026-12-21-install-and-readme-design.md`.

## Global Constraints

- Linux only. No macOS or Windows code.
- The password is never written to `config.toml`. It goes to `$XDG_CONFIG_HOME/tjattui/password`, mode 600.
- No new crate. `toml_edit` and `anyhow` are already dependencies. Hidden input uses `stty`.
- Comments in ASD-STE100 Simplified Technical English, at most 2 lines.
- Commit messages have no attribution lines (no `Co-Authored-By`).
- `nix develop -c cargo fmt`, `nix develop -c cargo clippy --all-targets -- -D warnings` and `nix develop -c cargo test` pass after each code task. CI runs the same.
- All made-up names: nicks `ada bo cleo dax eli fern gus hana ivo juno kai lux mira nox otto robin kim`, channels `#terminals #rust-help #coffee`, server `demo`.

---

### Task 1: `relay::check`

**Files:**
- Modify: `src/relay.rs:133-184` (`session`)

**Interfaces:**
- Produces: `pub async fn check(url: &str, password: &str) -> anyhow::Result<String>`. Returns the WeeChat version after a full login.

No unit test: a login needs a real relay. Task 2 tests it live.

- [ ] **Step 1: Split the login out of `session`**

In `src/relay.rs`, replace the start of `session` up to and including the `let version = match ... };` block with a call to a new `login` function, and add `check`:

```rust
// Connect, log in and ask the version, the same steps as a real session.
async fn login(url: &str, password: &str) -> Result<(Rx, Tx, Vec<u8>, String)> {
    let (mut rx, mut tx) = timeout(Duration::from_secs(10), connect(url))
        .await
        .context("connect timed out")?
        .with_context(|| format!("connect to {url}"))?;
    let mut acc = Vec::new();

    tx.send("(handshake) handshake password_hash_algo=plain,compression=zlib")
        .await?;
    let hs = timeout(WAIT, read_message(&mut rx, &mut acc))
        .await
        .context("handshake timed out")??;
    let field = |key: &str| match hs.objects.first() {
        Some(Obj::Htb(pairs)) => pairs
            .iter()
            .find(|(k, _)| k.as_str() == Some(key))
            .and_then(|(_, v)| v.as_str())
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    };
    let algo = field("password_hash_algo");
    if algo != "plain" {
        bail!("relay does not accept plain password auth (got {algo:?})");
    }
    if field("totp") == "on" {
        bail!("relay asks for TOTP, which tjattui does not support");
    }

    tx.send(&format!("init password={}", password.replace(',', "\\,")))
        .await?;
    tx.send("(version) info version").await?;
    let version = match timeout(WAIT, read_message(&mut rx, &mut acc))
        .await
        .context("init timed out")?
    {
        Ok(m) => match m.objects.first() {
            Some(Obj::Inf(_, v)) => v.clone().unwrap_or_default(),
            _ => String::new(),
        },
        Err(_) => bail!("relay closed the connection after init (wrong password?)"),
    };
    Ok((rx, tx, acc, version))
}

// The setup uses this to test an address and a password.
pub async fn check(url: &str, password: &str) -> Result<String> {
    Ok(login(url, password).await?.3)
}
```

`session` now starts with:

```rust
    let (mut rx, mut tx, mut acc, version) = login(url, password).await?;

    for c in sync_commands() {
```

The rest of `session` (sync commands, `Event::Connected`, the ping loop) does not change.

- [ ] **Step 2: Build, lint and test**

Run: `nix develop -c cargo clippy --all-targets -- -D warnings && nix develop -c cargo test 2>&1 | grep "test result"`
Expected: no warnings. `check` is unused until Task 2, so add `#[allow(dead_code)]` above `check` now and remove it in Task 2, or do Task 1 and Task 2 in one commit. Choose the second: do not commit yet.

### Task 2: `tjattui setup`

**Files:**
- Create: `src/setup.rs`
- Modify: `src/main.rs:1-15` (add `mod setup;`), `src/main.rs:32-35` (start of `main`)
- Modify: `src/config.rs` (add `needs_setup`, change two error messages)

**Interfaces:**
- Consumes: `relay::check(url: &str, password: &str) -> Result<String>` (Task 1), `config::path() -> PathBuf`.
- Produces: `pub fn relay_url(input: &str) -> String`, `pub fn write_config(path: &Path, url: &str, password_file: &Path) -> Result<()>`, `pub fn save_password(path: &Path, password: &str) -> Result<()>`, `pub async fn run(path: &Path) -> Result<()>`, `config::needs_setup() -> bool`.

- [ ] **Step 1: Write the failing tests**

Create `src/setup.rs` with only the tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn relay_urls() {
        assert_eq!(relay_url("box"), "tcp://box:9000");
        assert_eq!(relay_url(" box:9001 "), "tcp://box:9001");
        assert_eq!(relay_url("tcp://box:9000"), "tcp://box:9000");
        assert_eq!(relay_url("ws://box/weechat"), "ws://box/weechat");
        assert_eq!(relay_url("wss://box/weechat"), "wss://box/weechat");
        assert_eq!(relay_url("http://box/weechat"), "ws://box/weechat");
        assert_eq!(relay_url("https://box/weechat"), "wss://box/weechat");
    }

    #[test]
    fn new_config_from_example() {
        let dir = env::temp_dir().join(format!("tjattui-setup-new-{}", std::process::id()));
        let path = dir.join("tjattui").join("config.toml");
        let pw = dir.join("tjattui").join("password");
        write_config(&path, "tcp://box:9000", &pw).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let doc: toml_edit::DocumentMut = text.parse().unwrap();
        assert_eq!(doc["url"].as_str(), Some("tcp://box:9000"));
        assert_eq!(
            doc["password_command"].as_str(),
            Some(format!("cat '{}'", pw.display()).as_str())
        );
        assert!(text.contains("# [ui]"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn existing_config_keeps_the_rest() {
        let dir = env::temp_dir().join(format!("tjattui-setup-old-{}", std::process::id()));
        let path = dir.join("config.toml");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, "# mine\nurl = \"tcp://old:1\"\n\n[ui]\nstyle = \"rail\"\n").unwrap();
        write_config(&path, "wss://new/weechat", &dir.join("password")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\n"));
        assert!(text.contains("url = \"wss://new/weechat\""));
        assert!(text.contains("style = \"rail\""));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn password_file_is_private() {
        let dir = env::temp_dir().join(format!("tjattui-setup-pw-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("password");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        save_password(&path, "s3cret").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "s3cret\n");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        fs::remove_dir_all(&dir).unwrap();
    }
}
```

Add `mod setup;` to `src/main.rs` between `mod relay;` and `mod theme;`.

- [ ] **Step 2: Run the tests to see them fail**

Run: `nix develop -c cargo test setup:: 2>&1 | tail -5`
Expected: compile errors, `cannot find function relay_url` and the others.

- [ ] **Step 3: Write the implementation**

Put this above the tests in `src/setup.rs`:

```rust
use std::fs;
use std::io::{self, BufRead, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use anyhow::{Result, bail};

use crate::relay;

const DEFAULT: &str = "tcp://127.0.0.1:9000";

const WEECHAT_HELP: &str = r#"In WeeChat, make a relay with a password:

  /secure set relay <password>
  /set relay.network.password "${sec.data.relay}"
  /relay add weechat 9000

Then give tcp://<host>:9000 here. Over the internet, put the relay behind a TLS proxy
and give its wss:// address. tjattui sends the password as plain text.
"#;

// "host", "host:port", http(s) and ws(s) addresses all give a relay url.
pub fn relay_url(input: &str) -> String {
    let s = input.trim();
    if let Some(rest) = s.strip_prefix("https://") {
        return format!("wss://{rest}");
    }
    if let Some(rest) = s.strip_prefix("http://") {
        return format!("ws://{rest}");
    }
    if ["tcp://", "ws://", "wss://"].iter().any(|p| s.starts_with(p)) {
        return s.to_string();
    }
    if s.contains(':') {
        format!("tcp://{s}")
    } else {
        format!("tcp://{s}:9000")
    }
}

// Set url and password_command and keep the rest. A new file starts from the example.
pub fn write_config(path: &Path, url: &str, password_file: &Path) -> Result<()> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            include_str!("../config.example.toml").to_string()
        }
        Err(e) => return Err(e.into()),
    };
    let mut doc: toml_edit::DocumentMut = text.parse()?;
    let file = password_file.display().to_string().replace('\'', r"'\''");
    doc["url"] = toml_edit::value(url);
    doc["password_command"] = toml_edit::value(format!("cat '{file}'"));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, doc.to_string())?;
    Ok(())
}

pub fn save_password(path: &Path, password: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, "")?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    fs::write(path, format!("{password}\n"))?;
    Ok(())
}

fn ask(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line)? == 0 {
        bail!("no input");
    }
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

// stty turns the echo off, so the password does not show.
fn ask_hidden(prompt: &str) -> Result<String> {
    let _ = Command::new("stty").arg("-echo").status();
    let answer = ask(prompt);
    let _ = Command::new("stty").arg("echo").status();
    println!();
    answer
}

pub async fn run(path: &Path) -> Result<()> {
    println!("tjattui setup: connect to a WeeChat relay.\n");
    print!("{WEECHAT_HELP}");
    loop {
        let input = ask(&format!("\nRelay address [{DEFAULT}]: "))?;
        let url = relay_url(if input.trim().is_empty() { DEFAULT } else { &input });
        let password = ask_hidden("Relay password: ")?;
        print!("Connecting to {url} ... ");
        io::stdout().flush()?;
        match relay::check(&url, &password).await {
            Ok(version) => {
                println!("connected to WeeChat {version}.");
                let file = path.with_file_name("password");
                save_password(&file, &password)?;
                write_config(path, &url, &file)?;
                println!("Saved {} and {}.", path.display(), file.display());
                return Ok(());
            }
            Err(e) => println!("failed: {e:#}\nTry again, or press Ctrl-C to stop."),
        }
    }
}
```

Remove the `#[allow(dead_code)]` of Task 1 if you added it.

In `src/config.rs`, add after `pub fn path()`:

```rust
// No file and not both overrides: a new user, who gets the setup.
pub fn needs_setup() -> bool {
    !path().exists()
        && (env::var_os("TJATTUI_URL").is_none() || env::var_os("TJATTUI_PASSWORD").is_none())
}
```

In `load()`, change the two messages so that they name the setup:

```rust
        bail!(
            "no relay url: run `tjattui setup`, or set `url` in {} or TJATTUI_URL",
            path.display()
        );
```

```rust
        (None, None) => bail!(
            "no password: run `tjattui setup`, or set `password_command` in {} or TJATTUI_PASSWORD",
            path.display()
        ),
```

In `src/main.rs`, at the start of `main`, after the rustls line and before `let cfg = config::load()?;`:

```rust
    let asked = std::env::args().nth(1).as_deref() == Some("setup");
    if asked || (config::needs_setup() && std::io::IsTerminal::is_terminal(&std::io::stdin())) {
        setup::run(&config::path()).await?;
        if asked {
            return Ok(());
        }
    }
```

- [ ] **Step 4: Run the tests to see them pass**

Run: `nix develop -c cargo fmt && nix develop -c cargo clippy --all-targets -- -D warnings && nix develop -c cargo test 2>&1 | grep -E "test result|FAILED"`
Expected: no warnings, `test result: ok`, the 4 new tests among them.

- [ ] **Step 5: Test the setup against a real WeeChat**

```bash
nix develop -c cargo build --release
t=$(mktemp -d)
nix shell nixpkgs#weechat -c weechat-headless --dir "$t/wc" \
  -r "/set relay.network.bind_address 127.0.0.1;/set relay.network.password screens;/relay add ipv4.weechat 9411" >/dev/null 2>&1 &
wc=$!; sleep 3
printf 'tcp://127.0.0.1:9411\nwrong\n127.0.0.1:9411\nscreens\n' | XDG_CONFIG_HOME="$t/cfg" target/release/tjattui setup
ls -l "$t/cfg/tjattui"; grep -E "^(url|password_command)" "$t/cfg/tjattui/config.toml"
kill $wc; rm -rf "$t"
```

Expected: the first try prints `failed: relay closed the connection after init (wrong password?)`, the second prints `connected to WeeChat 4.10.6.` and `Saved ...`. `password` has `-rw-------`. The config has `url = "tcp://127.0.0.1:9411"` and `password_command = "cat '.../password'"`. stty prints an error because stdin is a pipe; that is expected.

If `/relay add weechat 9411` fails, read `$t/wc/logs/core.weechat.weechatlog` and fix the command here, in `WEECHAT_HELP` and in Task 3.

- [ ] **Step 6: Commit**

```bash
git add src/relay.rs src/setup.rs src/main.rs src/config.rs
git commit -m "Add tjattui setup to connect a WeeChat relay"
```

### Task 3: Screenshot script with made-up chat

**Files:**
- Create: `scripts/seed.py`, `scripts/screens.sh`, `docs/screens/*.png`

**Interfaces:**
- Consumes: the release binary `target/release/tjattui`, `TJATTUI_URL`, `TJATTUI_PASSWORD`, `[ui] effects`.
- Produces: `docs/screens/chat.png`, `narrow.png`, `themes.png`, `daily.png`, `gallery.png` (Task 4 links them).

- [ ] **Step 1: Write the seed**

`scripts/seed.py`:

```python
# Made-up chat for the README pictures (scripts/screens.sh). Each name is made up.
import time

import weechat

weechat.register("tjattui_seed", "tjattui", "1.0", "MIT", "Made-up chat for the README pictures", "", "")

ME = "robin"
NOW = int(time.time())
OPS = {"ada", "cleo"}


def buffer(name, kind, title, nicks=()):
    b = weechat.buffer_new(name, "", "", "", "")
    weechat.buffer_set(b, "short_name", name)
    weechat.buffer_set(b, "title", title)
    weechat.buffer_set(b, "localvar_set_type", kind)
    weechat.buffer_set(b, "localvar_set_server", "demo")
    weechat.buffer_set(b, "localvar_set_nick", ME)
    weechat.buffer_set(b, "highlight_words", ME)
    if nicks:
        weechat.buffer_set(b, "nicklist", "1")
        for n in nicks:
            weechat.nicklist_add_nick(b, "", n, "", "@" if n in OPS else "", "lightgreen", 1)
    return b


def say(b, ago, nick, text):
    tags = "irc_privmsg,notify_message,nick_%s,log1" % nick
    if nick == ME:
        tags = "irc_privmsg,self_msg,no_highlight,notify_none,nick_%s,log1" % nick
    weechat.prnt_date_tags(b, NOW - ago * 60, tags, "%s\t%s" % (nick, text))


def event(b, ago, nick, tag, prefix, text):
    weechat.prnt_date_tags(b, NOW - ago * 60, "%s,nick_%s,log4" % (tag, nick), "%s\t%s" % (prefix, text))


ALL = ["ada", "bo", "cleo", "dax", "eli", "fern", "gus", "hana", "ivo", "juno", "kai", "lux", "mira", "nox", "otto", ME]

server = buffer("demo", "server", "demo IRC network")
weechat.prnt_date_tags(server, NOW - 300 * 60, "", "--\tWelcome to the demo network, %s" % ME)

t = buffer("#terminals", "channel", "terminal craft: sixel, kitty graphics, tiny fonts | be kind", ALL)
event(t, 300, "cleo", "irc_topic", "--", "cleo has changed topic for #terminals to \"terminal craft: sixel, kitty graphics, tiny fonts | be kind\"")
event(t, 260, "bo", "irc_join", "-->", "bo (~bo@demo) has joined #terminals")
event(t, 255, "eli", "irc_join", "-->", "eli (~eli@demo) has joined #terminals")
say(t, 240, "ada", "morning! anyone tried the new foot release?")
say(t, 238, "bo", "yes, sixel scrolling is so smooth now")
say(t, 237, "ada", "bo: 😍")
say(t, 200, "cleo", "my desk this morning https://picsum.photos/id/1015/800/500")
say(t, 199, "dax", "cleo: that view!")
say(t, 198, "eli", "cleo: 🔥")
say(t, 197, "fern", "cleo: 🔥")
say(t, 150, "gus", "wrote a tiny sparkline widget, the docs helped a lot https://ratatui.rs/")
say(t, 148, ME, "nice, the examples there are great")
say(t, 120, "hana", "is there a good guide for the weechat relay? https://weechat.org/")
say(t, 118, "cleo", "hana: /relay add weechat 9000, set a password, done")
say(t, 117, "hana", "cleo: 🙏")
event(t, 100, "otto", "irc_part", "<--", "otto (~otto@demo) has left #terminals")
say(t, 60, "ivo", "%s: can you look at the image previews in tmux?" % ME)
say(t, 58, ME, "ivo: on it, after lunch")
say(t, 30, "juno", "puppy break https://picsum.photos/id/237/600/600")
say(t, 29, "kai", "juno: 🐶")
say(t, 28, "lux", "juno: 🐶")
say(t, 27, ME, "juno: ❤️")
say(t, 12, "mira", "a new rust release is out https://www.rust-lang.org/")
say(t, 5, "nox", "anyone up for a code review later?")
say(t, 2, "otto", "sure, after lunch")

r = buffer("#rust-help", "channel", "ask your rust questions, paste code in a pastebin", ["ada", "gus", "mira", "nox", ME])
say(r, 90, "nox", "why does the borrow checker hate my linked list")
say(r, 88, "mira", "nox: it does not hate you, it hates shared mutable state")
say(r, 40, "gus", "this mountain has the same energy as a lifetime error https://picsum.photos/id/1043/800/500")

c = buffer("#coffee", "channel", "the place for everything else", ["bo", "fern", "kai", ME])
say(c, 70, "fern", "oat or regular?")
say(c, 69, "kai", "fern: regular, always")

k = buffer("kim", "private", "kim")
say(k, 20, "kim", "hey, are you at the meetup on friday?")
say(k, 18, ME, "yes! see you there")
```

- [ ] **Step 2: Write the script**

`scripts/screens.sh` (then `chmod +x scripts/screens.sh`):

```bash
#!/usr/bin/env bash
# Makes the README pictures in docs/screens from a made-up chat (scripts/seed.py).
# Spec: docs/superpowers/specs/2026-12-21-install-and-readme-design.md
set -euo pipefail
if [ -z "${TJT_SCREENS_SHELL:-}" ]; then
  TJT_SCREENS_SHELL=1 exec nix shell nixpkgs#weechat nixpkgs#tmux nixpkgs#charm-freeze nixpkgs#librsvg -c "$0" "$@"
fi
cd "$(dirname "$0")/.."
port=${TJT_SCREENS_PORT:-9411}
bg='#160a24'
sock=tjt-screens
tmp=$(mktemp -d)
wc=
cleanup() {
  tmux -L "$sock" kill-server 2>/dev/null || true
  if [ -n "$wc" ]; then kill "$wc" 2>/dev/null || true; fi
  rm -rf "$tmp"
}
trap cleanup EXIT

nix develop -c cargo build --release
mkdir -p "$tmp/weechat/python/autoload" "$tmp/config/tjattui" "$tmp/state" docs/screens
cp scripts/seed.py "$tmp/weechat/python/autoload/"
printf '[ui]\neffects = false\n' >"$tmp/config/tjattui/config.toml"
weechat-headless --dir "$tmp/weechat" \
  -r "/set relay.network.bind_address 127.0.0.1;/set relay.network.password screens;/relay add ipv4.weechat $port" \
  >/dev/null 2>&1 &
wc=$!
for _ in $(seq 50); do
  if (echo >"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then break; fi
  sleep 0.2
done

grab() { tmux -L "$sock" capture-pane -t s -p -e; }

# The previews come in over some seconds, so wait until the screen stays the same for 2 s.
settle() {
  local a b
  sleep 2
  b=$(grab)
  for _ in $(seq 15); do
    sleep 2
    a=$b
    b=$(grab)
    if [ "$a" = "$b" ]; then return; fi
  done
}

start() {
  tmux -L "$sock" kill-server 2>/dev/null || true
  tmux -L "$sock" -f /dev/null new-session -d -s s -x "$1" -y "$2" \
    env -u TERM_PROGRAM -u KITTY_WINDOW_ID -u WEZTERM_PANE COLORTERM=truecolor \
    XDG_CONFIG_HOME="$tmp/config" XDG_STATE_HOME="$tmp/state" \
    TJATTUI_URL="tcp://127.0.0.1:$port" TJATTUI_PASSWORD=screens \
    "$PWD/target/release/tjattui"
  settle
  tmux -L "$sock" send-keys -t s C-k
  sleep 0.5
  tmux -L "$sock" send-keys -t s -l terminals
  tmux -L "$sock" send-keys -t s Enter
}

shot() {
  local name=$1
  shift
  if [ $# -gt 0 ]; then tmux -L "$sock" send-keys -t s "$@"; fi
  settle
  grab >"$tmp/$name.ansi"
  freeze -b "$bg" -o "$tmp/$name.svg" <"$tmp/$name.ansi"
  rsvg-convert -o "docs/screens/$name.png" "$tmp/$name.svg"
  echo "docs/screens/$name.png"
}

start 160 45
shot chat
shot themes F6
tmux -L "$sock" send-keys -t s Escape
shot daily F7
tmux -L "$sock" send-keys -t s Escape
shot gallery M-g
tmux -L "$sock" send-keys -t s Escape
start 100 30
shot narrow
```

- [ ] **Step 3: Run it**

Run: `scripts/screens.sh`
Expected: 5 lines `docs/screens/<name>.png`, exit code 0.

- [ ] **Step 4: Look at each PNG**

Open each PNG with the Read tool. Check:
- `chat.png`: `#terminals` is open, the topic, the image thumbnails (halfblocks), link cards, reaction chips (🔥 2, 🐶 2, ❤️), the mention of robin with the warning bar, and the sidebar.
- `themes.png`: the F6 picker. `daily.png`: today with numbers and a leaderboard. `gallery.png`: the 3 images. `narrow.png`: minimal layout, no sidebar.

Fixes for problems that can occur:
- Wrong buffer open: the switcher match. Run `tmux -L tjt-screens capture-pane -p` during `start` (add `read` after it while you debug) and change the typed text.
- No mention highlight: WeeChat did not mark the line. In `seed.py`, change `say` so that the line of the mention has the tag `notify_highlight` too, and check again.
- Images missing: the previews need internet access. Check `curl -sI https://picsum.photos/id/237/600/600`.
- A shot shows the screen before it: give `settle` a longer first `sleep`.

- [ ] **Step 5: Commit**

```bash
git add scripts/seed.py scripts/screens.sh docs/screens/*.png
git commit -m "Add a script that makes the README pictures from a made-up chat"
```

### Task 4: README and CLAUDE.md

**Files:**
- Modify: `README.md`, `CLAUDE.md`

**Interfaces:**
- Consumes: `docs/screens/{chat,narrow,themes,daily,gallery}.png` (Task 3), `tjattui setup` (Task 2).

- [ ] **Step 1: Find the Rust version of the dev shell**

Run: `nix develop -c rustc --version`
Use the version number in the README below, in place of `<rustc version>`. Write the real number, for example `1.92`.

- [ ] **Step 2: Change the README**

Replace the part from the top down to the end of `## Run` (the line before `## Configuration`) with:

````markdown
# tjattui

A terminal client for the [WeeChat relay](https://weechat.org/files/doc/stable/weechat_relay_weechat.en.html),
made with [ratatui](https://ratatui.rs). It connects to a running WeeChat over `tcp://`, `ws://`
or `wss://` and shows its buffers, lines and nicks in a Slack-like layout: a channel list, the
chat, and a sidebar with images, links, mentions, nicks and stats. Closing tjattui does not stop
WeeChat.

![tjattui with a channel, link cards, images and the sidebar](docs/screens/chat.png)

- Inline link previews: cards from the og tags of web pages, thumbnails of images, video cards
  from yt-dlp. Images show with sixel (foot and others), the kitty protocol, or halfblocks.
- Muted inline video playback with ffmpeg, and mpv for sound.
- Themes with a live picker, three message styles, a profile page per nick, daily stats, search
  and a fuzzy buffer switcher.
- Reactions in the fallback form `nick: 👍`.

| Themes (F6) | Daily stats (F7) |
| --- | --- |
| ![theme picker](docs/screens/themes.png) | ![daily stats](docs/screens/daily.png) |
| **Gallery (Alt-G)** | **Small window** |
| ![image gallery](docs/screens/gallery.png) | ![minimal layout](docs/screens/narrow.png) |

The pictures come from `scripts/screens.sh` with a made-up chat. In a terminal with sixel or
the kitty protocol, the images are sharp.

## Install

tjattui is for Linux. It is not tested on macOS, but you can try to build it there.

### From source

You need Rust <rustc version> or newer (from [rustup](https://rustup.rs) or your distribution).

```sh
cargo install --git https://github.com/kalasbralla/tjattui
```

Optional tools on the `PATH`: `ffmpeg` and `ffprobe` (video cards and playback), `yt-dlp`
(video sites), `mpv` (video with sound), `xdg-open` (links).

### With Nix

Try it:

```sh
nix run github:kalasbralla/tjattui
```

On NixOS or with home-manager, add the flake as an input and the package to your packages:

```nix
# flake.nix
inputs.tjattui.url = "github:kalasbralla/tjattui";

# a NixOS module
environment.systemPackages = [ inputs.tjattui.packages.${pkgs.stdenv.hostPlatform.system}.default ];
```

The Nix package adds ffmpeg and yt-dlp.

## Connect to WeeChat

1. In WeeChat, make a relay with a password:

   ```
   /secure set relay <password>
   /set relay.network.password "${sec.data.relay}"
   /relay add weechat 9000
   ```

   tjattui sends the password as plain text, so `relay.network.password_hash_algo` must allow
   `plain`. The default `*` does. Over the internet, put the relay behind a TLS proxy and use
   its `wss://` address.

2. Start `tjattui`. The first time, it asks for the relay address and the password, tests them
   and saves them. Run `tjattui setup` to change them later.

You need a terminal with true color, and a [Nerd Font](https://www.nerdfonts.com) for the
icons (or set `nerd_icons = false`).
````

Then remove the old `## Requirements` section, because its content is now in `## Install` and `## Connect to WeeChat`. In `## Configuration`, change the row of `password_command` to:

```markdown
| `password_command` | Shell command that prints the relay password. `tjattui setup` sets it to read `password` next to the config (mode 600). `TJATTUI_PASSWORD` overrides it. |
```

- [ ] **Step 3: Change CLAUDE.md**

In `## Shape`, after the line of `src/config.rs`, add:

```markdown
- `src/setup.rs` is `tjattui setup`: it asks for the relay address and password, tests them
  with `relay::check` and writes the config and the `password` file (mode 600). It also runs
  at start when there is no config.
- `scripts/screens.sh` makes the README pictures in `docs/screens/` from a made-up chat
  (`scripts/seed.py` in `weechat-headless`). Run it by hand after a visible change.
```

In `## Decisions`, change `The password comes from `password_command`, never from the file.` to `The password comes from `password_command`, never from the config file; `tjattui setup` keeps it in a separate file.`

- [ ] **Step 4: Check**

Run: `nix flake check && git diff --stat`
Expected: the check passes. The diff has only `README.md` and `CLAUDE.md`.

Open the README on GitHub after the push (Task 5) and check that all 5 pictures show.

- [ ] **Step 5: Commit**

```bash
git add README.md CLAUDE.md
git commit -m "Describe the install, the relay setup and the pictures in the README"
```

### Task 5: Push

- [ ] **Step 1: Ask the operator before the push.** The repo is public.
- [ ] **Step 2:** `git push origin main`, then `gh run watch` until CI is green.
