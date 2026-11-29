---
name: formal-lobby-start
description: Model-checks the lobby start lifecycle and persisted auto start (Quint, Apalache). Use when changing start_mashup, claim_auto_start, auto_start, start_lobby or the lobby TTL in src/mashup or src/store/mashup.rs.
---

# formal-lobby-start: one start, no start after cancel

Model: `lobby_start.qnt` (header lists the guards and the code lines it covers).

## Rerun

- `docs/formal-verification/lobby-start/run.sh [variant]` is the fast check: `quint run` random simulation (500000 samples, 12 steps; `LOBBY_SAMPLES`, `LOBBY_MAX_STEPS`), no JVM, no Apalache, about 10 to 20 s. A failure is real, a pass proves nothing. A hard 60 s limit (`LCCP_FAST_TIMEOUT`, or `LOBBY_TIMEOUT`) prints a message and exits 2: that is a failure, never a pass.
- `docs/formal-verification/lobby-start/run.sh --full [variant]` runs `quint verify` (Apalache, every behaviour up to the step bound). Slow. Run it only when the user approved it, before merging to main or opening a PR.
- Needs macOS arm64, node and npm. Installs into `~/.cache/lccp-quint` on first use.

## Exit codes

0 = no invariant violated; 1 = invariant violated; 2 = usage, install or tool error; 124 = fast run timed out (fail).
Expected: `real` exits 0; every `break-*` variant and `window-crash-after-claim` exits 1.

## Coverage record

Sync commit: `940714c` (store and service as of `d4f630f`, timer in src/cogs/mashup.rs and src/bot.rs). Timer code reviewed: `spawn_auto_start` (src/cogs/mashup.rs) sleeps until `auto_start_at`, then `auto_start_round` -> `MashupService::auto_start` (the claim). It is spawned from `/host` only when the view has a deadline (`armed = scheduled`) and at startup by `schedule_pending_auto_starts` (src/bot.rs:259) for every `pending_auto_starts` row (re-armed after a restart; a past deadline fires at once). A leftover timer after a host Start, cancel or tick start loses the claim (`Skipped`). Timers are tokio tasks, lost on restart. This matches the model. Not covered: Discord posting after a start (`render_tick_view`), the exact sleep length, the active-contest tick, several lobbies.

## Results at 940714c

Fast (no flag), 12 runs each: `real` exits 0 every time; every `break-*` variant and `window-crash-after-claim` exits 1 every time. With the old 20000 samples `break-no-start-guard` passed about 1 run in 2: its counterexample is 9 steps deep and random simulation rarely reaches it, so the default is now 500000 samples.
`--full`, one run each: `real` 0 (63 s), `break-no-start-guard` 1 (23 s), `break-no-start-guard-cancel` 1 (7 s), `break-no-players-guard` 1 (6 s), `break-claim-unguarded` 1 (7 s), `break-ttl-from-created` 1 (6 s), `window-crash-after-claim` 1 (6 s).
`window-crash-after-claim` is an accepted window: a restart between the claim and the start transaction loses the auto start; it must keep failing.
