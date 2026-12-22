#!/usr/bin/env bash
# Makes the README pictures and the demo in docs/screens from a made-up chat (scripts/seed.py).
# tjattui runs in foot (sixel images) in a headless sway, so no window opens. wtype sends the
# keys, vncdo clicks and grim takes the pictures. It needs JetBrainsMono Nerd Font and an emoji font.
set -euo pipefail
if [ -z "${TJT_SCREENS_SHELL:-}" ]; then
  TJT_SCREENS_SHELL=1 exec nix shell nixpkgs#weechat nixpkgs#sway nixpkgs#foot nixpkgs#wtype \
    nixpkgs#grim nixpkgs#wayvnc \
    nixpkgs#python3Packages.vncdotool nixpkgs#ffmpeg nixpkgs#chromium -c "$0" "$@"
fi
cd "$(dirname "$0")/.."
port=${TJT_SCREENS_PORT:-9411}
out=docs/screens
tmp=$(mktemp -d)
wc=
sw=
cleanup() {
  for p in $sw $wc; do
    kill "$p" 2>/dev/null || true
    wait "$p" 2>/dev/null || true
  done
  rm -rf "$tmp"
}
trap cleanup EXIT
trap 'exit 1' INT TERM
log() { echo "$(date +%T) $*" >&2; }

nix develop -c cargo build --release
mkdir -p "$tmp/config/tjattui" "$tmp/state" "$tmp/frames" "$out"
printf '[ui]\neffects = false\n' >"$tmp/config/tjattui/config.toml"
TJT_DEMO_SHELL=1 TJT_DEMO_PORT=$port scripts/demo.sh >/dev/null &
wc=$!
for _ in $(seq 50); do
  if (echo >"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then break; fi
  sleep 0.2
done

# sway and its children get this environment, so foot and tjattui do too.
unset WAYLAND_DISPLAY DISPLAY SWAYSOCK NIRI_SOCKET
export XDG_RUNTIME_DIR=$tmp/run XDG_CONFIG_HOME=$tmp/config XDG_STATE_HOME=$tmp/state \
  XDG_CACHE_HOME=$tmp/cache
export TJATTUI_URL=tcp://127.0.0.1:$port TJATTUI_PASSWORD=demo
mkdir -m 700 "$XDG_RUNTIME_DIR"
printf 'default_border none\n' >"$tmp/sway.conf"
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
  sway -c "$tmp/sway.conf" >"$tmp/sway.log" 2>&1 &
sw=$!
for _ in $(seq 50); do
  if ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock >/dev/null 2>&1; then break; fi
  sleep 0.2
done
SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock)
WAYLAND_DISPLAY=$(basename "$(ls "$XDG_RUNTIME_DIR"/wayland-[0-9])")
export SWAYSOCK WAYLAND_DISPLAY

# A pause after each key, so that Escape and a next Alt key do not join into one sequence.
# wtype waits before the first key, else foot can miss it.
key() {
  wtype -s 200 "$@"
  sleep 0.4
}

# The screen without the header row, whose clock changes each minute.
look() { grim -g "0,40 ${W}x$((H - 40))" "$1"; }
# The previews come in over some seconds, so wait until the screen stays the same for 2 s.
settle() {
  local a=$tmp/a.png b=$tmp/b.png
  sleep "${1:-2}"
  look "$b"
  for _ in $(seq 8); do
    sleep 2
    mv "$b" "$a"
    look "$b"
    if cmp -s "$a" "$b"; then return; fi
  done
}

# A foot window that fills an output of $1 x $2 logical pixels at scale 2.
start() {
  W=$1 H=$2
  swaymsg -q '[app_id=tjt] kill' || true
  swaymsg -q "output HEADLESS-1 resolution $(($1 * 2))x$(($2 * 2)) scale 2"
  sleep 0.5
  swaymsg -q exec "foot --app-id tjt -o 'font=JetBrainsMono Nerd Font:size=12' -o pad=14x10 -o resize-by-cells=no \
    -o colors-dark.background=160a24 $PWD/target/release/tjattui"
  settle 4
  go terminals
}

go() {
  open -M ctrl k -m ctrl
  key "$1"
  settle 1
  open -k Return
}

# Send a key that opens a page or a popup. Send it again when the screen does not change.
open() {
  look "$tmp/before.png"
  for _ in 1 2 3; do
    key "$@"
    settle 1
    look "$tmp/after.png"
    if ! cmp -s "$tmp/before.png" "$tmp/after.png"; then return; fi
  done
  echo "no change after: $*" >&2
  exit 1
}

back() { open -k Escape; }

shot() {
  log "shot $1"
  grim "$out/$1.png"
  echo "$out/$1.png"
}

n=0
# One frame of the demo, shown for $1 seconds.
frame() {
  n=$((n + 1))
  log "frame $n"
  local f
  f=$(printf '%s/frames/%02d.png' "$tmp" "$n")
  grim "$f"
  printf "file '%s'\nduration %s\n" "$f" "$1" >>"$tmp/frames.txt"
}

start 1600 960
shot chat
frame 3
open -k F6
shot themes
# Up goes through dark themes only. q closes the picker and restores the theme.
for _ in 1 2 3 4; do
  key -k Up
  settle 1
  frame 1.2
done
key q
settle 1
open -M ctrl k -m ctrl
key rust
settle 1
frame 1.5
open -k Return
frame 2
go terminals
open -k F7
shot daily
frame 2.5
back
open -M alt g -m alt
shot gallery
frame 2
back
settle 1
frame 1
open -M alt l -m alt
shot search
back
open -k F1
open -k Tab
open -k Tab
shot settings
back
# A click on the nick of the second message opens its profile. A headless sway has no mouse, so the
# click comes over a local VNC connection.
wayvnc 127.0.0.1 $((port + 1)) >/dev/null 2>&1 &
sleep 1
look "$tmp/before.png"
timeout 20 vncdo -s 127.0.0.1::$((port + 1)) move 200 343 pause 0.5 move 240 343 pause 0.5 click 1 pause 1
settle 1
look "$tmp/after.png"
if cmp -s "$tmp/before.png" "$tmp/after.png"; then
  echo "the click opened no profile" >&2
  exit 1
fi
shot profile

# The concat demuxer needs the last file again for its duration.
last=$(tail -2 "$tmp/frames.txt" | head -1)
echo "$last" >>"$tmp/frames.txt"
ffmpeg -loglevel error -y -f concat -safe 0 -i "$tmp/frames.txt" -fps_mode vfr \
  -vf "scale=1280:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a" \
  -loop 0 "$out/demo.gif"
echo "$out/demo.gif"

start 1000 640
shot narrow

log "social"
chromium --headless --disable-gpu --hide-scrollbars --allow-file-access-from-files \
  --window-size=1280,640 --screenshot="$PWD/docs/social.png" "file://$PWD/scripts/social.html" \
  >/dev/null 2>&1
echo docs/social.png
