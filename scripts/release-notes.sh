#!/usr/bin/env bash
# Prints the section of a tag (vX.Y.Z) in CHANGELOG.md. It fails when Cargo.toml has a
# different version or the section is missing.
set -euo pipefail
cd "$(dirname "$0")/.."
version=${1#v}
cargo=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
if [ "$cargo" != "$version" ]; then
  echo "the tag is $version, but Cargo.toml has $cargo" >&2
  exit 1
fi
notes=$(awk -v h="## [$version]" 'index($0, "## [") == 1 { on = index($0, h) == 1; next } on' CHANGELOG.md)
if [ -z "$notes" ]; then
  echo "CHANGELOG.md has no section for $version" >&2
  exit 1
fi
echo "$notes"
