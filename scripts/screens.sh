#!/usr/bin/env bash
# Makes the README pictures in docs/screens from a made-up chat (scripts/seed.py).
# Spec: docs/superpowers/specs/2026-12-21-install-and-readme-design.md
# It needs JetBrainsMono Nerd Font Mono and an emoji font in fontconfig.
# scripts/ansi2html.py draws each cell, Chromium makes the PNG.
set -euo pipefail
if [ -z "${TJT_SCREENS_SHELL:-}" ]; then
  TJT_SCREENS_SHELL=1 exec nix shell nixpkgs#weechat nixpkgs#tmux nixpkgs#python3 nixpkgs#chromium -c "$0" "$@"
fi
cd "$(dirname "$0")/.."
port=${TJT_SCREENS_PORT:-9411}
# The bg and fg of the theme tjattis (src/theme.rs).
bg=160a24
fg=ffe3f6
sock=tjt-screens
tmp=$(mktemp -d)
wc=
cleanup() {
  tmux -L "$sock" kill-server 2>/dev/null || true
  if [ -n "$wc" ]; then
    kill "$wc" 2>/dev/null || true
    wait "$wc" 2>/dev/null || true
  fi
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
  local w h
  read -r w h < <(python3 -I scripts/ansi2html.py "$tmp/$name.ansi" "$tmp/$name.html" "$bg" "$fg")
  chromium --headless --disable-gpu --hide-scrollbars --force-device-scale-factor=2 \
    --window-size="$w,$h" --screenshot="$PWD/docs/screens/$name.png" "file://$tmp/$name.html" >/dev/null 2>&1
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
