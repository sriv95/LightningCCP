#!/usr/bin/env bash
# Usage: run.sh [variant] [--full]
#   variant = real (default) | real-finish | fixed | break-no-active-guard | break-no-rate-in-tx
#   (no flag) fast: `quint run` random simulation, no JVM, no Apalache, about 20 s (1.2M samples); a pass is not a proof.
#             Hard 60 s timeout: on expiry it exits 2 with a message, never a silent pass.
#   --full  `quint verify` (Apalache), checks every behaviour up to the step bound. Run --full only when
#           the user approved it, before merging to main or opening a PR.
# Installs into ~/.cache/lccp-quint on first use (user-local, no sudo): Quint $quint_ver from npm,
# a pinned Temurin JRE 21 (sha256 checked), and Apalache, which `quint verify` fetches itself into
# $QUINT_HOME. Needs node and npm on PATH. macOS arm64 only (the JRE pin).
# Exit 0 = no invariant violated; 1 = invariant violated; 2 = usage, install, tool error or fast-run timeout.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
quint_ver="0.34.0"
max_steps=12   # longest run: 2 players x 4 check steps + 2 give-ups + 2 tick steps, so this covers every behaviour
cache="$HOME/.cache/lccp-quint"
jre_url="https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21.0.13.1%2B2/OpenJDK21U-jre_aarch64_mac_hotspot_21.0.13.1_2.tar.gz"
jre_sha="848feb1906c7de79de4f8391636042193fbd46eff86e26299506c4656f62c260"

variant=real full=0
for a in "$@"; do
  case "$a" in --full) full=1 ;; -*) echo "unknown flag: $a" >&2; exit 2 ;; *) variant="$a" ;; esac
done
case "$variant" in
  real)                  main=real;                  inv="FinishedBoardFrozen GaveUpNoMoreSolves" ;;
  real-finish)           main=real;                  inv=FinishedBoardFrozen ;;
  fixed)                 main=fixed;                 inv="FinishedBoardFrozen GaveUpNoMoreSolves" ;;
  break-no-active-guard) main=break_no_active_guard; inv="FinishedBoardFrozen GaveUpNoMoreSolves" ;;
  break-no-rate-in-tx)   main=break_no_rate_in_tx;   inv="FinishedBoardFrozen GaveUpNoMoreSolves" ;;
  *) echo "no such variant: $variant" >&2; exit 2 ;;
esac
[ "$(uname -sm)" = "Darwin arm64" ] || { echo "run.sh pins a macOS arm64 JRE; edit jre_url/jre_sha for this machine" >&2; exit 2; }
command -v npm >/dev/null || { echo "npm not found" >&2; exit 2; }

mkdir -p "$cache"
quint="$cache/node_modules/.bin/quint"
if [ "$(cat "$cache/quint.version" 2>/dev/null)" != "$quint_ver" ]; then
  npm install --silent --no-audit --no-fund --prefix "$cache" "@informalsystems/quint@$quint_ver" >&2
  echo "$quint_ver" > "$cache/quint.version"
fi
if [ "$full" = 1 ]; then
  if [ ! -d "$cache/jre" ]; then
    curl -fsSL "$jre_url" -o "$cache/jre.tar.gz"
    echo "$jre_sha  $cache/jre.tar.gz" | shasum -a 256 -c - >/dev/null \
      || { echo "sha256 mismatch: $cache/jre.tar.gz" >&2; rm -f "$cache/jre.tar.gz"; exit 2; }
    rm -rf "$cache/jre.tmp"; mkdir "$cache/jre.tmp"
    tar -xzf "$cache/jre.tar.gz" -C "$cache/jre.tmp" && mv "$cache/jre.tmp" "$cache/jre" && rm -f "$cache/jre.tar.gz"
  fi
  JAVA_HOME="$(find "$cache/jre" -path '*Contents/Home' | head -1)"
  export JAVA_HOME PATH="$JAVA_HOME/bin:$PATH"
fi
export QUINT_HOME="$cache/home"   # Apalache and the Rust evaluator land here, not in ~/.quint

work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
cd "$work"   # Apalache writes _apalache-out into the cwd, keep it out of the repo
model="$here/mashup_solves.qnt"
# The model stops when every action is done; that is not a deadlock bug, so switch the check off.
echo '{"checker": {"no-deadlock": true}}' > "$work/apalache.json"
if [ "$full" = 0 ]; then
  # quint run exits 1 on a violation. macOS has no GNU timeout, so perl is the watchdog: it runs quint in its
  # own process group and, on expiry (or INT/TERM), SIGKILLs that whole group (quint and its evaluator child)
  # by group id, never by name. It exits 124 on expiry and waits for quint, so no watchdog outlives the run.
  rc=0
  perl -e '$t = shift; $pid = fork // die; if (!$pid) { setpgrp(0, 0); exec @ARGV or exit 127 }
    $SIG{ALRM} = sub { kill "KILL", -$pid; waitpid($pid, 0); exit 124 };
    $SIG{INT} = $SIG{TERM} = sub { kill "KILL", -$pid; waitpid($pid, 0); exit 130 };
    alarm $t; waitpid($pid, 0); alarm 0; kill "KILL", -$pid; exit($? & 127 ? 128 + ($? & 127) : $? >> 8)' \
    "${LCCP_FAST_TIMEOUT:-60}" "$quint" run "$model" --main "$main" --invariants $inv --max-steps "$max_steps" --max-samples 1200000 || rc=$?
  if [ "$rc" -eq 124 ]; then echo "run.sh: fast run exceeded ${LCCP_FAST_TIMEOUT:-60} s timeout, FAILED (not a pass)" >&2; exit 2; fi
  exit "$rc"
fi
rc=0
"$quint" verify "$model" --apalache-config "$work/apalache.json" --main "$main" --invariants $inv --max-steps "$max_steps" \
  --out-itf "$work/trace.itf.json" || rc=$?
if [ "$rc" -ne 0 ] && [ -f "$work/trace.itf.json" ]; then
  python3 -I - "$work/trace.itf.json" <<'PY'
import json, sys
st = json.load(open(sys.argv[1]))["states"]
key = next(k for k in st[0] if k.endswith("::last"))
print("trace actions:", ",".join(s[key] for s in st[1:]))
PY
fi
exit "$rc"
