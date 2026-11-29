//! Parity tests for src/ui/embeds/b.rs against src/ui/embeds.py lines 463-743. VECTORS were produced by running the
//! Python builders (`mashup_embed`, `log_board_embed`, `start_message`, `give_up_message`, `final_message`,
//! `log_message`, and `MashupView.log`/`standings`) on the scenario views embedded with them (`discord.Embed.to_dict()`
//! minus the constant `type` and `flags` keys, `len(embed)`); `{"err": ...}` is where Python raised. The last tests port
//! the embed parts of tests/test_mashup.py and tests/test_bingo.py. Regenerate by rerunning the Python builders on the
//! scenario views (each entry's "view" and "by_key" are their inputs).
use std::collections::HashMap;
use std::sync::LazyLock;

use lightningccp::cf::models::Problem;
use lightningccp::store::mashup::{MashupCell, MashupPlayer, MashupRow};
use lightningccp::ui::embeds::a::EmbedData;
use lightningccp::ui::embeds::b::*;
use serde_json::{Map, Value, json};


mod common;
const FIXTURE: &str = "embeds_b_vectors.json";
static VEC: LazyLock<Value> = LazyLock::new(|| common::load(FIXTURE));

fn i(v: &Value) -> i64 {
    v.as_i64().unwrap_or_else(|| panic!("not an int: {v}"))
}
fn oi(v: &Value) -> Option<i64> {
    (!v.is_null()).then(|| i(v))
}
fn st(v: &Value) -> String {
    v.as_str().expect("string").to_string()
}

fn row_of(m: &Value) -> MashupRow {
    MashupRow {
        id: i(&m["id"]),
        guild_id: i(&m["guild_id"]),
        channel_id: i(&m["channel_id"]),
        message_id: oi(&m["message_id"]),
        host_id: i(&m["host_id"]),
        min_rating: i(&m["min_rating"]),
        max_rating: i(&m["max_rating"]),
        count: i(&m["count"]),
        duration_seconds: i(&m["duration_seconds"]),
        penalty_minutes: i(&m["penalty_minutes"]),
        status: st(&m["status"]),
        created_at: i(&m["created_at"]),
        started_at: oi(&m["started_at"]),
        ends_at: oi(&m["ends_at"]),
        teams: i(&m["teams"]),
        max_players: i(&m["max_players"]),
        rated: i(&m["rated"]),
        team_size: i(&m["team_size"]),
        tags: st(&m["tags"]),
        exclude_tags: st(&m["exclude_tags"]),
        contest_id: oi(&m["contest_id"]),
        mode: st(&m["mode"]),
        size: i(&m["size"]),
        win: st(&m["win"]),
        thread_id: oi(&m["thread_id"]),
        log_board_id: oi(&m["log_board_id"]),
        auto_start_at: None,
    }
}

fn view_of(v: &Value) -> MashupView {
    MashupView {
        mashup: row_of(&v["mashup"]),
        problems: v["problems"].as_array().unwrap().iter().map(|p| (st(&p[0]), i(&p[1]))).collect(),
        players: v["players"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| MashupPlayer {
                user_id: i(&p["user_id"]),
                handle: st(&p["handle"]),
                joined_at: i(&p["joined_at"]),
                team: oi(&p["team"]),
                delta: oi(&p["delta"]),
                active: p["active"].as_bool().unwrap(),
            })
            .collect(),
        solves: v["solves"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| (i(&u[0]), u[1].as_array().unwrap().iter().map(|s| (st(&s[0]), (i(&s[1]), i(&s[2])))).collect()))
            .collect(),
        note: v["note"].as_str().map(str::to_string),
        cells: v["cells"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| MashupCell { idx: i(&c["idx"]), key: st(&c["key"]), rating: i(&c["rating"]), cell: oi(&c["cell"]), since: i(&c["since"]) })
            .collect(),
    }
}

fn by_key_of(v: &Value) -> HashMap<String, Problem> {
    v.as_object()
        .unwrap()
        .iter()
        .map(|(k, p)| {
            (k.clone(), Problem { contest_id: i(&p["contest_id"]), index: st(&p["index"]), name: st(&p["name"]), rating: oi(&p["rating"]), tags: vec![] })
        })
        .collect()
}

/// Python `Embed.to_dict()` of our value: empty title, description and url are dropped.
fn dict(e: &EmbedData) -> Value {
    let mut m = Map::new();
    if let Some(c) = e.colour {
        m.insert("color".into(), json!(c));
    }
    for (k, v) in [("title", &e.title), ("description", &e.description), ("url", &e.url)] {
        if let Some(v) = v.as_ref().filter(|v| !v.is_empty()) {
            m.insert(k.into(), json!(v));
        }
    }
    if !e.fields.is_empty() {
        let f: Vec<Value> = e.fields.iter().map(|f| json!({"name": f.name, "value": f.value, "inline": f.inline})).collect();
        m.insert("fields".into(), json!(f));
    }
    Value::Object(m)
}

/// Python `len(embed)`: title, description, footer, author and field text, in characters.
fn embed_len(e: &EmbedData) -> usize {
    let n = |s: &Option<String>| s.as_ref().map_or(0, |s| s.chars().count());
    n(&e.title) + n(&e.description) + n(&e.footer) + n(&e.author) + e.fields.iter().map(|f| f.name.chars().count() + f.value.chars().count()).sum::<usize>()
}

fn scenarios() -> Vec<(&'static String, MashupView, HashMap<String, Problem>, &'static Value)> {
    VEC.as_object().unwrap().iter().map(|(n, s)| (n, view_of(&s["view"]), by_key_of(&s["by_key"]), &s["out"])).collect()
}

/// Compares a Python result (`{"text": ..}`, `{"embed": ..}` or `{"err": ..}`) with ours.
/// `ptr` locates `want` in the fixture; under UPDATE_VECTORS=1 it is rewritten from `got` (a Python `err` entry stays when we also fail).
fn same(name: &str, what: &str, got: anyhow::Result<Value>, ptr: &str) {
    let want = VEC.pointer(ptr).unwrap_or_else(|| panic!("no vector {ptr}"));
    if common::regen() {
        let new = match got {
            Err(_) if want.get("err").is_some() => return,
            Err(e) => json!({"err": e.to_string()}),
            Ok(v) if v.is_string() => json!({"text": v}),
            Ok(v) => v,
        };
        return common::put(FIXTURE, ptr, new);
    }
    let got = got.map(|v| v.get("embed").cloned().unwrap_or(v));
    match (got, want.get("err")) {
        (Err(_), Some(_)) => {}
        (Err(e), None) => panic!("{name} {what}: unexpected error {e}"),
        (Ok(v), Some(err)) => panic!("{name} {what}: Python raised {err}, we returned {v}"),
        (Ok(v), None) => assert_eq!(&v, want.get("text").or(want.get("embed")).expect("text or embed"), "{name} {what}"),
    }
}

fn emb(r: anyhow::Result<EmbedData>) -> anyhow::Result<Value> {
    r.map(|e| json!({"embed": dict(&e), "len": embed_len(&e)}))
}

#[test]
fn mashup_embed_matches_python() {
    let all = scenarios();
    assert!(all.len() > 40);
    for (name, view, by_key, out) in &all {
        let got = mashup_embed(view, by_key);
        if let (false, Ok(e), Some(n)) = (common::regen(), &got, out["embed"].get("len")) {
            assert_eq!(embed_len(e) as i64, i(n), "{name} len");
        }
        same(name, "embed", emb(got), &format!("/{name}/out/embed"));
    }
}

#[test]
fn thread_messages_match_python() {
    for (name, view, _, out) in &scenarios() {
        same(name, "start", Ok(json!(start_message(view))), &format!("/{name}/out/start"));
        same(name, "final", final_message(view).map(Value::from), &format!("/{name}/out/final"));
        same(name, "log_board", emb(log_board_embed(view)), &format!("/{name}/out/log_board"));
        for uid in out["give_up"].as_object().unwrap().keys() {
            same(name, "give_up", give_up_message(view, uid.parse().unwrap()).map(Value::from), &format!("/{name}/out/give_up/{uid}"));
        }
    }
}

#[test]
fn log_entries_and_solve_messages_match_python() {
    for (name, view, by_key, out) in &scenarios() {
        let log = view.log();
        if common::regen() {
            let new = log.as_ref().map(|l| l.iter().map(|e| json!([e.at, e.team, e.key, e.rating, e.user, e.wrong])).collect::<Vec<_>>());
            if let Ok(new) = new {
                common::put(FIXTURE, &format!("/{name}/out/log"), json!(new));
            }
        }
        let out = &VEC[name.as_str()]["out"];
        let Some(want) = out["log"].as_array() else {
            assert!(log.is_err(), "{name}: Python raised in log");
            continue;
        };
        let log = log.unwrap_or_else(|e| panic!("{name}: {e}"));
        let got: Vec<Value> = log.iter().map(|e| json!([e.at, e.team, e.key, e.rating, e.user, e.wrong])).collect();
        assert_eq!(&got, want, "{name} log");
        let empty = HashMap::new();
        for (k, e) in log.iter().enumerate() {
            same(name, "log_message", log_message(view, e, by_key).map(Value::from), &format!("/{name}/out/log_messages/{k}"));
            same(name, "log_message (no problems)", log_message(view, e, &empty).map(Value::from), &format!("/{name}/out/log_messages_empty/{k}"));
        }
    }
}

#[test]
fn standings_match_python() {
    for (name, view, _, out) in &scenarios() {
        let got = view.standings();
        if common::regen() {
            if let Ok(g) = &got {
                let new: Vec<Value> = g.iter().map(|r| json!([r.rank, r.user_id, r.handle, r.solved, r.total_seconds, r.lines])).collect();
                common::put(FIXTURE, &format!("/{name}/out/standings"), json!(new));
            }
            continue;
        }
        let Some(want) = out["standings"].as_array() else {
            assert!(got.is_err(), "{name}: Python raised in standings");
            continue;
        };
        let got: Vec<Value> =
            got.unwrap_or_else(|e| panic!("{name}: {e}")).iter().map(|r| json!([r.rank, r.user_id, r.handle, r.solved, r.total_seconds, r.lines])).collect();
        assert_eq!(&got, want, "{name} standings");
    }
}

// ---- ports of the embed parts of tests/test_mashup.py and tests/test_bingo.py ----

fn scenario(name: &str) -> (MashupView, HashMap<String, Problem>) {
    let s = &VEC[name];
    (view_of(&s["view"]), by_key_of(&s["by_key"]))
}

fn desc(e: &EmbedData) -> &str {
    e.description.as_deref().unwrap()
}

#[test]
fn contest_embed_lobby_active_cancelled() {
    // test_embed_lobby_active_cancelled
    let (view, by_key) = scenario("c_lobby_solo");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert!(e.title.as_deref().unwrap().starts_with("🧩 Mashup lobby · "));
    assert!(fields_of(&e)[1].1 == "800-1200" && fields_of(&e)[2].1.contains("wrong try +20 min") && fields_of(&e)[4].1.contains("<@1000>"));
    let (view, by_key) = scenario("c_active");
    let text = mashup_embed(&view, &by_key).unwrap().description.unwrap();
    assert!(text.contains("**A** [1A · Name") && text.contains("**C** [3A · Name") && text.contains("· 1200"));
    assert!(text.ends_with("- ~~<@3> · h3~~ gave up"));
    assert_eq!(mashup_embed(&scenario("c_finished").0, &by_key).unwrap().title.as_deref(), Some("🏆 Mashup · final (Rated)"));
    assert_eq!(mashup_embed(&scenario("c_cancelled_nonote").0, &by_key).unwrap().title.as_deref(), Some("Mashup cancelled"));
}

#[test]
fn team_contest_embeds() {
    // test_team_contest_embeds_and_refresh_skips_finished_teams
    let (view, by_key) = scenario("c_team_active");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(e.title.as_deref(), Some("🏁 Team mashup · live (Rated)"));
    assert!(desc(&e).contains("1 T1   2 "));
    let (view, by_key) = scenario("c_lobby_team");
    let f = mashup_embed(&view, &by_key).unwrap().fields;
    assert_eq!([&f[4].name[..], &f[4].value[..], &f[5].name[..], &f[6].name[..]], ["Team 1", "<@1000> <@3> · 1 open", "Team 3", "Team 4"]);
}

#[test]
fn bingo_embeds() {
    // test_bingo_embeds_and_rematch
    let (view, by_key) = scenario("b_lobby_classic_line");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert!(e.title.as_deref().unwrap().starts_with("🎯 Bingo lobby · "));
    assert!(fields_of(&e).contains(&("Mode", "3x3 classic · first full line wins")));
    let (view, by_key) = scenario("b_active_empty");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(e.title.as_deref(), Some("🎯 Bingo · live (Rated)"));
    assert!(e.fields.is_empty() && desc(&e).contains("**Open**\nA1 [1000B](https://codeforces.com"));
    let (view, by_key) = scenario("b_finished_classic");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(e.title.as_deref(), Some("🏆 Bingo · final (Rated)"));
    assert!(e.fields.iter().all(|f| f.name == "Solve log"));
    let (view, by_key) = scenario("b_lobby_replace_tags");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(e.fields.iter().filter(|f| f.name == "Mode" && f.value.contains("replace · ") && f.value.contains("take it over")).count(), 1);
    // test_classic_line_win_ends_the_bingo_and_rates_it: the board shows the owner
    let (view, by_key) = scenario("b_full_line_end");
    assert!(grid_of(&mashup_embed(&view, &by_key).unwrap())[1].starts_with("1  h1"));
}

#[test]
fn solve_log_names_the_team_and_the_player() {
    // test_solve_log_names_the_team_and_the_player
    let (view, by_key) = scenario("b_team_active");
    let e = mashup_embed(&view, &by_key).unwrap();
    let field = e.fields.iter().find(|f| f.name == "Solve log").unwrap();
    assert_eq!(field.value, "✅ T2 · <@3> claimed C1 [1002B](<https://codeforces.com/problemset/problem/1002/B>) · 1000 · 3 min in");
}

#[test]
fn bingo_team_board_open_list_and_standings() {
    let (view, by_key) = scenario("b_team_active");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(e.title.as_deref(), Some("🎯 Team bingo · live (Rated)"));
    assert!(desc(&e).starts_with("Host <@1000> · ends <t:9200:R>\n3x3 classic · first full line wins\n9 problems 800-1200 · 2h · 2 teams of up to 2\n\n**Board**\n```\n"));
    assert_eq!(grid_of(&e), ["   A      B      C", "1  T1     T2     T2", "2  1003B  1004B  1005B", "3  1006B  1007B  1008B"]);
    // coordinates, links outside the code blocks
    assert!(desc(&e).contains("**Open**\nA2 [1003B](https://codeforces.com/problemset/problem/1003/B) · 1100\nB2 "));
    assert!(!desc(&e).contains("A1 ["));
    assert_eq!(desc(&e).split("```").enumerate().filter(|(i, t)| i % 2 == 1 && (t.contains("](") || t.contains("<@"))).count(), 0);
    // plural-free headers
    assert_eq!(standings_of(&e), ["# Team Squares Lines", "1 T2   2       0", "2 T1   1       0"]);
    assert!(desc(&e).contains("**Teams**\n**T2**\n- <@2> · [b](https://codeforces.com/profile/b)\n"));
    assert_eq!(e.footer.as_deref(), Some("T# = team that claimed the square"));
}

fn standings_of(e: &EmbedData) -> Vec<&str> {
    desc(e).split("```\n").nth(3).unwrap().lines().take_while(|l| *l != "```").collect()
}

#[test]
fn bingo_solo_board_cuts_handles_and_final_shows_rtg_only_when_rated() {
    let (mut view, by_key) = scenario("b_finished_classic");
    view.players[0].handle = "alice_cf_the_great".into();
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(grid_of(&e)[1], "1  alice  alice  alice");
    assert_eq!(standings_of(&e)[0], "# Player     Squares Lines Rtg");
    assert!(standings_of(&e)[1].starts_with("1 alice_cf_… 3") && standings_of(&e)[1].ends_with("+20"));
    assert!(desc(&e).contains("**Players**") && !desc(&e).contains("**Open**"));
    assert_eq!(e.footer.as_deref(), Some("cells show who claimed the square · Rtg = change for each member"));
    assert!(e.title.as_deref().unwrap().ends_with("final (Rated)") && desc(&e).starts_with("Host <@1000> · ended <t:9200:f>\n"));
    view.mashup.rated = 0;
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(standings_of(&e)[0], "# Player     Squares Lines");
    assert_eq!(e.footer.as_deref(), Some("cells show who claimed the square"));
    assert!(e.title.unwrap().ends_with("final (Unrated)"));
}

#[test]
fn bingo_gave_up_is_struck_in_the_list_and_marked_in_the_grid() {
    let (view, by_key) = scenario("b_active_replace");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert!(desc(&e).contains("- ~~<@2> · h2\\_x~~ gave up"));
    assert!(standings_of(&e).contains(&"2 h2_x   gave up"));
}

#[test]
fn bingo_cap_drops_links_then_cuts_the_open_list_then_rows() {
    let (mut view, by_key) = scenario("b_full_size");
    let p = view.players[0].clone();
    view.players = (1..=50).map(|n| MashupPlayer { user_id: 100_000_000_000_000_000 + n, handle: format!("{}{n:02}", "a".repeat(22)), team: Some(n), ..p.clone() }).collect();
    view.solves.clear();
    let d = mashup_embed(&view, &by_key).unwrap().description.unwrap();
    assert!(d.chars().count() <= 4096 && !d.contains("codeforces.com/profile") && d.matches("```").count() == 4);
    assert!(d.contains("codeforces.com/problemset") || d.contains("more\n"), "open list is cut only after the links went");
    assert!(d.contains("**Open**"));
}

#[test]
fn full_size_bingo_embed_fits_discords_limit() {
    // test_a_full_size_bingo_embed_fits_discords_limit
    for name in ["b_full_size", "b_full_size_finished"] {
        let (view, by_key) = scenario(name);
        let e = mashup_embed(&view, &by_key).unwrap();
        assert!(embed_len(&e) <= 6000, "{name}");
        assert!(desc(&e).chars().count() <= 4096, "{name}");
    }
}

#[test]
fn a_player_without_a_team_is_an_error_where_python_would_use_none() {
    let (mut view, by_key) = scenario("c_active");
    view.players[0].team = None;
    assert!(mashup_embed(&view, &by_key).is_err() && view.log().is_err() && view.standings().is_err());
    // the lobby shows such a player in no team, like Python
    let (mut view, by_key) = scenario("c_lobby_team");
    view.players[0].team = None;
    assert!(mashup_embed(&view, &by_key).is_ok());
}

/// The scenario with 50 players that have 24-character handles (Codeforces' longest).
fn fifty_long_handles(name: &str) -> (MashupView, HashMap<String, Problem>) {
    let (mut view, by_key) = scenario(name);
    let p = view.players[0].clone();
    view.players = (1..=50)
        .map(|n| MashupPlayer { user_id: 100_000_000_000_000_000 + n, handle: format!("{}{n:02}", "a".repeat(22)), team: Some(n), ..p.clone() })
        .collect();
    view.solves.clear();
    (view, by_key)
}

fn plain_and_short(name: &str) {
    let (view, by_key) = fifty_long_handles(name);
    let d = mashup_embed(&view, &by_key).unwrap().description.unwrap();
    assert!(d.chars().count() <= 4096 && !d.contains("codeforces.com/profile") && d.contains(&"a".repeat(22)), "{name}");
}

#[test]
fn contest_standings_over_the_limit_fall_back_to_plain_handles() {
    plain_and_short("c_active_nosolves");
}

#[test]
fn bingo_standings_over_the_limit_fall_back_to_plain_handles() {
    plain_and_short("b_active_classic");
}

// ---- the contest grid (host-contest samples) ----

/// The sample contest: solo (five players) or teams (1 = alice + bobby, 2 = chan + dao, 3 = eve), live or finished.
fn sample(team: bool, finished: bool) -> (MashupView, HashMap<String, Problem>) {
    let mashup = json!({"id": 1, "guild_id": 1, "channel_id": 1, "message_id": 1, "host_id": 1, "min_rating": 800, "max_rating": 1400,
        "count": 4, "duration_seconds": 7200, "penalty_minutes": 10, "status": if finished { "finished" } else { "active" },
        "created_at": 0, "started_at": 1000, "ends_at": 8200, "teams": if team { 3 } else { 10 }, "max_players": 10, "rated": 1,
        "team_size": if team { 2 } else { 1 }, "tags": "dp,math", "exclude_tags": "geometry", "contest_id": null, "mode": "contest",
        "size": 3, "win": "line", "thread_id": null, "log_board_id": null});
    let who = [(1, "alice_cf", 1, 12), (2, "bobby", 1, 3), (3, "chan99", 2, -10), (4, "dao_x", 2, if team { -10 } else { -15 }), (5, "eve", 3, 30)];
    let players = who
        .iter()
        .enumerate()
        .map(|(n, (id, h, t, d))| json!({"user_id": id, "handle": h, "joined_at": n, "team": if team { *t } else { n as i64 + 1 }, "delta": if finished { json!(d) } else { json!(null) }, "active": finished.then_some(false).unwrap_or(*id != 4)}))
        .collect::<Vec<_>>();
    let at = |m: i64| 1000 + m * 60;
    let solves = json!([[1, [["1900A", at(4), 0], ["1901B", at(18), 1], ["1902C", at(47), 0]]], [2, [["1900A", at(6), 0], ["1902C", at(39), 2]]],
        [3, [["1901B", at(22), 0]]], [5, [["1900A", at(3), 0], ["1901B", at(15), 0], ["1902C", at(31), 0], ["1903D", at(88), 1]]]]);
    let problems = json!([["1900A", 800], ["1901B", 1000], ["1902C", 1200], ["1903D", 1400]]);
    let by_key = json!({"1900A": {"contest_id": 1900, "index": "A", "name": "Sum Game", "rating": 800}, "1901B": {"contest_id": 1901, "index": "B", "name": "Two Arrays", "rating": 1000},
        "1902C": {"contest_id": 1902, "index": "C", "name": "Grid Walk", "rating": 1200}, "1903D": {"contest_id": 1903, "index": "D", "name": "Tree Paint", "rating": 1400}});
    (view_of(&json!({"mashup": mashup, "problems": problems, "players": players, "solves": solves, "note": null, "cells": []})), by_key_of(&by_key))
}

fn grid_of(e: &EmbedData) -> Vec<&str> {
    desc(e).split("```\n").nth(1).unwrap().lines().collect()
}

#[test]
fn unrated_live_title() {
    let (mut view, by_key) = sample(false, false);
    view.mashup.rated = 0;
    assert_eq!(mashup_embed(&view, &by_key).unwrap().title.as_deref(), Some("🏁 Mashup · live (Unrated)"));
}

#[test]
fn solo_live_grid() {
    let (view, by_key) = sample(false, false);
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(e.title.as_deref(), Some("🏁 Mashup · live (Rated)"));
    assert!(desc(&e).starts_with("Host <@1> · ends <t:8200:R>\n4 problems 800-1400 · 2h · wrong try +10 min\ndp, math · without geometry\n\n**Problems**\n**A** [1900A · Sum Game](https://codeforces.com/problemset/problem/1900/A) · 800\n"));
    assert_eq!(grid_of(&e), ["# Player   Sol Time A  B    C    D", "1 eve      4   2:27 3* 15*  31*  88*-1", "2 alice_cf 3   1:19 4  18-1 47   .", "3 bobby    2   1:05 6  .    39-2 .", "4 chan99   1   0:22 .  22   .    .", "5 dao_x    gave up"]);
    assert!(desc(&e).contains("**Players**\n- <@5> · [eve](https://codeforces.com/profile/eve)\n"));
    assert!(desc(&e).ends_with("- ~~<@4> · dao\\_x~~ gave up"));
    assert_eq!(e.footer.as_deref(), Some("Minutes after start · * first solve · -N wrong tries (+10 min each)"));
}

#[test]
fn team_live_and_final_grid() {
    let (view, by_key) = sample(true, false);
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(e.title.as_deref(), Some("🏁 Team mashup · live (Rated)"));
    assert!(desc(&e).contains("3 teams of up to 2 · dp, math · without geometry\n"));
    assert_eq!(grid_of(&e), ["# Team Sol Time A  B    C    D", "1 T3   4   2:27 3* 15*  31*  88*-1", "2 T1   3   1:31 4  18-1 39-2 .", "3 T2   1   0:22 .  22   .    ."]);
    assert!(desc(&e).contains("**Teams**\n**T3**\n- <@5> · [eve](https://codeforces.com/profile/eve)\n**T1**\n- <@1> · [alice\\_cf](https://codeforces.com/profile/alice_cf)\n"));
    let (view, by_key) = sample(true, true);
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(e.title.as_deref(), Some("🏆 Team mashup · final (Rated)"));
    assert!(desc(&e).starts_with("Host <@1> · ended <t:8200:f>\n"));
    assert_eq!(grid_of(&e), ["# Team Sol Time Rtg A  B    C    D", "1 T3   4   2:27 +30 3* 15*  31*  88*-1", "2 T1   3   1:31 +12 4  18-1 39-2 .", "3 T2   1   0:22 -10 .  22   .    ."]);
    assert!(e.footer.unwrap().ends_with(" · Rtg = change for each member"));
    // the thread board: title and the same grid, no header
    let b = log_board_embed(&view).unwrap();
    assert_eq!(b.title.as_deref(), Some("Standings"));
    assert!(desc(&b).starts_with("```\n# Team Sol Time Rtg"));
}

#[test]
fn solo_final_grid_has_ratings_and_a_long_handle_is_cut() {
    let (mut view, by_key) = sample(false, true);
    view.players[0].handle = "alice_cf_the_great".into();
    let e = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(grid_of(&e)[0], "# Player     Sol Time Rtg A  B    C    D");
    assert_eq!(grid_of(&e)[2], "2 alice_cf_… 3   1:19 +12 4  18-1 47   .");
    assert_eq!(grid_of(&e)[5], "5 dao_x      0   0:00 -15 .  .    .    .");
    // the list keeps the full handle
    assert!(desc(&e).contains("· [alice\\_cf\\_the\\_great](https://codeforces.com/profile/alice_cf_the_great)"));
}

#[test]
fn grid_over_the_limit_drops_links_then_rows() {
    let (mut view, by_key) = sample(false, false);
    let p = view.players[0].clone();
    view.players = (1..=50).map(|n| MashupPlayer { user_id: 100_000_000_000_000_000 + n, handle: format!("{}{n:02}", "a".repeat(22)), team: Some(n), ..p.clone() }).collect();
    view.solves.clear();
    let d = mashup_embed(&view, &by_key).unwrap().description.unwrap();
    assert!(d.chars().count() <= 4096 && !d.contains("codeforces.com/profile") && d.contains(&"a".repeat(22)));
    assert!(d.matches("```").count() == 2, "code block stays closed");
    // many problems and teams: rows are cut
    view.problems = (0..10).map(|n| (format!("{}A", 1900 + n), 800)).collect();
    let d = mashup_embed(&view, &by_key).unwrap().description.unwrap();
    assert!(d.chars().count() <= 4096 && d.matches("```").count() == 2);
}

fn lobby_of(team: bool) -> EmbedData {
    let (mut view, by_key) = sample(team, false);
    view.mashup.status = "lobby".into();
    mashup_embed(&view, &by_key).unwrap()
}

fn fields_of(e: &EmbedData) -> Vec<(&str, &str)> {
    e.fields.iter().map(|f| (f.name.as_str(), f.value.as_str())).collect()
}

#[test]
fn team_and_solo_lobby() {
    let e = lobby_of(true);
    assert_eq!(e.title.as_deref(), Some("🧩 Team mashup lobby · 5/10 players (Rated)"));
    assert_eq!(desc(&e), "Host <@1> · expires <t:7200:R>");
    assert_eq!(fields_of(&e), [("Problems", "4"), ("Rating", "800-1400"), ("Length", "2h · wrong try +10 min"), ("Tags", "dp, math · without geometry"), ("Team 1", "<@1> <@2>"), ("Team 2", "<@3> <@4>"), ("Team 3", "<@5> · 1 open")]);
    assert!(e.fields.iter().all(|f| f.inline));
    assert_eq!(e.footer.as_deref(), Some("Join asks for a team number (1-3) · no joining after Start"));
    let mut view = sample(true, false).0;
    view.mashup.status = "lobby".into();
    view.players.truncate(3);
    let e = mashup_embed(&view, &sample(true, false).1).unwrap();
    assert_eq!(fields_of(&e)[5], ("Team 2", "<@3> · 1 open"));
    let e = lobby_of(false);
    assert_eq!(e.title.as_deref(), Some("🧩 Mashup lobby · 5/10 players (Rated)"));
    assert_eq!(fields_of(&e)[4..], [("Players", "<@1> <@2> <@3> <@4> <@5>")]);
    assert_eq!(e.footer.as_deref(), Some("No joining after Start"));
}

/// Unrated, finished, exclude `*special`, tags with `_`, eight problems.
fn special_sample() -> (MashupView, HashMap<String, Problem>) {
    let (mut view, by_key) = sample(false, true);
    view.mashup.rated = 0;
    view.mashup.exclude_tags = "*special".into();
    view.mashup.tags = "dp,two_pointers".into();
    for (n, l) in ["E", "F", "G", "H"].iter().enumerate() {
        view.problems.push((format!("190{}{l}", n + 4), 1500 + 100 * n as i64));
    }
    view.mashup.count = 8;
    (view, by_key)
}

#[test]
fn escaped_tags_keep_the_grid_fences_and_unrated_has_no_rtg() {
    let (mut view, by_key) = special_sample();
    let e = mashup_embed(&view, &by_key).unwrap();
    assert!(desc(&e).contains("dp, two\\_pointers · without \\*special\n"));
    assert_eq!(desc(&e).matches("```").count(), 2);
    assert!(grid_of(&e)[0].starts_with("# Player"));
    assert!(!grid_of(&e)[0].contains("Rtg"));
    assert!(!e.footer.unwrap().contains("Rtg"));
    assert_eq!(e.title.as_deref(), Some("🏆 Mashup · final (Unrated)"));
    let b = log_board_embed(&view).unwrap();
    assert!(desc(&b).starts_with("```\n# Player"));
    assert!(!b.footer.unwrap().contains("Rtg"));
    view.mashup.status = "lobby".into();
    let lobby = mashup_embed(&view, &by_key).unwrap();
    assert_eq!(lobby.title.as_deref(), Some("🧩 Mashup lobby · 5/10 players (Unrated)"));
    assert_eq!(fields_of(&lobby)[3], ("Tags", "dp, two\\_pointers · without \\*special"));
}

/// Writes the rendered samples for review: `SAMPLES_OUT=<file> SAMPLES_BINGO_OUT=<file> cargo test --test embeds_b write_samples`.
#[test]
fn write_samples() {
    let out = std::env::var("SAMPLES_OUT").unwrap_or_else(|_| "/dev/null".into());
    let mut text = String::new();
    for (label, team, finished) in [("SOLO LIVE", false, false), ("TEAM LIVE", true, false), ("TEAM FINAL", true, true)] {
        let (view, by_key) = sample(team, finished);
        for (what, e) in [("embed", mashup_embed(&view, &by_key).unwrap()), ("thread board", log_board_embed(&view).unwrap())] {
            text += &format!("===== {label} {what} =====\n[TITLE] {}\n{}\n[FOOTER] {}\n\n", e.title.unwrap(), e.description.unwrap(), e.footer.unwrap_or_default());
        }
    }
    let (view, by_key) = special_sample();
    for (what, e) in [("embed", mashup_embed(&view, &by_key).unwrap()), ("thread board", log_board_embed(&view).unwrap())] {
        text += &format!("===== SOLO FINAL UNRATED *special 8 problems {what} =====\n[TITLE] {}\n{}\n[FOOTER] {}\n\n", e.title.unwrap(), e.description.unwrap(), e.footer.unwrap_or_default());
    }
    let mut b = String::new();
    let bingo = [("BINGO TEAM LIVE", "b_team_active"), ("BINGO SOLO LIVE", "b_active_replace"), ("BINGO TEAM FINAL", "b_finished_classic")];
    for (label, name) in bingo {
        let (view, by_key) = scenario(name);
        for (what, e) in [("embed", mashup_embed(&view, &by_key).unwrap()), ("thread board", log_board_embed(&view).unwrap())] {
            b += &format!("===== {label} {what} ({name}) =====\n[TITLE] {}\n{}\n", e.title.unwrap(), e.description.unwrap());
            b += &e.fields.iter().map(|f| format!("[FIELD {}] {}\n", f.name, f.value)).collect::<String>();
            b += &format!("[FOOTER] {}\n\n", e.footer.unwrap_or_default());
        }
        for entry in view.log().unwrap() {
            b += &format!("[THREAD {label}] {}\n", log_message(&view, &entry, &by_key).unwrap());
        }
        b += "\n";
    }
    for name in ["b_lobby_classic_line", "b_lobby_replace_tags"] {
        let (view, by_key) = scenario(name);
        let e = mashup_embed(&view, &by_key).unwrap();
        let fields: String = e.fields.iter().map(|f| format!("[FIELD {}] {}\n", f.name, f.value)).collect();
        b += &format!("===== BINGO LOBBY ({name}) =====\n[TITLE] {}\n{}\n{fields}[FOOTER] {}\n\n", e.title.unwrap(), e.description.unwrap(), e.footer.unwrap());
    }
    if let Ok(path) = std::env::var("SAMPLES_BINGO_OUT") {
        std::fs::write(path, b).unwrap();
    }
    let e = lobby_of(true);
    let fields: String = e.fields.iter().map(|f| format!("[FIELD {}] {}\n", f.name, f.value)).collect();
    text += &format!("===== TEAM LOBBY =====\n[TITLE] {}\n{}\n{fields}[FOOTER] {}\n", e.title.unwrap(), e.description.unwrap(), e.footer.unwrap());
    std::fs::write(out, text).unwrap();
}

#[test]
fn single_rating_prints_one_number() {
    let (mut view, by_key) = sample(false, false);
    view.mashup.max_rating = 800;
    let e = mashup_embed(&view, &by_key).unwrap();
    assert!(desc(&e).contains("\n4 problems 800 · 2h"));
    view.mashup.status = "lobby".into();
    let e = mashup_embed(&view, &by_key).unwrap();
    assert!(fields_of(&e).contains(&("Rating", "800")));
    let (mut view, by_key) = scenario("b_lobby_classic_line");
    view.mashup.min_rating = 800;
    view.mashup.max_rating = 800;
    assert!(fields_of(&mashup_embed(&view, &by_key).unwrap()).contains(&("Rating", "800")));
}

// ---- the contest solve log line ----

fn solve_line(team: bool, key: &str, user: i64, mutate: impl Fn(&mut MashupView)) -> String {
    let (mut view, by_key) = sample(team, false);
    mutate(&mut view);
    let e = view.log().unwrap().into_iter().find(|e| e.key == key && e.user == user).unwrap();
    log_message(&view, &e, &by_key).unwrap()
}

#[test]
fn solo_first_solve_line() {
    assert_eq!(
        solve_line(false, "1900A", 5, |_| {}),
        "✅ <@5> solved **A** · [1900A](<https://codeforces.com/problemset/problem/1900/A>) · 800 · 3 min in · ⚡ first"
    );
}

#[test]
fn team_line_with_two_wrong_tries() {
    assert_eq!(
        solve_line(true, "1902C", 2, |_| {}),
        "✅ T1 · <@2> solved **C** · [1902C](<https://codeforces.com/problemset/problem/1902/C>) · 1200 · 39 min in · 2 wrong tries"
    );
    assert_eq!(
        solve_line(true, "1901B", 1, |_| {}),
        "✅ T1 · <@1> solved **B** · [1901B](<https://codeforces.com/problemset/problem/1901/B>) · 1000 · 18 min in · 1 wrong try"
    );
}

#[test]
fn wrong_and_first_together() {
    assert_eq!(
        solve_line(false, "1903D", 5, |_| {}),
        "✅ <@5> solved **D** · [1903D](<https://codeforces.com/problemset/problem/1903/D>) · 1400 · 88 min in · 1 wrong try · ⚡ first"
    );
}

#[test]
fn missing_rating_is_dropped() {
    assert_eq!(
        solve_line(false, "1900A", 5, |v| v.problems[0].1 = 0),
        "✅ <@5> solved **A** · [1900A](<https://codeforces.com/problemset/problem/1900/A>) · 3 min in · ⚡ first"
    );
}

// ---- the bingo lobby and thread ----

#[test]
fn bingo_lobby_fields_solo_and_team() {
    let (view, by_key) = scenario("b_lobby_classic_line");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert!(e.title.as_deref().unwrap().starts_with("🎯 Bingo lobby · ") && e.title.as_deref().unwrap().ends_with("(Rated)"));
    let names: Vec<&str> = e.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(&names[..5], ["Problems", "Rating", "Length", "Mode", "Tags"]);
    assert!(names[5..].iter().all(|n| *n == "Players") && e.fields.iter().all(|f| f.inline));
    assert!(desc(&e).starts_with("Host <@") && desc(&e).contains(" · expires <t:") && e.footer.as_deref() == Some("No joining after Start"));
    let (view, by_key) = scenario("b_lobby_team");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert!(e.title.as_deref().unwrap().starts_with("🎯 Team bingo lobby · "));
    assert!(e.fields[5].name.starts_with("Team "));
    assert!(e.footer.as_deref().unwrap().starts_with("Join asks for a team number (1-"));
    let (view, by_key) = scenario("b_lobby_replace_tags");
    let e = mashup_embed(&view, &by_key).unwrap();
    assert!(fields_of(&e)[3].1.contains("replace · ") && fields_of(&e)[3].1.contains("higher to take it over"));
}

fn claim_lines(name: &str) -> Vec<String> {
    let (view, by_key) = scenario(name);
    view.log().unwrap().iter().map(|e| log_message(&view, e, &by_key).unwrap()).collect()
}

#[test]
fn classic_claim_line_has_no_follow_up() {
    let lines = claim_lines("b_team_active");
    assert_eq!(lines[0], "✅ T1 · <@5> claimed A1 [1000B](<https://codeforces.com/problemset/problem/1000/B>) · 800 · 1 min in");
    assert!(lines.iter().all(|l| !l.contains("new:")));
}

#[test]
fn replace_claim_line_adds_the_new_problem() {
    let lines = claim_lines("b_active_replace");
    assert!(lines.iter().all(|l| l.starts_with("✅ <@") && l.contains(" claimed ") && l.contains(" min in")));
    assert!(lines.iter().any(|l| l.contains(" · new: [") && l.contains("](<https://codeforces.com/problemset/problem/")), "{lines:?}");
}

#[test]
fn bingo_thread_board_is_the_grid_standings_and_list() {
    let (view, _) = scenario("b_team_active");
    let e = log_board_embed(&view).unwrap();
    assert_eq!(e.title.as_deref(), Some("Board"));
    assert!(desc(&e).starts_with("```\n   A      B      C\n1  T1     T2     T2\n"));
    assert!(desc(&e).contains("**Standings**\n```\n# Team Squares Lines") && desc(&e).contains("**Teams**\n**T2**\n- <@2> · [b](https://codeforces.com/profile/b)"));
    assert_eq!(desc(&e).split("```").enumerate().filter(|(i, t)| i % 2 == 1 && (t.contains("](") || t.contains("<@"))).count(), 0);
    assert_eq!(e.footer.as_deref(), Some("T# = team that claimed the square"));
    let (view, _) = scenario("b_finished_classic");
    let e = log_board_embed(&view).unwrap();
    assert!(desc(&e).contains("Squares Lines Rtg") && e.footer.unwrap().contains("Rtg"));
}
