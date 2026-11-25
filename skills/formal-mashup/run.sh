#!/usr/bin/env bash
# Usage: run.sh [variant]   variant = real (default) | real-finish | fixed | break-no-active-guard | break-no-rate-in-tx
# Fetches pinned Temurin JRE and tla2tools.jar into ~/.cache/lccp-tla on first use (user-local, sha256 checked),
# then runs TLC on MashupSolves.tla with <variant>.cfg. Exit 0 = no invariant violated; non-zero = violation or error.
# macOS arm64 only (the JRE pin). TLC writes traces to $TMPDIR, not the repo.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
variant="${1:-real}"
cache="$HOME/.cache/lccp-tla"
jar_url="https://github.com/tlaplus/tlaplus/releases/download/v1.7.4/tla2tools.jar"
jar_sha="936a262061c914694dfd669a543be24573c45d5aa0ff20a8b96b23d01e050e88"
jre_url="https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2/OpenJDK21U-jre_aarch64_mac_hotspot_21.0.13.1_2.tar.gz"
jre_sha="848feb1906c7de79de4f8391636042193fbd46eff86e26299506c4656f62c260"
[ "$(uname -sm)" = "Darwin arm64" ] || { echo "run.sh pins a macOS arm64 JRE; edit jre_url/jre_sha for this machine" >&2; exit 2; }
[ -f "$here/$variant.cfg" ] || { echo "no such variant: $variant" >&2; exit 2; }
mkdir -p "$cache"
fetch() { # url sha dest
  [ -f "$3" ] || curl -fsSL "$1" -o "$3.part" && [ -f "$3.part" ] && mv "$3.part" "$3"
  echo "$2  $3" | shasum -a 256 -c - >/dev/null || { echo "sha256 mismatch: $3" >&2; rm -f "$3"; exit 2; }
}
fetch "$jar_url" "$jar_sha" "$cache/tla2tools.jar"
fetch "$jre_url" "$jre_sha" "$cache/jre.tar.gz"
if [ ! -d "$cache/jre" ]; then
  mkdir -p "$cache/jre.tmp" && tar -xzf "$cache/jre.tar.gz" -C "$cache/jre.tmp" && mv "$cache/jre.tmp" "$cache/jre"
fi
java="$(find "$cache/jre" -path '*Contents/Home/bin/java' | head -1)"
meta="$(mktemp -d)"
cd "$here"
"$java" -XX:+UseParallelGC -cp "$cache/tla2tools.jar" tlc2.TLC -deadlock -workers auto \
  -metadir "$meta" -config "$variant.cfg" MashupSolves.tla
