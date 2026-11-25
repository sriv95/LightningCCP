//! Mashup and bingo messages and embeds, ported from src/ui/embeds.py lines 463-743. Text, field order,
//! colours and limits are byte-exact; where Python raises (StopIteration, KeyError, ValueError) these
//! return `Err`, and a Python `None` in an f-string renders as "None".
use std::collections::HashMap;

use anyhow::{Result, anyhow};

use super::a::{EmbedData, GOLD, GREEN, BLURPLE, RED, esc, profile_link};
use crate::cf::models::Problem;
use crate::logic::base::{BINGO_REPLACE_STEP, MASHUP_LOBBY_TTL_SECONDS, format_hm};
use crate::logic::mashup::{BingoBoard, MashupRank, Solves, bingo_board, bingo_standings, mashup_standings, team_solves};
use crate::store::mashup::{MashupCell, MashupPlayer, MashupRow};

/// A solve for the thread log. Field order is Python's tuple order, so the derived `Ord` is its `sorted`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LogEntry {
    pub at: i64,
    pub team: i64,
    pub key: String,
    pub rating: i64,
    /// the player who solved it
    pub user: i64,
    /// wrong attempts before the solve
    pub wrong: i64,
}

/// Python `MashupView`. Its derived values are methods and fail where Python raises; a player without a
/// team is an error there too (Python would treat `None` as a team).
#[derive(Debug, Clone)]
pub struct MashupView {
    pub mashup: MashupRow,
    /// (problem key, rating), easy to hard; empty in the lobby
    pub problems: Vec<(String, i64)>,
    pub players: Vec<MashupPlayer>,
    /// user -> problem -> (solve time, wrong), in insertion order
    pub solves: Solves,
    pub note: Option<String>,
    /// bingo only: every problem on the board
    pub cells: Vec<MashupCell>,
}

fn solves_of(solves: &Solves, id: i64) -> &[(String, (i64, i64))] {
    solves.iter().find(|(u, _)| *u == id).map_or(&[], |(_, v)| v)
}

fn overflow() -> anyhow::Error {
    anyhow!("integer overflow")
}

/// Python `{x}` of an Optional int.
fn opt(v: Option<i64>) -> String {
    v.map_or_else(|| "None".into(), |v| v.to_string())
}

fn team_of(p: &MashupPlayer) -> Result<i64> {
    p.team.ok_or_else(|| anyhow!("player {} has no team", p.user_id))
}

impl MashupView {
    pub fn team_solves(&self) -> Result<Solves> {
        let members = self.players.iter().map(|p| Ok((p.user_id, team_of(p)?))).collect::<Result<Vec<_>>>()?;
        Ok(team_solves(&members, &self.solves))
    }

    pub fn board(&self) -> Result<BingoBoard> {
        let m = &self.mashup;
        let cells = self
            .cells
            .iter()
            .map(|c| Ok((c.key.clone(), c.rating, c.cell.ok_or_else(|| anyhow!("cell {} has no board cell", c.key))?)))
            .collect::<Result<Vec<_>>>()?;
        bingo_board(usize::try_from(m.size)?, &m.mode, &m.win, &cells, &self.team_solves()?)
    }

    /// The solves that count, oldest first: a contest team's solve of each problem, or a bingo claim.
    pub fn log(&self) -> Result<Vec<LogEntry>> {
        let mut rating: HashMap<&str, i64> = self.cells.iter().map(|c| (c.key.as_str(), c.rating)).collect();
        rating.extend(self.problems.iter().map(|(k, r)| (k.as_str(), *r)));
        let team_solves = self.team_solves()?;
        let mut found: Vec<(i64, String, (i64, i64))> = Vec::new();
        if self.mashup.mode != "contest" {
            for (key, (team, _)) in self.board()?.claims {
                let at = solves_of(&team_solves, team).iter().find(|(k, _)| *k == key).ok_or_else(|| anyhow!("KeyError {key}"))?.1;
                found.push((team, key, at));
            }
        } else {
            for (team, mine) in &team_solves {
                found.extend(mine.iter().map(|(k, f)| (*team, k.clone(), *f)));
            }
        }
        let mut out = Vec::new();
        for (team, key, at) in found {
            let user = self
                .players
                .iter()
                .find(|p| p.team == Some(team) && solves_of(&self.solves, p.user_id).iter().any(|(k, f)| *k == key && *f == at))
                .ok_or_else(|| anyhow!("no player of team {team} solved {key}"))?
                .user_id;
            let rating = *rating.get(key.as_str()).ok_or_else(|| anyhow!("KeyError {key}"))?;
            out.push(LogEntry { at: at.0, team, key, rating, user, wrong: at.1 });
        }
        out.sort();
        Ok(out)
    }

    /// The teams (`MashupRank::user_id` is the team number; a team of one shows its player's handle).
    pub fn standings(&self) -> Result<Vec<MashupRank>> {
        let mut joined: Vec<(i64, (i64, &str))> = Vec::new();
        for p in &self.players {
            let team = team_of(p)?;
            match joined.iter_mut().find(|(t, _)| *t == team) {
                Some((_, cur)) => {
                    if p.joined_at < cur.0 {
                        *cur = (p.joined_at, &p.handle);
                    }
                }
                None => joined.push((team, (p.joined_at, &p.handle))),
            }
        }
        let m = &self.mashup;
        let solo = m.team_size == 1;
        let teams: Vec<(i64, String, i64)> =
            joined.into_iter().map(|(t, (at, h))| (t, if solo { h.to_string() } else { format!("Team {t}") }, at)).collect();
        let started = m.started_at.unwrap_or(0);
        if m.mode != "contest" {
            return bingo_standings(&teams, &self.board()?, started);
        }
        mashup_standings(&teams, &self.team_solves()?, started, m.penalty_minutes)
    }
}

/// The match rating change of a standings row (a player, or a team in a team contest).
fn mashup_change(view: &MashupView, rank: &MashupRank) -> Option<i64> {
    view.players.iter().find(|p| p.team == Some(rank.user_id)).and_then(|p| p.delta)
}

fn setup(view: &MashupView) -> String {
    let m = &view.mashup;
    let mut head = if m.mode != "contest" {
        let win = if m.win == "line" { "the first full line wins" } else { "most lines at the end wins" };
        let mut h = format!("{0}x{0} {1} bingo, {win}", m.size, m.mode);
        if m.mode == "replace" {
            h += &format!(", a claimed square gets a problem {BINGO_REPLACE_STEP} higher to take it over");
        }
        h + &format!(", problems rated {}, {} long", rating_range(m), format_hm(m.duration_seconds))
    } else {
        let penalty =
            if m.penalty_minutes != 0 { format!("{} min per wrong attempt", m.penalty_minutes) } else { "no penalty".into() };
        format!(
            "{} problems rated {}, {} long, {penalty}",
            m.count,
            rating_range(m),
            format_hm(m.duration_seconds)
        )
    };
    if m.team_size != 1 {
        head += &format!(", {} teams", m.teams);
    }
    if m.team_size > 1 {
        head += &format!(" of up to {}", m.team_size);
    }
    if let Some(c) = m.contest_id.filter(|c| *c != 0) {
        head += &format!(", virtual contest {c}");
    }
    if !m.tags.is_empty() {
        head += &format!(", tags {}", esc(&m.tags.replace(',', ", ")));
    }
    if !m.exclude_tags.is_empty() {
        head += &format!(", without {}", esc(&m.exclude_tags.replace(',', ", ")));
    }
    if m.rated == 0 {
        head += ", unrated";
    }
    head
}

fn log_who(view: &MashupView, team: i64, user: i64) -> String {
    if view.mashup.team_size == 1 { format!("<@{user}>") } else { format!("Team {team} (<@{user}>)") }
}

fn kind(m: &MashupRow) -> &'static str {
    if m.mode != "contest" { "bingo" } else { "contest" }
}

/// The thread post that tells every player the contest began.
pub fn start_message(view: &MashupView) -> String {
    let m = &view.mashup;
    let who = view.players.iter().map(|p| format!("<@{}>", p.user_id)).collect::<Vec<_>>().join(" ");
    format!(
        "{who}\nThe {} has started and ends <t:{}:R>. Solve the problems on Codeforces; the bot reads your submissions, and Check reads you at once.",
        kind(m),
        opt(m.ends_at)
    )
}

pub fn give_up_message(view: &MashupView, user: i64) -> Result<String> {
    let p = view.players.iter().find(|p| p.user_id == user).ok_or_else(|| anyhow!("no player {user}"))?;
    Ok(format!("{} gave up.", log_who(view, team_of(p)?, user)))
}

/// The clock time of a solve and how long after the start it came.
fn stamp(view: &MashupView, at: i64) -> Result<String> {
    let base = view.mashup.started_at.filter(|s| *s != 0).unwrap_or(at);
    let minutes = at.checked_sub(base).ok_or_else(overflow)?.max(0) / 60;
    let elapsed = if minutes < 60 { format!("{minutes}m") } else { format!("{}h{:02}m", minutes / 60, minutes % 60) };
    Ok(format!("<t:{at}:T> (+{elapsed})"))
}

fn link(key: &str, by_key: &HashMap<String, Problem>) -> String {
    by_key.get(key).map_or_else(|| key.to_string(), |p| format!("[{key}](<{}>)", p.url()))
}

fn letter(i: usize) -> Result<char> {
    u32::try_from(i).ok().and_then(|i| char::from_u32(65 + i)).ok_or_else(|| anyhow!("chr() arg not in range"))
}

fn letters(view: &MashupView) -> Result<HashMap<&str, char>> {
    view.problems.iter().enumerate().map(|(i, (k, _))| Ok((k.as_str(), letter(i)?))).collect()
}

/// One solve for the thread log; a replace bingo adds the cell's new problem.
pub fn log_message(view: &MashupView, entry: &LogEntry, by_key: &HashMap<String, Problem>) -> Result<String> {
    let m = &view.mashup;
    let name = link(&entry.key, by_key);
    let who = log_who(view, entry.team, entry.user);
    if m.mode == "contest" {
        let i = view.problems.iter().position(|(k, _)| *k == entry.key).ok_or_else(|| anyhow!("{} is not in list", entry.key))?;
        let base = m.started_at.filter(|s| *s != 0).unwrap_or(entry.at);
        let minutes = entry.at.checked_sub(base).ok_or_else(overflow)?.max(0) / 60;
        let who = if m.team_size == 1 { format!("<@{}>", entry.user) } else { format!("T{} \u{b7} <@{}>", entry.team, entry.user) };
        let mut text = format!("\u{2705} {who} solved **{}** \u{b7} {name}", letter(i)?);
        if entry.rating != 0 {
            text += &format!(" \u{b7} {}", entry.rating);
        }
        text += &format!(" \u{b7} {minutes} min in");
        if entry.wrong != 0 {
            text += &format!(" \u{b7} {} wrong {}", entry.wrong, if entry.wrong > 1 { "tries" } else { "try" });
        }
        // the log is oldest first, so the first entry of a problem is its first solve
        let log = view.log()?;
        let first = log.iter().find(|e| e.key == entry.key).ok_or_else(|| anyhow!("StopIteration"))?;
        return Ok(text + if first == entry { " \u{b7} \u{26a1} first" } else { "" });
    }
    let who = log_who(view, entry.team, entry.user);
    let when = stamp(view, entry.at)?;
    let mut text = format!("{when} {who} claimed {name} ({})", entry.rating);
    let cell = view.cells.iter().find(|c| c.key == entry.key).ok_or_else(|| anyhow!("StopIteration"))?;
    if let Some(new) = view.cells.iter().find(|c| c.cell == cell.cell && c.idx > cell.idx) {
        text += &format!(". New problem there: {} ({})", link(&new.key, by_key), new.rating);
    }
    Ok(text)
}

/// The newest claims, newest first, that fit a field: when, problem, team and who solved.
#[allow(dead_code)] // the thread restyle (stage 2) replaces it
fn bingo_log(view: &MashupView) -> Result<String> {
    let mut out: Vec<String> = Vec::new();
    let mut size = 0usize;
    for e in view.log()?.iter().rev() {
        let line = format!("{} {} ({}) - {}", stamp(view, e.at)?, e.key, e.rating, log_who(view, e.team, e.user));
        let n = line.chars().count();
        if out.len() == 12 || size + n + 1 > 1000 {
            break;
        }
        out.push(line);
        size += n + 1;
    }
    Ok(out.join("\n"))
}

/// Python `str.rstrip()` strips these (`\x1c`-`\x1f` are whitespace there, not in Rust's `char::is_whitespace`).
fn rstrip(s: &str) -> &str {
    s.trim_end_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c))
}

/// Python `seq[r*size:(r+1)*size]` of a row, clamped like a slice.
fn row_of<T>(seq: &[T], r: i64, size: i64) -> &[T] {
    let at = |i: i64| usize::try_from(i.saturating_mul(size)).unwrap_or(0).min(seq.len());
    &seq[at(r)..at(r + 1)]
}

/// The board as text: a classic claimed square shows [team] instead of its problem; a replace one shows
/// its problem and the holder.
fn bingo_grid(view: &MashupView) -> Result<String> {
    let m = &view.mashup;
    let shown: Vec<String> = view
        .board()?
        .squares
        .iter()
        .map(|(key, _, team)| match (m.mode == "replace", team) {
            (true, Some(t)) => format!("{key}[{t}]"),
            (false, Some(t)) => format!("[{t}]"),
            _ => key.clone(),
        })
        .collect();
    let width = shown.iter().map(|t| t.chars().count()).max().ok_or_else(|| anyhow!("max() arg is an empty sequence"))?;
    let rows: Vec<String> = (0..m.size)
        .map(|r| {
            let cells: Vec<String> =
                row_of(&shown, r, m.size).iter().map(|t| format!("{t}{}", " ".repeat(width - t.chars().count()))).collect();
            rstrip(&cells.join("  ")).to_string()
        })
        .collect();
    Ok(rows.join("\n"))
}

/// The current board (a bingo's grid, a contest's standings) for the newest message of the solve log thread.
pub fn log_board_embed(view: &MashupView) -> Result<EmbedData> {
    let text = if view.mashup.mode == "contest" {
        let text = contest_description(view, &[])?;
        let text = text.strip_prefix("**Standings**\n").unwrap_or(&text).to_string(); // the title says it
        let finished = view.mashup.status == "finished";
        return Ok(EmbedData::new("Standings", Some(GOLD)).description(text).footer(legend(finished && view.mashup.rated != 0)));
    } else {
        let mut text = format!("```\n{}\n```", bingo_grid(view)?);
        if view.mashup.status == "finished" {
            text += &format!("\n{}", bingo_standings_lines(view, false)?.join("\n"));
        }
        text
    };
    Ok(EmbedData { description: Some(text), colour: Some(GOLD), ..EmbedData::default() })
}

/// The closing line of the solve log thread.
pub fn final_message(view: &MashupView) -> Result<String> {
    let m = &view.mashup;
    let kind = kind(m);
    if m.status == "cancelled" {
        return Ok(format!("This {kind} was cancelled."));
    }
    if view.log()?.is_empty() {
        return Ok(format!("The {kind} is over. Nobody solved anything."));
    }
    let standings = view.standings()?;
    let names = standings
        .iter()
        .filter(|r| r.rank == 1)
        .map(|r| {
            if m.team_size != 1 {
                return Ok(format!("Team {}", r.user_id));
            }
            let p = view.players.iter().find(|p| p.team == Some(r.user_id)).ok_or_else(|| anyhow!("StopIteration"))?;
            Ok(format!("<@{}>", p.user_id))
        })
        .collect::<Result<Vec<_>>>()?;
    let verdict = if names.len() == 1 { format!("Winner: {}.", names[0]) } else { format!("Tied for first: {}.", names.join(", ")) };
    let rated = if m.rated != 0 && standings.len() > 1 { " Ratings changed." } else { "" };
    Ok(format!("The {kind} is over. {verdict}{rated}"))
}

/// Discord's limit on an embed description, in characters.
const DESCRIPTION_MAX: usize = 4096;

/// A handle as a profile link, or as plain text when `linked` is false.
fn handle_of(handle: &str, linked: bool) -> String {
    if linked { profile_link(handle) } else { esc(handle) }
}

/// An unpaged description built with linked handles; built again with plain ones if it goes over Discord's limit.
fn fit(build: impl Fn(bool) -> Result<String>) -> Result<String> {
    let text = build(true)?;
    if text.chars().count() > DESCRIPTION_MAX { build(false) } else { Ok(text) }
}

/// A standings row's name: the handle, plus the team's members in a team contest.
fn who_of(view: &MashupView, r: &MashupRank, linked: bool) -> String {
    if view.mashup.team_size == 1 {
        return handle_of(&r.handle, linked);
    }
    let members = view.players.iter().filter(|p| p.team == Some(r.user_id)).map(|p| format!("<@{}>", p.user_id)).collect::<Vec<_>>();
    format!("{} ({})", esc(&r.handle), members.join(", "))
}

/// " (gave up)" for a solo player of a running contest who left.
fn gave_up(view: &MashupView, r: &MashupRank) -> Result<&'static str> {
    let m = &view.mashup;
    if m.status == "active" && m.team_size == 1 {
        let p = view.players.iter().find(|p| p.team == Some(r.user_id)).ok_or_else(|| anyhow!("StopIteration"))?;
        if !p.active {
            return Ok(" (gave up)");
        }
    }
    Ok("")
}

fn bingo_standings_lines(view: &MashupView, linked: bool) -> Result<Vec<String>> {
    let mut lines = Vec::new();
    for r in view.standings()? {
        let mut line = format!("{}\\. [{}] {} - {} squares, {} lines", r.rank, r.user_id, who_of(view, &r, linked), r.solved, r.lines);
        line += gave_up(view, &r)?;
        if view.mashup.status == "finished"
            && let Some(change) = mashup_change(view, &r)
        {
            line += &format!(", rating {change:+}");
        }
        lines.push(line);
    }
    Ok(lines)
}

#[allow(dead_code)]
fn ends_line(m: &MashupRow) -> String {
    if m.status == "finished" { format!("Ended <t:{}:f>", opt(m.ends_at)) } else { format!("Ends <t:{}:R>", opt(m.ends_at)) }
}

/// A board square's column letter and row number: "C2".
fn coord(cell: usize, size: usize) -> Result<String> {
    Ok(format!("{}{}", letter(cell % size)?, cell / size + 1))
}

/// The board grid: column letters over the squares, a claimed square shows its team (`T1`) or, solo, the
/// first 5 characters of the player's handle; an open one shows its problem.
fn board_grid(view: &MashupView) -> Result<String> {
    let m = &view.mashup;
    let size = usize::try_from(m.size)?;
    let squares = view.board()?.squares;
    let holder = |t: i64| {
        if m.team_size != 1 {
            return format!("T{t}");
        }
        view.players.iter().find(|p| p.team == Some(t)).map_or_else(|| format!("T{t}"), |p| p.handle.chars().take(5).collect())
    };
    let mut table = vec![std::iter::once(String::new()).chain((0..size).map(|c| letter(c).map(String::from)).collect::<Result<Vec<_>>>()?).collect::<Vec<_>>()];
    for r in 0..m.size {
        table.push(std::iter::once((r + 1).to_string()).chain(row_of(&squares, r, m.size).iter().map(|(key, _, team)| team.map_or_else(|| key.clone(), holder))).collect());
    }
    Ok(grid_text(&table, "  "))
}

/// The standings grid and the members: `#`, `Player` or `Team`, `Squares`, `Lines`, and `Rtg` when final and rated.
fn bingo_standings_block(view: &MashupView, linked: bool, rows: usize) -> Result<String> {
    let m = &view.mashup;
    let solo = m.team_size == 1;
    let all = view.standings()?;
    let ranks = &all[..rows.min(all.len())];
    let rtg = m.status == "finished" && m.rated != 0;
    let mut head: Vec<String> = ["#", if solo { "Player" } else { "Team" }, "Squares", "Lines"].map(String::from).into();
    if rtg {
        head.push("Rtg".into());
    }
    let mut table = vec![head];
    for r in ranks {
        let mut row = vec![r.rank.to_string(), table_name(solo, r)];
        if gave_up(view, r)? != "" {
            row.push("gave up".into());
        } else {
            row.extend([r.solved.to_string(), r.lines.to_string()]);
            if rtg {
                row.push(mashup_change(view, r).map_or("-".into(), |c| format!("{c:+}")));
            }
        }
        table.push(row);
    }
    let mut out = vec!["**Standings**".to_string(), format!("```\n{}\n```", grid_text(&table, " "))];
    out.extend(roster(view, ranks, linked));
    Ok(out.join("\n"))
}

/// The claim of a bingo square as one line: `✅ T1 · <@id> claimed C1 [1902C](<url>) · 1000 · 14 min in`.
fn claim_line(view: &MashupView, e: &LogEntry, by_key: &HashMap<String, Problem>) -> Result<String> {
    let m = &view.mashup;
    let cell = view.cells.iter().find(|c| c.key == e.key).and_then(|c| c.cell).ok_or_else(|| anyhow!("no cell for {}", e.key))?;
    let base = m.started_at.filter(|s| *s != 0).unwrap_or(e.at);
    let minutes = e.at.checked_sub(base).ok_or_else(overflow)?.max(0) / 60;
    let who = if m.team_size == 1 { format!("<@{}>", e.user) } else { format!("T{} · <@{}>", e.team, e.user) };
    Ok(format!("✅ {who} claimed {} {} · {} · {minutes} min in", coord(usize::try_from(cell)?, usize::try_from(m.size)?)?, link(&e.key, by_key), e.rating))
}

/// The bingo message: header, board, the open problems by coordinate (live only) and the standings. Within
/// Discord's limit: drop the profile links first, then cut the open list, then the standings rows.
fn bingo_description(view: &MashupView, by_key: &HashMap<String, Problem>) -> Result<String> {
    let m = &view.mashup;
    let finished = m.status == "finished";
    let size = usize::try_from(m.size)?;
    let ends = if finished { format!("ended <t:{}:f>", opt(m.ends_at)) } else { format!("ends <t:{}:R>", opt(m.ends_at)) };
    let win = if m.win == "line" { "first full line wins" } else { "most lines at the end wins" };
    let replace = if m.mode == "replace" { format!(" · a claimed square gets a problem {BINGO_REPLACE_STEP} higher to take it over") } else { String::new() };
    let mut length = vec![format!("{} problems {}", m.count, rating_range(m)), hours_of(m)];
    length.extend(teams_label(m));
    let mut head = vec![format!("Host <@{}> · {ends}", m.host_id), format!("{0}x{0} {1} · {win}{replace}", m.size, m.mode), length.join(" · ")];
    let filters = filters_of(m);
    if !filters.is_empty() {
        head.push(filters.join(" · "));
    }
    head.extend(["".into(), "**Board**".into(), format!("```\n{}\n```", board_grid(view)?)]);
    let open: Vec<String> = if finished {
        Vec::new()
    } else {
        view.board()?
            .squares
            .iter()
            .enumerate()
            .filter(|(_, (_, _, team))| team.is_none() || m.mode == "replace")
            .map(|(i, (key, rating, _))| {
                let name = by_key.get(key).map_or_else(|| key.clone(), |p| format!("[{key}]({})", p.url()));
                Ok(format!("{} {name} · {rating}", coord(i, size)?))
            })
            .collect::<Result<_>>()?
    };
    let build = |linked, shown: usize, rows| {
        let mut text = head.clone();
        if !open.is_empty() {
            text.push("**Open**".into());
            text.extend(open.iter().take(shown).cloned());
            if shown < open.len() {
                text.push(format!("… {} more", open.len() - shown));
            }
        }
        text.push("".into());
        text.push(bingo_standings_block(view, linked, rows)?);
        Ok::<_, anyhow::Error>(text.join("\n"))
    };
    let fits = |t: &String| t.chars().count() <= DESCRIPTION_MAX;
    for linked in [true, false] {
        let text = build(linked, open.len(), usize::MAX)?;
        if fits(&text) {
            return Ok(text);
        }
    }
    for shown in (0..open.len()).rev() {
        let text = build(false, shown, usize::MAX)?;
        if fits(&text) {
            return Ok(text);
        }
    }
    for rows in (0..view.standings()?.len()).rev() {
        let text = build(false, 0, rows)?;
        if fits(&text) {
            return Ok(text);
        }
    }
    build(false, 0, 0)
}

/// The bingo message: title, board, open problems, standings, newest claim, footer.
fn bingo_embed(view: &MashupView, by_key: &HashMap<String, Problem>) -> Result<EmbedData> {
    let m = &view.mashup;
    let finished = m.status == "finished";
    let title = format!(
        "{} {} · {} ({})",
        if finished { "🏆" } else { "🎯" },
        if m.team_size != 1 { "Team bingo" } else { "Bingo" },
        if finished { "final" } else { "live" },
        rated_label(m)
    );
    let rtg = if finished && m.rated != 0 { " · Rtg = change for each member" } else { "" };
    let footer = format!("{}{rtg}", if m.team_size != 1 { "T# = team that claimed the square" } else { "cells show who claimed the square" });
    let mut embed = EmbedData::new(title, Some(if finished { GREEN } else { GOLD })).description(bingo_description(view, by_key)?).footer(footer);
    if let Some(last) = view.log()?.last() {
        embed = embed.field("Solve log", claim_line(view, last, by_key)?, false);
    }
    Ok(embed)
}

/// The legend under the contest standings.
fn legend(rtg: bool) -> String {
    let rtg = if rtg { " · Rtg = change for each member" } else { "" };
    format!("Minutes after start · * first solve · -N wrong tries (+10 min each){rtg}")
}

/// A grid cell: minutes after the start, `*` for the first solve, `-N` wrong tries, `.` unsolved.
fn cell(r: &MashupRank, key: &str, first: Option<&i64>) -> String {
    let Some(t) = r.times.get(key) else { return ".".into() };
    let star = if first == Some(t) { "*" } else { "" };
    let wrong = r.wrong.get(key).copied().filter(|w| *w != 0).map_or(String::new(), |w| format!("-{w}"));
    format!("{}{star}{wrong}", t.div_euclid(60))
}

/// The first `rows` standings as an aligned code block, then the members under a bold heading.
fn standings_block(view: &MashupView, letters: &HashMap<&str, char>, linked: bool, rows: usize) -> Result<String> {
    let m = &view.mashup;
    let (solo, finished) = (m.team_size == 1, m.status == "finished");
    let all = view.standings()?;
    // the first solve of a problem is the earliest time over all teams, shown or not
    let firsts: HashMap<&str, i64> =
        view.problems.iter().filter_map(|(k, _)| all.iter().filter_map(|r| r.times.get(k).copied()).min().map(|t| (k.as_str(), t))).collect();
    let ranks = &all[..rows.min(all.len())];
    let mut head: Vec<String> = ["#", if solo { "Player" } else { "Team" }, "Sol", "Time"].map(String::from).into();
    let rtg = finished && m.rated != 0;
    if rtg {
        head.push("Rtg".into());
    }
    head.extend(view.problems.iter().map(|(k, _)| letters[k.as_str()].to_string()));
    let mut table = vec![head];
    for r in ranks {
        let mut row = vec![r.rank.to_string(), table_name(solo, r)];
        if gave_up(view, r)? != "" {
            row.push("gave up".into());
        } else {
            row.extend([r.solved.to_string(), format_hm(r.total_seconds)]);
            if rtg {
                row.push(mashup_change(view, r).map_or("-".into(), |c| format!("{c:+}")));
            }
            for (k, _) in &view.problems {
                row.push(cell(r, k, firsts.get(k.as_str())));
            }
        }
        table.push(row);
    }
    let mut out = vec!["**Standings**".to_string(), format!("```\n{}\n```", grid_text(&table, " "))];
    out.extend(roster(view, ranks, linked));
    Ok(out.join("\n"))
}

/// A standings row's name in the grid: `T<n>` for a team, else the handle cut to 10 characters.
fn table_name(solo: bool, r: &MashupRank) -> String {
    if !solo {
        format!("T{}", r.user_id)
    } else if r.handle.chars().count() > 10 {
        format!("{}…", r.handle.chars().take(9).collect::<String>())
    } else {
        r.handle.clone()
    }
}

/// A table as aligned text, columns joined by `sep`; a "gave up" cell does not widen its column.
fn grid_text(table: &[Vec<String>], sep: &str) -> String {
    let width: Vec<usize> =
        (0..table[0].len()).map(|c| table.iter().filter_map(|row| row.get(c)).filter(|t| *t != "gave up").map(|t| t.chars().count()).max().unwrap_or(0)).collect();
    let grid: Vec<String> = table
        .iter()
        .map(|row| rstrip(&row.iter().zip(&width).map(|(t, w)| format!("{t}{}", " ".repeat(w.saturating_sub(t.chars().count())))).collect::<Vec<_>>().join(sep)).to_string())
        .collect();
    grid.join("\n")
}

/// The members under a bold `Players` / `Teams` heading, a player who left a live contest struck.
fn roster(view: &MashupView, ranks: &[MashupRank], linked: bool) -> Vec<String> {
    let m = &view.mashup;
    let solo = m.team_size == 1;
    let mut out = vec![format!("**{}**", if solo { "Players" } else { "Teams" })];
    for r in ranks {
        if !solo {
            out.push(format!("**T{}**", r.user_id));
        }
        for p in view.players.iter().filter(|p| p.team == Some(r.user_id)) {
            let left = m.status == "active" && !p.active;
            out.push(if left {
                format!("- ~~<@{}> · {}~~ gave up", p.user_id, esc(&p.handle))
            } else {
                format!("- <@{}> · {}", p.user_id, handle_of(&p.handle, linked))
            });
        }
    }
    out
}

/// `head` lines plus the standings block, within Discord's limit: drop the profile links first, then rows.
fn contest_description(view: &MashupView, head: &[String]) -> Result<String> {
    let letters = letters(view)?;
    let build = |linked, rows| Ok::<_, anyhow::Error>(head.iter().cloned().chain([standings_block(view, &letters, linked, rows)?]).collect::<Vec<_>>().join("\n"));
    let fits = |t: &String| t.chars().count() <= DESCRIPTION_MAX;
    for linked in [true, false] {
        let text = build(linked, usize::MAX)?;
        if fits(&text) {
            return Ok(text);
        }
    }
    for rows in (0..view.standings()?.len()).rev() {
        let text = build(false, rows)?;
        if fits(&text) {
            return Ok(text);
        }
    }
    build(false, 0)
}

fn penalty_of(m: &MashupRow) -> String {
    if m.penalty_minutes != 0 { format!("wrong try +{} min", m.penalty_minutes) } else { "no penalty".into() }
}

fn hours_of(m: &MashupRow) -> String {
    if m.duration_seconds < 3600 {
        return format!("{}m", m.duration_seconds / 60);
    }
    format!("{}h{}", m.duration_seconds / 3600, if m.duration_seconds % 3600 >= 60 { format!(" {}m", m.duration_seconds % 3600 / 60) } else { String::new() })
}

/// Virtual contest, tags, excluded tags, in header order.
fn filters_of(m: &MashupRow) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(c) = m.contest_id.filter(|c| *c != 0) {
        v.push(format!("virtual contest {c}"));
    }
    if !m.tags.is_empty() {
        v.push(esc(&m.tags.replace(',', ", ")));
    }
    if !m.exclude_tags.is_empty() {
        v.push(format!("without {}", esc(&m.exclude_tags.replace(',', ", "))));
    }
    v
}

/// "3 teams of up to 2" in a team contest.
fn teams_label(m: &MashupRow) -> Option<String> {
    (m.team_size != 1).then(|| format!("{} teams{}", m.teams, if m.team_size > 1 { format!(" of up to {}", m.team_size) } else { String::new() }))
}

fn rated_label(m: &MashupRow) -> &'static str {
    if m.rated == 0 { "Unrated" } else { "Rated" }
}

/// "800" when min == max, else "800-900".
fn rating_range(m: &MashupRow) -> String {
    if m.min_rating == m.max_rating { m.min_rating.to_string() } else { format!("{}-{}", m.min_rating, m.max_rating) }
}

/// The contest lobby: facts as inline fields, one field per team (or the player list for solo).
fn contest_lobby(view: &MashupView, players: &str) -> Result<EmbedData> {
    let m = &view.mashup;
    let team = m.team_size != 1;
    let expires = m.created_at.checked_add(MASHUP_LOBBY_TTL_SECONDS).ok_or_else(overflow)?;
    let tags = filters_of(m).join(" · ");
    let mut e = EmbedData::new(format!("🧩 {} lobby · {players} ({})", if team { "Team mashup" } else { "Mashup" }, rated_label(m)), Some(BLURPLE))
        .description(format!("Host <@{}> · expires <t:{expires}:R>", m.host_id))
        .field("Problems", m.count.to_string(), true)
        .field("Rating", rating_range(m), true)
        .field("Length", format!("{} · {}", hours_of(m), penalty_of(m)), true)
        .field("Tags", if tags.is_empty() { "any".into() } else { tags }, true);
    let mention = |p: &MashupPlayer| format!("<@{}>", p.user_id);
    if team {
        for t in (1..=m.teams).filter(|t| view.players.iter().any(|p| p.team == Some(*t))) {
            let members: Vec<String> = view.players.iter().filter(|p| p.team == Some(t)).map(mention).collect();
            let open = m.team_size - members.len() as i64;
            let open = if open > 0 { format!(" · {open} open") } else { String::new() };
            e = e.field(format!("Team {t}"), members.join(" ") + &open, true);
        }
    } else {
        // a field value holds at most 1024 characters: start a new `Players` field before that
        let mut value = String::new();
        for p in &view.players {
            if !value.is_empty() && value.len() + 1 + mention(p).len() > 1024 {
                e = e.field("Players", std::mem::take(&mut value), true);
            }
            value += &(if value.is_empty() { String::new() } else { " ".into() } + &mention(p));
        }
        if !value.is_empty() {
            e = e.field("Players", value, true);
        }
    }
    let join = if team { format!("Join asks for a team number (1-{}) · no joining after Start", m.teams) } else { "No joining after Start".into() };
    Ok(e.footer(join))
}

pub fn mashup_embed(view: &MashupView, by_key: &HashMap<String, Problem>) -> Result<EmbedData> {
    let m = &view.mashup;
    let players = format!("{}/{} players", view.players.len(), m.max_players);
    if m.status == "cancelled" {
        let note = view.note.as_deref().filter(|n| !n.is_empty()).unwrap_or("The contest was cancelled.");
        let title = if m.mode != "contest" { "Bingo cancelled" } else { "Mashup cancelled" };
        return Ok(EmbedData::new(title, Some(RED)).description(format!("{note}\nHost: <@{}>", m.host_id)));
    }
    if m.status == "lobby" && m.mode == "contest" {
        return contest_lobby(view, &players);
    }
    if m.status == "lobby" {
        let title = format!("{}{} lobby", if m.team_size != 1 { "Team " } else { "" }, if m.mode != "contest" { "bingo" } else { "mashup" });
        let expires = m.created_at.checked_add(MASHUP_LOBBY_TTL_SECONDS).ok_or_else(overflow)?;
        let join = if m.team_size != 1 { format!("Join asks for a team number (1-{}). ", m.teams) } else { String::new() };
        let description = fit(|linked| {
            let user = |p: &MashupPlayer| format!("<@{}> ({})", p.user_id, handle_of(&p.handle, linked));
            let names = if m.team_size != 1 {
                (1..=m.teams)
                    .filter(|t| view.players.iter().any(|p| p.team == Some(*t)))
                    .map(|t| {
                        let members: Vec<String> = view.players.iter().filter(|p| p.team == Some(t)).map(user).collect();
                        format!("Team {t}: {}", members.join(", "))
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            } else {
                view.players.iter().map(user).collect::<Vec<_>>().join("\n")
            };
            Ok(format!(
                "Host: <@{}>\n{}\n{players}:\n{names}\nExpires <t:{expires}:R>. {join}The host presses Start; nobody can join after that.",
                m.host_id,
                setup(view)
            ))
        })?;
        // Python `str.capitalize()`: first letter upper, the rest lower; only "Team ..." / "bingo" / "mashup" occur
        let mut chars = title.chars();
        let title = chars.next().map(|c| c.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()).unwrap_or_default();
        return Ok(EmbedData::new(title, Some(BLURPLE)).description(description));
    }
    if m.mode != "contest" {
        return bingo_embed(view, by_key);
    }
    let letters = letters(view)?;
    let finished = m.status == "finished";
    let title = format!("{} · {}", if m.team_size == 1 { "🏁 Mashup" } else { "🏁 Team mashup" }, if finished { "final" } else { "live" });
    let title = format!("{title} ({})", rated_label(m));
    let title = if finished { title.replacen('🏁', "🏆", 1) } else { title };
    let ends = if finished { format!("ended <t:{}:f>", opt(m.ends_at)) } else { format!("ends <t:{}:R>", opt(m.ends_at)) };
    let penalty = penalty_of(m);
    let mut extra = Vec::new();
    extra.extend(teams_label(m));
    extra.extend(filters_of(m));
    let hours = hours_of(m);
    let mut head = vec![
        format!("Host <@{}> · {ends}", m.host_id),
        format!("{} problems {} · {hours} · {penalty}", m.count, rating_range(m)),
    ];
    if !extra.is_empty() {
        head.push(extra.join(" · "));
    }
    head.extend(["".into(), "**Problems**".into()]);
    for (key, rating) in &view.problems {
        let name = match by_key.get(key) {
            Some(p) => format!("[{key} · {}]({})", esc(&p.name), p.url()),
            None => key.clone(),
        };
        head.push(format!("**{}** {name} · {rating}", letters[key.as_str()]));
    }
    head.push("".into());
    let description = contest_description(view, &head)?;
    Ok(EmbedData::new(title, Some(if finished { GREEN } else { GOLD })).description(description).footer(legend(finished && m.rated != 0)))
}
