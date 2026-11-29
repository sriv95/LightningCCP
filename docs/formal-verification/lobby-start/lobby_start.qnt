// Model of the lobby start lifecycle with the persisted auto start, code at 940714c (store and service at d4f630f, timer in src/cogs/mashup.rs).
// One lobby. Each store call (one transaction or one statement) is one atomic step: the store runs every call
// on one connection thread (src/store/base.rs run/tx/write). A service method that makes several store calls
// is several actions here. Codeforces reads and problem picking change no stored state, so they are folded into
// the "pick" step, which may bad (nondeterministic).
//
// Switches (true = the guard exists; the real code has all four true):
//   GuardStart   start_mashup re-checks status='lobby' (src/store/mashup.rs:452)
//   GuardPlayers start_mashup re-checks that the player set equals the one the problems were picked for (:455-460)
//   GuardClaim   claim_auto_start needs status='lobby', a pending deadline, deadline <= now, and clears the
//                deadline (UPDATE .. WHERE, :388-398)
//   TtlFromDeadline tick counts the lobby TTL from max(created_at, deadline) (src/mashup/tick.rs:36-40)
module lobby_start {
  const GuardStart: bool
  const GuardPlayers: bool
  const GuardClaim: bool
  const TtlFromDeadline: bool

  pure val Auto = Set("timer", "tick")          // callers of MashupService::auto_start (service.rs:441)
  pure val Starters = Set("timer", "tick", "host")  // callers of start_lobby (service.rs:464)

  // Clock: 0 = before the deadline, 1 = deadline reached, 2 = deadline + lobby TTL reached.
  // created_at <= deadline, so for an unscheduled lobby the TTL may pass at any clock value.
  type S = {
    status: str,                    // mashups.status: lobby | active | cancelled
    players: int,                   // version of the mashup_players set: +1 per join/leave (only equality with a snapshot matters)
    scheduled: bool,                // a deadline was ever stored (auto_start_at or auto_start_tried_at)
    pending: bool,                  // auto_start_at IS NOT NULL
    clock: int,
    starts: int,                    // successful start_mashup transactions
    claims: int,                    // successful claim_auto_start calls
    everCancelled: bool,
    badStart: bool,                 // started with a player set other than the one the problems were picked for
    cancelClock: int,               // clock at the TTL cancel, -1 = none
    cancelledByTtl: bool,
    crashLost: bool,                // a restart hit between the claim and the end of that attempt, lobby still open
    armed: bool,                    // the in-memory timer is set (lost on restart)
    pc: str -> str,                 // per starter: idle | read | pick | tx | done
    own: str -> bool,               // this auto start attempt holds the claim
    retried: str -> bool,           // the one players-changed retry was used (service.rs:446-448)
    sp: str -> int,                 // players version the starter read in `pick`
    tpc: str,                       // tick: idle | due | auto | dl | list | cancel | done
    tnow: int,                      // the tick's `now`, read once (tick.rs:24)
    tdue: bool,                     // due_auto_starts returned this lobby
    tsched: bool,                   // lobby_deadlines had this lobby
    tlobby: bool,                   // mashups_in listed it as a lobby
    tickRuns: int,
    hostCancelled: bool,
    churn: int,                     // join/leave count (bounds the model)
    restarts: int,
  }
  var s: S
  var last: (str, str)   // (action, who or outcome), trace label only

  action init = all {
    nondet sched = Set(true, false).oneOf()
    s' = {
      status: "lobby", players: 0, scheduled: sched, pending: sched, clock: 0, starts: 0, claims: 0,
      everCancelled: false, badStart: false, cancelClock: -1, cancelledByTtl: false, crashLost: false,
      armed: sched,
      pc: Starters.mapBy(a => "idle"), own: Auto.mapBy(a => false), retried: Auto.mapBy(a => false),
      sp: Starters.mapBy(a => 0),
      tpc: "idle", tnow: 0, tdue: false, tsched: false, tlobby: false, tickRuns: 0,
      hostCancelled: false, churn: 0, restarts: 0,
    },
    last' = ("Init", ""),
  }

  action go(label, who, nx) = all { s' = nx, last' = (label, who) }

  // time passes
  action tickClock = all {
    s.clock < 2,
    go("Clock", "", { ...s, clock: s.clock + 1 }),
  }

  // add_mashup_player (store/mashup.rs:322), remove_mashup_player (:368), move_mashup_player: each changes the player set
  // and needs status='lobby'. Only "the set differs from a snapshot" matters, so one version counter stands for it.
  action change = all {
    s.status == "lobby", s.churn < 2,
    go("PlayersChange", "", { ...s, players: s.players + 1, churn: s.churn + 1 }),
  }

  // host leaves: service.rs:417 -> cancel_mashup (store/mashup.rs:375), only status='lobby'
  action hostCancel = all {
    not(s.hostCancelled),
    go("HostCancel", "host",
      if (s.status == "lobby") { ...s, status: "cancelled", everCancelled: true, hostCancelled: true }
      else { ...s, hostCancelled: true }),
  }

  // ---- host manual start: service.rs:429 start -> start_lobby (:464)
  action hostBegin = all {
    s.pc.get("host") == "idle",
    go("HostBegin", "host", { ...s, pc: s.pc.set("host", "read") }),
  }

  // ---- auto start entry: claim_auto_start (store/mashup.rs:388), then service.rs:442-446
  // Caller: the timer task once its deadline passed, or the tick for ids from due_auto_starts.
  action claim(a) = all {
    s.pc.get(a) == "idle",
    (a == "timer" and s.armed and s.clock >= 1) or (a == "tick" and s.tpc == "auto"),
    val ok = if (GuardClaim) (s.status == "lobby" and s.pending and s.clock >= 1)
             else (s.status == "lobby" and s.scheduled and s.clock >= 1)
    val armed2 = if (a == "timer") false else s.armed
    val tpc2 = if (a == "tick" and not(ok)) "dl" else s.tpc
    go(if (ok) "ClaimWon" else "ClaimLost", a,
      if (ok) { ...s, claims: s.claims + 1, pending: if (GuardClaim) false else s.pending, armed: armed2,
                pc: s.pc.set(a, "read"), own: s.own.set(a, true), tpc: tpc2 }
      else { ...s, armed: armed2, tpc: tpc2 }),
  }

  // start_lobby reads the mashup: not a lobby -> match_closed (service.rs:465)
  action read(a) = all {
    s.pc.get(a) == "read",
    go("Read", a, { ...s,
      pc: s.pc.set(a, if (s.status == "lobby") "pick" else "done") }),
  }

  // start_lobby reads the players, reads Codeforces, picks problems (service.rs:466-512); may bad
  action pick(a) = all {
    s.pc.get(a) == "pick",
    nondet bad = Set(true, false).oneOf()
    go(if (bad) "PickFails" else "Pick", a,
      { ...s, sp: s.sp.set(a, s.players), pc: s.pc.set(a, if (bad) "done" else "tx") }),
  }

  // start_mashup transaction (store/mashup.rs:439-473); on false the service re-reads the status
  // (service.rs:513-517), and auto_start retries once on "players changed" (service.rs:446-448)
  action startTx(a) = all {
    s.pc.get(a) == "tx",
    val ok = (s.status == "lobby" or not(GuardStart)) and (s.players == s.sp.get(a) or not(GuardPlayers))
    val retry = (not(ok)) and s.status == "lobby" and Auto.contains(a) and not(s.retried.get(a))
    go(if (ok) "StartTx" else "StartTxRejected", a,
      if (ok) { ...s, status: "active", starts: s.starts + 1, badStart: s.badStart or s.players != s.sp.get(a),
                pc: s.pc.set(a, "done") }
      else if (retry) { ...s, pc: s.pc.set(a, "read"), retried: s.retried.set(a, true) }
      else { ...s, pc: s.pc.set(a, "done") }),
  }

  // ---- tick (src/mashup/tick.rs:22-50)
  action tickStart = all {
    s.tpc == "idle", s.tickRuns < 1,
    go("TickNow", "tick", { ...s, tpc: "due", tnow: s.clock, tickRuns: s.tickRuns + 1 }),
  }
  // due_auto_starts(now): status lobby, pending, deadline <= now (store/mashup.rs:401-410)
  action tickDue = all {
    s.tpc == "due",
    val d = s.status == "lobby" and s.pending and s.tnow >= 1
    go("TickDue", "tick", { ...s, tdue: d, tpc: if (d) "auto" else "dl" }),
  }
  // lobby_deadlines (store/mashup.rs:425): any lobby that was ever scheduled
  action tickDl = all {
    s.tpc == "dl",
    go("TickDeadlines", "tick", { ...s, tsched: s.scheduled, tpc: "list" }),
  }
  // mashups_in(["lobby","active"]) (tick.rs:34)
  action tickList = all {
    s.tpc == "list",
    go("TickList", "tick", { ...s, tlobby: s.status == "lobby", tpc: "cancel" }),
  }
  // TTL test (tick.rs:40-41) then cancel_mashup (store/mashup.rs:375)
  action tickCancel = all {
    s.tpc == "cancel",
    val expired = if (TtlFromDeadline and s.tsched) s.tnow >= 2 else true
    val doIt = s.tlobby and expired and s.status == "lobby"
    go(if (doIt) "TickTtlCancel" else "TickNoCancel", "tick",
      if (doIt) { ...s, status: "cancelled", everCancelled: true, cancelledByTtl: true, cancelClock: s.clock, tpc: "done" }
      else { ...s, tpc: "done" }),
  }
  // the tick's auto_start call finished when the tick-actor is done; then TTL pass
  action tickNext = all {
    s.tpc == "auto", s.pc.get("tick") == "done",
    go("TickAfterAuto", "tick", { ...s, pc: s.pc.set("tick", "idle"), own: s.own.set("tick", false), retried: s.retried.set("tick", false), tpc: "dl" }),
  }
  action tickAgain = all {
    s.tpc == "done",
    go("TickReset", "tick", { ...s, tpc: "idle" }),
  }
  // timer attempt finished
  action timerDone = all {
    s.pc.get("timer") == "done",
    go("TimerEnd", "timer", { ...s, pc: s.pc.set("timer", "idle"), own: s.own.set("timer", false) }),
  }
  action hostDone = all {
    s.pc.get("host") == "done",
    go("HostEnd", "host", { ...s, pc: s.pc.set("host", "spent") }),
  }

  // ---- process restart: in-memory state (timer, tick, handlers) is lost, the database stays.
  // The timer is rearmed from pending_auto_starts (store/mashup.rs:413-421).
  action restart = all {
    s.restarts < 1,
    val lost = Auto.exists(a => s.own.get(a)) and s.status == "lobby"
    go("Restart", "", { ...s, restarts: s.restarts + 1, crashLost: s.crashLost or lost,
      armed: s.pending and s.status == "lobby",
      pc: Starters.mapBy(a => if (s.pc.get(a) == "spent") "spent" else "idle"), own: Auto.mapBy(a => false),
      retried: Auto.mapBy(a => false), tpc: "idle" }),
  }

  action step = any {
    tickClock,
    change,
    hostCancel, hostBegin, hostDone, timerDone,
    all { nondet x = Starters.oneOf(); read(x) },
    all { nondet x = Starters.oneOf(); pick(x) },
    all { nondet x = Starters.oneOf(); startTx(x) },
    all { nondet x = Auto.oneOf(); claim(x) },
    tickStart, tickDue, tickDl, tickList, tickCancel, tickNext, tickAgain,
    restart,
  }

  // ---- invariants
  val NeverTwoStarts = s.starts <= 1
  val NoStartAfterCancel = not(s.everCancelled and s.starts > 0)
  val AtMostOneClaim = s.claims <= 1
  val ScheduledNotExpiredEarly = not(s.cancelledByTtl and s.scheduled) or s.cancelClock == 2
  val StartOnPickedPlayers = not(s.badStart)
  // accepted window, see SKILL.md: expected to FAIL (a crash between the claim and the start tx loses the auto start)
  val NoCrashLoss = not(s.crashLost)
}

module real { import lobby_start(GuardStart = true, GuardPlayers = true, GuardClaim = true, TtlFromDeadline = true).* }
module break_no_start_guard { import lobby_start(GuardStart = false, GuardPlayers = true, GuardClaim = true, TtlFromDeadline = true).* }
module break_no_players_guard { import lobby_start(GuardStart = true, GuardPlayers = false, GuardClaim = true, TtlFromDeadline = true).* }
module break_claim_unguarded { import lobby_start(GuardStart = true, GuardPlayers = true, GuardClaim = false, TtlFromDeadline = true).* }
module break_ttl_from_created { import lobby_start(GuardStart = true, GuardPlayers = true, GuardClaim = true, TtlFromDeadline = false).* }
