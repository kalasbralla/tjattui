#!/usr/bin/env bash
# Starts a WeeChat with a made-up chat (scripts/seed.py) and a relay on 127.0.0.1, for tests,
# for agents and for the README pictures. It prints the command that connects tjattui to it.
# Ctrl-C stops WeeChat and deletes its temp folder.
set -euo pipefail
if [ -z "${TJT_DEMO_SHELL:-}" ]; then
  TJT_DEMO_SHELL=1 exec nix shell nixpkgs#weechat -c "$0" "$@"
fi
port=${TJT_DEMO_PORT:-9411}
dir=$(mktemp -d)
pid=
stop() {
  if [ -n "$pid" ]; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -rf "$dir"
}
trap stop EXIT
trap 'exit 0' INT TERM
mkdir -p "$dir/python/autoload"
cp "$(dirname "$0")/seed.py" "$dir/python/autoload/"
weechat-headless --dir "$dir" \
  -r "/set relay.network.bind_address 127.0.0.1;/set relay.network.password demo;/relay add ipv4.weechat $port" \
  >/dev/null 2>&1 &
pid=$!
for _ in $(seq 50); do
  if (echo >"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then break; fi
  sleep 0.2
done
echo "TJATTUI_URL=tcp://127.0.0.1:$port TJATTUI_PASSWORD=demo cargo run --release"
wait "$pid"
