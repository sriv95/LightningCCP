---
name: formal-mashup
description: Model-checks mashup contest solve recording against finish and give-up (TLA+/TLC). Use when changing check, refresh, record_mashup_solves, give_up, mark_mashup_gave_up, finish_mashup or the tick ending in src/mashup or src/store/mashup.rs.
---

# formal-mashup: solves vs finish and give-up

**Promise 1.** Once a contest is finished, its board stays the one the stored rating changes were computed from.
**Promise 2.** A player who gave up gets no further solves.
**Harm.** A solve written after finish or give-up changes the final board and standings, while rating changes are already stored and never recomputed.

## Run (about 5 s, 3 s of it JVM start)

`skills/formal-mashup/run.sh [variant]` (macOS arm64). First run downloads a pinned JRE and `tla2tools.jar` into `~/.cache/lccp-tla` and checks sha256. Exit 0 = no violation, 12 = invariant violated.

| variant | guards in model | expected | states |
|---|---|---|---|
| `real` | none (the code at the sync commit) | FAILS `GaveUpNoMoreSolves` | 507 generated |
| `real-finish` | none, only promise 1 checked | FAILS `FinishedBoardFrozen` | 724 generated |
| `fixed` | status guard, active guard, ratings computed inside the finish transaction | passes | 6605 generated, 2742 distinct |
| `break-no-active-guard` | `fixed` minus the active guard | FAILS `GaveUpNoMoreSolves` | 279 generated |
| `break-no-rate-in-tx` | `fixed` minus ratings-in-finish | FAILS `FinishedBoardFrozen` | 816 generated |

`real` and `real-finish` failing is the current finding (below), not a modeling error. After the code is fixed, set the three switches in `real.cfg` and `real-finish.cfg` to match the new code and expect pass.
Tool pins: TLC from tla2tools v1.7.4 (sha256 936a2620...e050e88), Temurin JRE 21.0.13.1+2 (sha256 848feb19...f62c260). v1.7.4 was the latest stable release on 2026-11-26.

## Finding (real code breaks both promises)

Give-up: 1. `check` reads the mashup, it is active (service.rs:470). 2. `check` reads the players, the player is active (service.rs:474-478). 3. `refresh` reads Codeforces and finds a solve (service.rs:524). 4. The player presses give up: `mark_mashup_gave_up` sets active=0 (store/mashup.rs:520-528). 5. `refresh` calls `record_mashup_solves`, which inserts the solve with no status or active check (service.rs:543, store/mashup.rs:484-498). The gave-up player now has a solve.
Finish: steps 1-3 as above. 4. Tick reads the board and `rating_changes` from it (tick.rs:60-62). 5. `check` writes its solve. 6. `finish_mashup` stores the ratings and sets status finished (store/mashup.rs:533-551). The finished board differs from the one the ratings came from. A write after `finish_mashup` does the same.
Product code was not changed.

## Coverage record

Sync commit: `9b4d832` (move forward only after confirming `MashupSolves.tla` still describes the code at the new commit).
Covered: `MashupService::check`, `give_up`, `refresh` (src/mashup/service.rs:470-545); `Store::record_mashup_solves`, `mark_mashup_gave_up`, `finish_mashup`, `replace_cell` (guard comparison), `cancel_mashup` (src/store/mashup.rs:302, 407, 484-551); `MashupService::tick` finish path (src/mashup/tick.rs:58-66); `run`/`tx`/`write` atomicity (src/store/base.rs:500-535).
Each action in `MashupSolves.tla` carries its file:line in a comment.

## Bounds and assumptions

- 2 players, 2 problems, 1 contest, each player runs `check` once and may give up once, tick finishes once. The Codeforces read returns any subset of problems.
- Each store call is one atomic step (one connection thread, base.rs:500-535). Separate store calls inside one service method are separate steps.
- Not modeled: `cancel_mashup` (matches only status='lobby', store/mashup.rs:409, never an active contest), `replace_claimed` and bingo modes, `ends_at` filtering of solves, the tick's own `read_players` reads (same task, runs before the finish, tick.rs:40-56), several contests, two ticks at once, restarts.
- The `fixed` variant models a proposed fix, not existing code.

## Real bug or modeling error

Read the counterexample as steps. Open each cited file:line. If every step is a real call order the code allows (two Discord handlers and the tick run concurrently on the tokio runtime), it is a real bug: keep the property. If a step needs an order the code forbids, or the model lacks a guard the code has, fix the `.tla` and its comment, not the property. Never weaken an invariant to get a pass.

## After changing the covered code

1. Run `real`. Compare with the table. 2. If you added a guard, flip its switch in `real.cfg`/`real-finish.cfg` and expect pass. 3. If you added a new writer of `mashup_solves` or `mashups.status`, add an action and a file:line comment. 4. Re-run the break variants: both must still fail. 5. Update the sync commit.

## Break demo (done at 9b4d832)

Scratch variants `break-no-active-guard` and `break-no-rate-in-tx` start from `fixed` (passes) and remove one guard each, mirroring leaving `record_mashup_solves` without the `active = 1` check and `finish_mashup` without ratings computed in its transaction. Both fail with a counterexample. The variants stay in the repo as `.cfg` files; no product code was edited.
