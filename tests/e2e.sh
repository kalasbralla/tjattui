#!/usr/bin/env bash
# End to end: ngircd, Ergo (for IRCv3), WeeChat with a relay, and tjattui in tmux, on 127.0.0.1. `nix flake
# check` runs it on the package. By hand: nix build .#checks.x86_64-linux.e2e -L
# For a local build, set TJATTUI_BIN. The ports can change too, for tests in parallel.
set -euo pipefail
bin=${TJATTUI_BIN:-tjattui}
irc=${E2E_IRC_PORT:-16667}
v3=${E2E_V3_PORT:-16668}
relay=${E2E_RELAY_PORT:-19000}
tls=${E2E_TLS_PORT:-19001}
dir=$(mktemp -d)
export LC_ALL=C.UTF-8 HOME=$dir XDG_CONFIG_HOME=$dir/config XDG_STATE_HOME=$dir/state \
  XDG_CACHE_HOME=$dir/cache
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

# The command of the WeeChat user guide, 11.3.
certificate() {
  openssl req -nodes -newkey rsa:2048 -keyout "$1" -x509 -days 365 -out "$1" -subj /CN=relay 2>/dev/null
}
mkdir -p "$dir/weechat/tls"
certificate "$dir/weechat/tls/relay.pem"
weechat-headless --dir "$dir/weechat" -r "/set relay.network.bind_address 127.0.0.1;\
/set relay.network.password e2e;/relay add ipv4.weechat $relay;\
/relay add ipv4.tls.weechat $tls;\
/server add test 127.0.0.1/$irc -notls -nicks=robin -autojoin=#lab;/connect test" >/dev/null 2>&1 &
pids+=($!)
wait_port "$relay"
wait_port "$tls"

# An IRC user over a plain socket: irc_user <nick> [port] [channel], then from <nick> <target>
# <text>. The file <nick> has what the user got.
declare -A sock
irc_user() {
  local fd
  exec {fd}<>"/dev/tcp/127.0.0.1/${2:-$irc}"
  sock[$1]=$fd
  printf 'CAP REQ :message-tags batch draft/multiline\r\nCAP END\r\nNICK %s\r\nUSER %s 0 * :%s\r\nJOIN %s\r\n' \
    "$1" "$1" "$1" "${3:-#lab}" >&"$fd"
  (while IFS= read -r l <&"$fd"; do case $l in PING*) printf 'PONG%s\n' "${l#PING}" >&"$fd" ;; esac; echo "$l"; done >"$dir/$1") &
  pids+=($!)
}
# Waits until the user $2 got a line that matches $3.
got() {
  for _ in $(seq 100); do
    if grep -qE -- "$3" "$dir/$2"; then
      echo "ok: $1"
      return
    fi
    sleep 0.1
  done
  echo "FAIL: $1 ($2 got no line that matches: $3)" >&2
  tail -5 "$dir/$2" >&2
  exit 1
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

from kim robin 'an active one'
see "the header lists the active buffers" "act [0-9]+ .*kim.*connected"
t send-keys Escape
sleep 0.2
t send-keys 2
see "Esc and a number open the buffer" "╭ #lab "
say "/query zed back again"
see "and back" "╭ @zed "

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

say "/query zed one more"
# WeeChat has run the /query when zed has its text, so the new nick comes after it.
got "goes back to a private buffer" zed "PRIVMSG zed :one more"
see "and shows it" "╭ @zed "
t send-keys -l "only for zed"
printf 'NICK zed_away\r\n' >&"${sock[zed]}"
see "a private buffer stays open after a nick change" "╭ @zed_away "
see "and keeps the text of the input" "zed_away › only for zed"
t send-keys C-u

cat >"$dir/ergo.yaml" <<CONF
network: { name: Test }
server:
  name: v3.example.test
  listeners: { "127.0.0.1:$v3": {} }
  casemapping: ascii
  enforce-utf8: true
  max-sendq: 96k
  ip-limits: { count: false, throttle: false }
  ip-cloaking: { enabled: false }
datastore: { path: $dir/ergo.db }
languages: { enabled: false }
accounts:
  authentication-enabled: true
  registration: { enabled: true, bcrypt-cost: 4 }
  multiclient: { enabled: false }
channels: { default-modes: +n }
limits:
  nicklen: 32
  identlen: 20
  channellen: 64
  awaylen: 390
  kicklen: 390
  topiclen: 390
  monitor-entries: 100
  whowas-entries: 100
  chan-list-modes: 60
  registration-messages: 1024
  multiline: { max-bytes: 4096, max-lines: 100 }
logging: [{ method: stderr, type: "*", level: info }]
CONF
ergo initdb --conf "$dir/ergo.yaml" --quiet
ergo run --conf "$dir/ergo.yaml" >"$dir/ergo.log" 2>&1 &
pids+=($!)
wait_port "$v3"
irc_user zoe "$v3" '#v3'
say "/server add v3 127.0.0.1/$v3 -notls -nicks=robin -autojoin=#v3"
say "/connect v3"
got "connects to a server with IRCv3" zoe "robin!.* JOIN"
sleep 0.5
t send-keys C-k
t send-keys -l "v3"
t send-keys Down Enter
see "opens its channel" "╭ #v3 2 members"
from zoe '#v3' 'shall we ship it?'
see "shows the question" "shall we ship it"

gone() {
  for _ in $(seq 100); do
    if ! t capture-pane -p | grep -qE -- "$2"; then
      echo "ok: $1"
      return
    fi
    sleep 0.1
  done
  echo "FAIL: $1 (a row still matches: $2)" >&2
  exit 1
}
# The account and the away state, with the mouse on the nick in the row above its message.
mouse() {
  local rows y line x
  mapfile -t rows < <(t capture-pane -p)
  for y in "${!rows[@]}"; do
    if [[ ${rows[y + 1]-} == *"shall we ship it?"* ]]; then break; fi
  done
  line=${rows[y]%%zoe*}
  x=$((${#line} + 2))
  for k in "$@"; do t send-keys -l "$(printf '\e[<%d;%d;%d%s' "${k%?}" "$x" $((y + 1)) "${k: -1}")"; done
}
printf 'NS REGISTER e2e-e2e-e2e\r\n' >&"${sock[zoe]}"
got "makes an account" zoe "[Aa]ccount created"
printf 'AWAY :lunch\r\n' >&"${sock[zoe]}"
got "goes away" zoe " 306 zoe "
mouse 35M
see "the card of a nick shows that it is away" "zoe +.*, away"
see "and its account" "account zoe"
printf 'AWAY\r\n' >&"${sock[zoe]}"
got "comes back" zoe " 305 zoe "
mouse 0M 0m
see "a click opens the profile with the account" "account zoe"
gone "a nick that is back is not away" ", away"
t send-keys Escape
t send-keys M-r
see "Alt-R starts a reply" "↳ reply to zoe +shall we ship it"
say "yes"
got "the reply has the id of the message" zoe '@.*\+draft/reply=[^ ]+ .*PRIVMSG #v3 :zoe: yes'
see "the reply shows what it answers" "╭ zoe shall we ship it"
id=$(sed -nE 's/^@([^ ]*;)?msgid=([^; ]+).*PRIVMSG #v3 :zoe: yes.*/\2/p' "$dir/zoe")
printf '@+draft/reply=%s PRIVMSG #v3 :great\r\n' "$id" >&"${sock[zoe]}"
see "shows the reply of another user" "╭ robin zoe: yes"

# The reactions. The F1 page puts the trigger in WeeChat, "messages" is its third section.
t send-keys F1 Tab Tab Down Down Down Down Down Down Enter
see "F1 has a row for the reactions" "reactions and typing of others +● on"
t send-keys Escape
sleep 1
tags() { printf '@%s;+draft/reply=%s TAGMSG #v3\r\n' "$2" "$3" >&"${sock[$1]}"; }
tags zoe '+draft/react=👍' "$id"
see "shows the reaction of another user" "👍 1"
t send-keys M-r
see "the reply bar has emoji to click" "reply to zoe +great .*🎉"
t send-keys -l '🎉'
t send-keys Enter
got "an emoji as the reply is a reaction" zoe '@.*\+draft/react=🎉.* TAGMSG #v3'
see "the own reaction shows" "🎉 1"
great=$(sed -nE 's/^@([^ ]*;)?\+draft\/reply=([^; ]+).* TAGMSG #v3.*/\2/p' "$dir/zoe" | tail -1)
tags zoe '+draft/react=🎉' "$great"
see "two users with one emoji count two" "🎉 2"
tags zoe '+draft/unreact=🎉' "$great"
see "a reaction can go away" "🎉 1"

# The typing notices. The own ones are off until F1 turns them on, in the row after the triggers.
tags_typing() { printf '@+typing=%s TAGMSG #v3\r\n' "$1" >&"${sock[zoe]}"; }
tags_typing active
see "shows who types" "zoe is typing"
from zoe '#v3' 'typed it'
gone "a message ends the typing" "zoe is typing"
tags_typing active
see "shows it again" "zoe is typing"
gone "an old typing notice goes away" "zoe is typing"
t send-keys -l "quiet"
sleep 1
if grep -q '+typing=.* TAGMSG' "$dir/zoe"; then
  echo "FAIL: sends typing notices without a yes" >&2
  exit 1
fi
echo "ok: sends no typing notices without a yes"
t send-keys C-u F1 Tab Tab Down Down Down Down Down Down Down Enter
see "F1 turns the own typing notices on" "tell others when you type +● on"
t send-keys Escape
sleep 1
t send-keys -l "loud"
got "sends a typing notice" zoe '\+typing=active.* TAGMSG #v3'
t send-keys C-u
got "ends it when the input is empty" zoe '\+typing=done.* TAGMSG #v3'

# Messages with line breaks.
multi() { printf '%s\r\n' "$@" >&"${sock[zoe]}"; }
multi 'BATCH +b1 draft/multiline #v3' '@batch=b1 PRIVMSG #v3 :first line' \
  '@batch=b1 PRIVMSG #v3 :next line' \
  '@batch=b1;draft/multiline-concat PRIVMSG #v3 : and its end' 'BATCH -b1'
see "a line break starts a new row" "│ +next line and its end"
printf 'uno\n\n/quit\n\\tres\n' | t load-buffer -
t paste-buffer -p
see "a paste keeps its line breaks" " {6}/quit "
t send-keys M-Enter
t send-keys -l "end"
t send-keys Enter
got "sends the lines as one message" zoe ' BATCH .*draft/multiline.*#v3'
got "no line of it is a command" zoe 'batch=.* PRIVMSG #v3 :/quit'
got "and keeps a backslash" zoe 'batch=.* PRIVMSG #v3 :\\tres'
got "and the line after Alt-Enter" zoe 'batch=.* PRIVMSG #v3 :end'
see "shows the own message in rows" "^ +│.*/quit "
from zoe '#v3' 'last one'
see "shows the next message" "last one"
t send-keys M-r
say "ok"
got "a reply after it has its tag" zoe '@.*\+draft/reply=[^ ]+ .*PRIVMSG #v3 :zoe: ok'

# What the server says shows in the open buffer, and /list is a list to click on.
say "/whois zoe"
see "the answer of a command shows in the open buffer" "• \[zoe\] .*"
say "/msg nobody hi"
see "an error too" "• nobody: No such nick"
multi 'JOIN #side' 'TOPIC #side :a side room' 'INVITE robin #side'
see "and an invite" "• You have been invited to #side by zoe"
say "/list"
see "/list opens the channels" "• #side +1 +a side room"
row=$(t capture-pane -p | grep -n '• #side ' | cut -d: -f1)
t send-keys -l "$(printf '\e[<0;20;%dM\e[<0;20;%dm' "$row" "$row")"
see "a click joins one" "╭ #side 2 members"
t send-keys C-k
t send-keys -l "#v3"
t send-keys Enter
see "Ctrl-K goes back" "╭ #v3 "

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
t send-keys C-k
t send-keys -l "#v3"
t send-keys Enter
see "the reactions are there after a new start" "👍 1"
t send-keys F1 Tab Tab Down Down Down Down Down Down
see "F1 knows that WeeChat has the trigger" "reactions and typing of others +● on"
t send-keys Enter
see "F1 turns it off" "reactions and typing of others +○ off"
t send-keys Escape
t send-keys C-c
sleep 1
t kill-server

# The setup with a self-signed certificate, then the client with the config that it wrote.
conf=$XDG_CONFIG_HOME/tjattui/config.toml
setup() { printf '%s\n' "$@" | "$bin" setup >"$dir/setup" 2>&1 || true; }
said() {
  if ! grep -qF -- "$2" "$dir/setup"; then
    echo "FAIL: $1 (the setup does not say: $2)" >&2
    cat "$dir/setup" >&2
    exit 1
  fi
  echo "ok: $1"
}
rm -rf "$XDG_CONFIG_HOME/tjattui"
fp=$(openssl x509 -noout -fingerprint -sha256 -in "$dir/weechat/tls/relay.pem" | cut -d= -f2)
setup "tcp://127.0.0.1:$tls" e2e
said "a tcp address of a TLS relay names tls://" "Relay address [tls://127.0.0.1:$tls]"
setup "tls://127.0.0.1:$tls" e2e n
said "the setup shows the fingerprint" "$fp"
if [ -e "$conf" ]; then
  echo "FAIL: a certificate without a yes is saved" >&2
  exit 1
fi
setup "tls://127.0.0.1:$tls" wrong y
said "a wrong password over TLS" "wrong password?"
setup "tls://127.0.0.1:$tls" e2e y y
said "the setup connects over TLS" "connected to WeeChat"
said "the setup adds the triggers after a yes" "The triggers are added."
grep -qF "tls_fingerprint = \"$fp\"" "$conf"
echo "ok: the setup saves the fingerprint"
t new-session -d -x 160 -y 40 "'$bin'"
see "connects over TLS" "connected"
say "/query mia over TLS"
got "sends over TLS" mia "PRIVMSG mia :over TLS"
t kill-server
sed -i "s/^tls_fingerprint = .*/tls_fingerprint = \"${fp//[0-9A-F]/0}\"/" "$conf"
t new-session -d -x 160 -y 40 "'$bin'"
see "refuses a different certificate" "down: new certificate: if you made it"
t kill-server
t new-session -d -x 160 -y 40 "TJATTUI_URL=tls://127.0.0.1:$tls '$bin'"
see "TJATTUI_URL does not use the fingerprint of the config" "down: unknown certificate"

echo "all passed"
