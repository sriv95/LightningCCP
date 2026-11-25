------------------------- MODULE MashupSolves -------------------------
(* Model of mashup contest solve recording vs finish and give-up.
   Code at commit 9b4d832. Each store call is one atomic step: the store runs
   every call on one connection thread (src/store/base.rs:500-535 run/tx/write).
   Steps of the service that make several store calls are separate steps here.
   Cancel is not a writer of an active contest: cancel_mashup only matches
   status='lobby' (src/store/mashup.rs:409), so it is left out.

   Switches (TRUE = the guard exists; the real code has all three FALSE):
   GuardStatus    record_mashup_solves also requires mashups.status='active'
                  (real: none, src/store/mashup.rs:484-498; replace_cell has it, :302)
   GuardActive    record_mashup_solves also requires mashup_players.active=1
   RateInFinishTx finish_mashup computes the ratings from the board inside
                  its own transaction (real: tick computes them from an earlier
                  view, src/mashup/tick.rs:60-62, then calls finish_mashup) *)
EXTENDS FiniteSets
CONSTANTS Players, Problems, GuardStatus, GuardActive, RateInFinishTx

VARIABLES
  status,    \* mashups.status: "active" | "finished"
  active,    \* mashup_players.active per player
  solves,    \* mashup_solves rows: set of <<player, problem>>
  pc,        \* per-player check progress
  cf,        \* what check's Codeforces read returned (set of problems)
  gaveUpAt,  \* per player <<gave up?, the player's solves at that moment>>
  tpc,       \* tick progress for this contest
  snap,      \* the board tick read to compute ratings
  rated      \* the board the stored ratings were computed from, or "none"

vars == <<status, active, solves, pc, cf, gaveUpAt, tpc, snap, rated>>

Mine(p) == {s \in solves : s[1] = p}

Init == /\ status = "active"
        /\ active = [p \in Players |-> TRUE]
        /\ solves = {}
        /\ pc = [p \in Players |-> "idle"]
        /\ cf = [p \in Players |-> {}]
        /\ gaveUpAt = [p \in Players |-> <<FALSE, {}>>]
        /\ tpc = "idle"
        /\ snap = {}
        /\ rated = "none"

(* service.rs:470-472: check reads the mashup; not active -> "not running" *)
CheckStatus(p) == /\ pc[p] = "idle"
                  /\ IF status = "active" THEN pc' = [pc EXCEPT ![p] = "s1"]
                                          ELSE pc' = [pc EXCEPT ![p] = "done"]
                  /\ UNCHANGED <<status, active, solves, cf, gaveUpAt, tpc, snap, rated>>

(* service.rs:474-478: check reads the players; not active -> "You gave up" *)
CheckPlayer(p) == /\ pc[p] = "s1"
                  /\ IF active[p] THEN pc' = [pc EXCEPT ![p] = "s2"]
                                  ELSE pc' = [pc EXCEPT ![p] = "done"]
                  /\ UNCHANGED <<status, active, solves, cf, gaveUpAt, tpc, snap, rated>>

(* service.rs:524: refresh reads Codeforces (user_status); it may return any set *)
CheckCf(p) == /\ pc[p] = "s2"
              /\ \E r \in SUBSET Problems : cf' = [cf EXCEPT ![p] = r]
              /\ pc' = [pc EXCEPT ![p] = "s3"]
              /\ UNCHANGED <<status, active, solves, gaveUpAt, tpc, snap, rated>>

(* service.rs:543 -> store/mashup.rs:484-498: one INSERT OR IGNORE transaction *)
CheckWrite(p) == /\ pc[p] = "s3"
                 /\ IF (GuardStatus => status = "active") /\ (GuardActive => active[p])
                      THEN solves' = solves \cup {<<p, x>> : x \in cf[p]}
                      ELSE solves' = solves
                 /\ pc' = [pc EXCEPT ![p] = "done"]
                 /\ UNCHANGED <<status, active, cf, gaveUpAt, tpc, snap, rated>>

(* service.rs:491-497 -> store/mashup.rs:520-528: one guarded UPDATE
   (active=1 and status='active') *)
GiveUp(p) == /\ active[p] /\ status = "active" /\ ~gaveUpAt[p][1]
             /\ active' = [active EXCEPT ![p] = FALSE]
             /\ gaveUpAt' = [gaveUpAt EXCEPT ![p] = <<TRUE, Mine(p)>>]
             /\ UNCHANGED <<status, solves, pc, cf, tpc, snap, rated>>

(* tick.rs:58-62: contest ended; tick reads the board (view) and computes
   rating_changes from it. Tick is one task, so it runs once per contest. *)
TickView == /\ tpc = "idle" /\ status = "active"
            /\ snap' = solves
            /\ tpc' = "viewed"
            /\ UNCHANGED <<status, active, solves, pc, cf, gaveUpAt, rated>>

(* tick.rs:63 -> store/mashup.rs:533-551: one transaction, only if still active:
   status finished, deltas stored, every player active=0 *)
TickFinish == /\ tpc = "viewed"
              /\ tpc' = "done"
              /\ IF status = "active"
                   THEN /\ status' = "finished"
                        /\ active' = [p \in Players |-> FALSE]
                        /\ rated' = IF RateInFinishTx THEN solves ELSE snap
                   ELSE UNCHANGED <<status, active, rated>>
              /\ UNCHANGED <<solves, pc, cf, gaveUpAt, snap>>

Next == \/ \E p \in Players : CheckStatus(p) \/ CheckPlayer(p) \/ CheckCf(p)
                              \/ CheckWrite(p) \/ GiveUp(p)
        \/ TickView \/ TickFinish

Spec == Init /\ [][Next]_vars

\* Promise 1: once finished, the board is the one the ratings were computed from.
FinishedBoardFrozen == status = "finished" => solves = rated

\* Promise 2: a player who gave up gets no further solves.
GaveUpNoMoreSolves == \A p \in Players : gaveUpAt[p][1] => Mine(p) = gaveUpAt[p][2]
=======================================================================
