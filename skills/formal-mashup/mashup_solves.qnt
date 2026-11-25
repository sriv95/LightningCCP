// Model of mashup contest solve recording vs finish and give-up.
// Code at commit 9b4d832. Each store call is one atomic step: the store runs
// every call on one connection thread (src/store/base.rs:500-535 run/tx/write).
// Steps of the service that make several store calls are separate actions here.
// Cancel is not a writer of an active contest: cancel_mashup only matches
// status='lobby' (src/store/mashup.rs:409), so it is left out.
//
// Switches (true = the guard exists; the real code has all three false):
//   GuardStatus    record_mashup_solves also requires mashups.status='active'
//                  (real: none, src/store/mashup.rs:484-498; replace_cell has it, :302)
//   GuardActive    record_mashup_solves also requires mashup_players.active=1
//   RateInFinishTx finish_mashup computes the ratings from the board inside
//                  its own transaction (real: tick computes them from an earlier
//                  view, src/mashup/tick.rs:60-62, then calls finish_mashup)
module mashup {
  const GuardStatus: bool
  const GuardActive: bool
  const RateInFinishTx: bool

  pure val Players = Set("p1", "p2")
  pure val Problems = Set("a", "b")

  type Solve = (str, str)                      // (player, problem)
  type GaveUp = { gave: bool, at: Set[Solve] } // gave up?, the player's solves at that moment
  // Rated is the board the stored ratings came from; None until finish.
  type Rated = None | Board(Set[Solve])

  var status: str               // mashups.status: "active" | "finished"
  var active: str -> bool       // mashup_players.active per player
  var solves: Set[Solve]        // mashup_solves rows
  var pc: str -> str            // per-player check progress
  var cf: str -> Set[str]       // what check's Codeforces read returned
  var gaveUpAt: str -> GaveUp
  var tpc: str                  // tick progress for this contest
  var snap: Set[Solve]          // the board tick read to compute ratings
  var rated: Rated
  var last: str                 // name of the action just taken (trace label only)

  def mine(p) = solves.filter(s => s._1 == p)

  action init = all {
    status' = "active",
    active' = Players.mapBy(p => true),
    solves' = Set(),
    pc' = Players.mapBy(p => "idle"),
    cf' = Players.mapBy(p => Set()),
    gaveUpAt' = Players.mapBy(p => { gave: false, at: Set() }),
    tpc' = "idle",
    snap' = Set(),
    rated' = None,
    last' = "Init",
  }

  // service.rs:470-472: check reads the mashup; not active -> "not running"
  action checkStatus(p) = all {
    pc.get(p) == "idle",
    pc' = pc.set(p, if (status == "active") "s1" else "done"),
    status' = status, active' = active, solves' = solves, cf' = cf,
    gaveUpAt' = gaveUpAt, tpc' = tpc, snap' = snap, rated' = rated,
  }

  // service.rs:474-478: check reads the players; not active -> "You gave up"
  action checkPlayer(p) = all {
    pc.get(p) == "s1",
    pc' = pc.set(p, if (active.get(p)) "s2" else "done"),
    status' = status, active' = active, solves' = solves, cf' = cf,
    gaveUpAt' = gaveUpAt, tpc' = tpc, snap' = snap, rated' = rated,
  }

  // service.rs:524: refresh reads Codeforces (user_status); it may return any set
  action checkCf(p) = all {
    pc.get(p) == "s2",
    nondet r = Problems.powerset().oneOf()
    all {
      cf' = cf.set(p, r),
      pc' = pc.set(p, "s3"),
    },
    status' = status, active' = active, solves' = solves,
    gaveUpAt' = gaveUpAt, tpc' = tpc, snap' = snap, rated' = rated,
  }

  // service.rs:543 -> store/mashup.rs:484-498: one INSERT OR IGNORE transaction
  action checkWrite(p) = all {
    pc.get(p) == "s3",
    solves' = if ((not(GuardStatus) or status == "active") and (not(GuardActive) or active.get(p)))
                solves.union(cf.get(p).map(x => (p, x)))
              else solves,
    pc' = pc.set(p, "done"),
    status' = status, active' = active, cf' = cf,
    gaveUpAt' = gaveUpAt, tpc' = tpc, snap' = snap, rated' = rated,
  }

  // service.rs:491-497 -> store/mashup.rs:520-528: one guarded UPDATE
  // (active=1 and status='active')
  action giveUp(p) = all {
    active.get(p), status == "active", not(gaveUpAt.get(p).gave),
    active' = active.set(p, false),
    gaveUpAt' = gaveUpAt.set(p, { gave: true, at: mine(p) }),
    status' = status, solves' = solves, pc' = pc, cf' = cf,
    tpc' = tpc, snap' = snap, rated' = rated,
  }

  // tick.rs:58-62: contest ended; tick reads the board (view) and computes
  // rating_changes from it. Tick is one task, so it runs once per contest.
  action tickView = all {
    tpc == "idle", status == "active",
    snap' = solves,
    tpc' = "viewed",
    status' = status, active' = active, solves' = solves, pc' = pc,
    cf' = cf, gaveUpAt' = gaveUpAt, rated' = rated,
  }

  // tick.rs:63 -> store/mashup.rs:533-551: one transaction, only if still active:
  // status finished, deltas stored, every player active=0
  action tickFinish = all {
    tpc == "viewed",
    tpc' = "done",
    if (status == "active") all {
      status' = "finished",
      active' = Players.mapBy(p => false),
      rated' = Board(if (RateInFinishTx) solves else snap),
    } else all {
      status' = status, active' = active, rated' = rated,
    },
    solves' = solves, pc' = pc, cf' = cf, gaveUpAt' = gaveUpAt, snap' = snap,
  }

  // `last` only labels each step so a counterexample reads as a list of actions.
  action step = any {
    nondet p = Players.oneOf()
    any {
      all { checkStatus(p), last' = "CheckStatus" },
      all { checkPlayer(p), last' = "CheckPlayer" },
      all { checkCf(p),     last' = "CheckCf" },
      all { checkWrite(p),  last' = "CheckWrite" },
      all { giveUp(p),      last' = "GiveUp" },
    },
    all { tickView,   last' = "TickView" },
    all { tickFinish, last' = "TickFinish" },
  }

  // Promise 1: once finished, the board is the one the ratings were computed from.
  val FinishedBoardFrozen = status == "finished" implies rated == Board(solves)

  // Promise 2: a player who gave up gets no further solves.
  val GaveUpNoMoreSolves = Players.forall(p => gaveUpAt.get(p).gave implies mine(p) == gaveUpAt.get(p).at)
}

// Variants: one instance per switch setting (see SKILL.md).
module real                  { import mashup(GuardStatus = false, GuardActive = false, RateInFinishTx = false).* }
module fixed                 { import mashup(GuardStatus = true,  GuardActive = true,  RateInFinishTx = true).* }
module break_no_active_guard { import mashup(GuardStatus = true,  GuardActive = false, RateInFinishTx = true).* }
module break_no_rate_in_tx   { import mashup(GuardStatus = true,  GuardActive = true,  RateInFinishTx = false).* }
