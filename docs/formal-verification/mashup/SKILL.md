---
name: formal-mashup
description: Model-checks mashup contest solve recording against finish and give-up (Quint, Apalache). Use when changing check, refresh, record_mashup_solves, give_up, mark_mashup_gave_up, finish_mashup or the tick ending in src/mashup or src/store/mashup.rs.
---

# formal-mashup: solves vs finish and give-up

**Promise 1.** Once a contest is finished, its board stays the one the stored rating changes were computed from.
**Promise 2.** A player who gave up gets no further solves.
**Harm.** A solve written after finish or give-up changes the final board and standings, while rating changes are already stored and never recomputed.

## Run (fast default a few seconds; `--full` about 5 s per failing variant, about 40 s for `fixed`)

`docs/formal-verification/mashup/run.sh [variant] [--full]` (macOS arm64, needs node and npm). First run installs, user-local and without sudo, into `~/.cache/lccp-quint`: Quint 0.34.0 from npm, a pinned Temurin JRE 21 (sha256 checked), and Apalache, which `quint verify` downloads into `~/.cache/lccp-quint/home` (about 390 MB in all). No flag = fast: `quint run` (random simulation, no JVM, about 20 s for 1.2M samples, hard 60 s timeout that kills the whole quint process group and exits 2): a failure is real, a pass proves nothing. `--full` runs `quint verify` (Apalache), which checks every behaviour up to 12 steps; run it only when the user approved it, before merging to main or opening a PR. Exit 0 = no violation, 1 = invariant violated, 2 = usage, install or timeout error. A failing run ends with `trace actions: ...`.

| variant | guards in model | expected | trace actions |
|---|---|---|---|
| `real` | status guard, active guard, ratings in finish tx (the code now) | passes | none |
| `real-finish` | same as `real`, only promise 1 checked | passes | none |
| `fixed` | status guard, active guard, ratings computed inside the finish transaction | passes | none |
| `break-no-active-guard` | `fixed` minus the active guard | FAILS `GaveUpNoMoreSolves` | CheckStatus, CheckPlayer, GiveUp, CheckCf, CheckWrite |
| `break-no-rate-in-tx` | `fixed` minus ratings-in-finish | FAILS `FinishedBoardFrozen` | CheckStatus, TickView, CheckPlayer, CheckCf, CheckWrite, TickFinish |

Apalache returns one shortest counterexample, so another equally valid order can appear (a different player, or a swapped step that does not matter). The failing invariant must stay the same.
`real` and `fixed` now have the same switches (the fix landed in code). The old failing behaviour is in the Finding section, fixed by fix/mashup-solve-race.
Variants are instance modules at the bottom of `mashup_solves.qnt` (`real`, `fixed`, `break_no_active_guard`, `break_no_rate_in_tx`), each setting the three switches; `run.sh` picks one with `--main` and the invariants to check. Pins: Quint 0.34.0 was the latest stable npm release on 2026-11-26; Apalache is the version Quint 0.34.0 defaults to (0.62.4); JRE 21.0.13.1+2 (sha256 848feb19...f62c260).

## Finding (fixed in code; was: both promises broken at 9b4d832)

Give-up: 1. `check` reads the mashup, it is active (service.rs:470). 2. `check` reads the players, the player is active (service.rs:474-478). 3. `refresh` reads Codeforces and finds a solve (service.rs:524). 4. The player presses give up: `mark_mashup_gave_up` sets active=0 (store/mashup.rs:520-528). 5. `refresh` calls `record_mashup_solves`, which inserts the solve with no status or active check (service.rs:543, store/mashup.rs:484-498). The gave-up player now has a solve.
Finish: steps 1-3 as above. 4. Tick reads the board and `rating_changes` from it (tick.rs:60-62). 5. `check` writes its solve. 6. `finish_mashup` stores the ratings and sets status finished (store/mashup.rs:533-551). The finished board differs from the one the ratings came from. A write after `finish_mashup` does the same.
Fix: `record_mashup_solves` is one INSERT..SELECT that requires status='active' and active=1 (store/mashup.rs:447-462); tick finishes through `finish_mashup_rated`, which rates from the board read inside the finish transaction (store/mashup.rs:494-522, tick.rs:64-74). Both races are modeled by `real`/`real-finish`, which pass.

## Coverage record

Sync commit: `5a2a62f` (move forward only after confirming `mashup_solves.qnt` still describes the code at the new commit).
Covered: `MashupService::check`, `give_up`, `refresh` (src/mashup/service.rs:470-545); `Store::record_mashup_solves`, `mark_mashup_gave_up`, `finish_mashup`, `finish_mashup_rated`, `replace_cell` (guard comparison), `cancel_mashup` (src/store/mashup.rs:302, 407, 484-551); `MashupService::tick` finish path (src/mashup/tick.rs:58-66); `run`/`tx`/`write` atomicity (src/store/base.rs:500-535).
Each action in `mashup_solves.qnt` carries its file:line in a comment.

## Bounds and assumptions

This model replaced an earlier TLA+ model of the same code.

- Bound: 12 steps is the longest possible run (2 players x 4 check steps, 2 give-ups, 2 tick steps), so a pass covers every behaviour of this model.
- 2 players, 2 problems, 1 contest, each player runs `check` once and may give up once, tick finishes once. The Codeforces read returns any subset of problems.
- Each store call is one atomic step (one connection thread, base.rs:500-535). Separate store calls inside one service method are separate steps.
- Not modeled: `cancel_mashup` (matches only status='lobby', store/mashup.rs:409, never an active contest), `replace_claimed` and bingo modes, `ends_at` filtering of solves, the tick's own `read_players` reads (same task, runs before the finish, tick.rs:40-56), several contests, two ticks at once, restarts.
- `real` and `fixed` model the code after the fix; the `break-*` variants are scratch removals of one guard.

## Real bug or modeling error

Read the counterexample as steps. Open each cited file:line. If every step is a real call order the code allows (two Discord handlers and the tick run concurrently on the tokio runtime), it is a real bug: keep the property. If a step needs an order the code forbids, or the model lacks a guard the code has, fix the `.qnt` and its comment, not the property. Never weaken an invariant to get a pass.

## After changing the covered code

1. Run `real`. Compare with the table. 2. If you added a guard, flip its switch in the `real` instance and expect pass. 3. If you added a new writer of `mashup_solves` or `mashups.status`, add an action and a file:line comment. 4. Re-run the break variants: both must still fail. 5. Update the sync commit.

## Break demo (done at 9b4d832)

Scratch variants `break-no-active-guard` and `break-no-rate-in-tx` start from `fixed` (passes) and remove one guard each, mirroring leaving `record_mashup_solves` without the `active = 1` check and `finish_mashup` without ratings computed in its transaction. Both fail with a counterexample. The variants stay in the repo as instance modules; no product code was edited.
