#!/usr/bin/env bash
# End to end: ngircd, WeeChat with a relay, and tjattui in tmux, all on 127.0.0.1. `nix flake
# check` runs it on the package. By hand: nix build .#checks.x86_64-linux.e2e -L
# For a local build, set TJATTUI_BIN. The two ports can change too, for tests in parallel.
set -euo pipefail
bin=${TJATTUI_BIN:-tjattui}
irc=${E2E_IRC_PORT:-16667}
relay=${E2E_RELAY_PORT:-19000}
dir=$(mktemp -d)
export LC_ALL=C.UTF-8 HOME=$dir XDG_CONFIG_HOME=$dir/config XDG_STATE_HOME=$dir/state
export TMUX_TMPDIR=$dir
unset TMUX
pids=()
t() { tmux -u -L e2e "$@"; }
stop() {
  t kill-server 2>/dev/null || true
  for p in "${pids[@]}"; do kill "$p" 2>/dev/null || true; done
  wait 2>/dev/null || true
  rm -rf "$dir"
}
trap stop EXIT

port_open() { (echo >"/dev/tcp/127.0.0.1/$1") 2>/dev/null; }
wait_port() {
  for _ in $(seq 100); do
    if port_open "$1"; then return; fi
    sleep 0.1
  done
  echo "FAIL: nothing listens on port $1" >&2
  exit 1
}
# Waits until the screen has a row that matches $2.
see() {
  for _ in $(seq 100); do
    if t capture-pane -p | grep -qE -- "$2"; then
      echo "ok: $1"
      return
    fi
    sleep 0.1
  done
  echo "FAIL: $1 (no row matches: $2)" >&2
  t capture-pane -p >&2 || true
  exit 1
}
say() {
  t send-keys -l -- "$1"
  t send-keys Enter
}

"$bin" --version | grep -q '^tjattui [0-9]'
echo "ok: --version"

cat >"$dir/ngircd.conf" <<CONF
[Global]
Name = irc.example.test
Info = e2e
Listen = 127.0.0.1
Ports = $irc
[Options]
DNS = no
Ident = no
PAM = no
CONF
ngircd -n -f "$dir/ngircd.conf" >"$dir/ngircd.log" 2>&1 &
pids+=($!)
wait_port "$irc"

weechat-headless --dir "$dir/weechat" -r "/set relay.network.bind_address 127.0.0.1;\
/set relay.network.password e2e;/relay add ipv4.weechat $relay;\
/server add test 127.0.0.1/$irc -notls -nicks=robin -autojoin=#lab;/connect test" >/dev/null 2>&1 &
pids+=($!)
wait_port "$relay"

# An IRC user over a plain socket: irc_user <nick>, then from <nick> <target> <text>.
declare -A sock
irc_user() {
  local fd
  exec {fd}<>"/dev/tcp/127.0.0.1/$irc"
  sock[$1]=$fd
  printf 'NICK %s\r\nUSER %s 0 * :%s\r\nJOIN #lab\r\n' "$1" "$1" "$1" >&"$fd"
  (while IFS= read -r l <&"$fd"; do case $l in PING*) printf 'PONG%s\n' "${l#PING}" >&"$fd" ;; esac; done) &
  pids+=($!)
}
from() { printf 'PRIVMSG %s :%s\r\n' "$2" "$3" >&"${sock[$1]}"; }
client() {
  t new-session -d -x 160 -y 40 \
    "TJATTUI_URL=tcp://127.0.0.1:$relay TJATTUI_PASSWORD=e2e '$bin' 2>'$dir/err'; cat '$dir/err'; sleep 60"
  t pipe-pane "cat >>'$dir/raw'"
}

irc_user zed
client
see "connects to the relay" "connected"
see "opens the channel" "╭ #lab 2 members"

from zed '#lab' 'hello channel'
see "shows a channel message" "hello channel"

from zed robin 'a private hello'
see "shows the sender of a private message in the header" "zed.*connected"
t send-keys M-a
see "Alt-A opens the private message" "╭ @zed "
see "shows the private message" "a private hello"

say "/join #new"
see "/join opens the channel" "╭ #new "
say "/query zed second hello"
see "/query goes back to an open conversation" "╭ @zed "
see "/query sends its text" "second hello"
say "/query ivo"
see "/query opens a new conversation" "╭ @ivo "

irc_user kim
from zed robin 'the older one'
# The times of WeeChat are in seconds.
sleep 1.1
from kim robin 'the newer one'
see "the header names the newest sender" "kim \+1.*connected"
t send-keys M-a
see "Alt-A opens the same one" "╭ @kim "
t send-keys M-a
see "Alt-A opens the next one" "╭ @zed "

say "/buffer hide irc.test.kim"
sleep 1
from kim robin 'from a hidden buffer'
sleep 1
from zed '#lab' 'robin: a mention'
see "shows the mention" "zed in|a mention"
for _ in $(seq 50); do
  if grep -aq '777;notify;[^;]*;.*a mention' "$dir/raw"; then break; fi
  sleep 0.1
done
grep -aq '777;notify;[^;]*;.*a mention' "$dir/raw"
if grep -aq '777;notify;[^;]*;from a hidden buffer' "$dir/raw"; then
  echo "FAIL: a hidden buffer gives a notification" >&2
  exit 1
fi
echo "ok: a mention gives a notification, a hidden buffer does not"

t send-keys C-c
sleep 1
t kill-server
irc_user mia
from mia robin 'while you were away'
sleep 1.5
client
see "shows a new sender from the time without a client" "mia.*connected"
t send-keys M-a
see "Alt-A opens it" "╭ @mia "
see "shows its message" "while you were away"

echo "all passed"
