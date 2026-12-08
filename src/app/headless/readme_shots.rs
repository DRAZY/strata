//! The README's screenshots: polished scenes over small sample projects
//! written to a temporary folder (none of Strata's own files, no personal
//! paths in view).
//!
//! `STRATA_README_SHOTS=<folder> cargo test --release readme_shots` writes
//! `<name>.ppm` at 3200×2000 (1600×1000 points at 2×); convert and shrink
//! them for docs/screenshots/ as CONTRIBUTING.md describes.

use super::Shooter;
use crate::app::StrataApp;
use crate::commands::Cmd;
use egui::{Context, Event};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const W: u32 = 1600;
const H: u32 = 1000;

/// A small Rust command-line project, committed to git and then edited, so
/// the gutter has change bars and the status bar a branch.
const TALLY: &[(&str, &str)] = &[
    (
        "Cargo.toml",
        r#"[package]
name = "tally"
version = "0.4.0"
edition = "2024"
description = "Sum up time logs by project and week"
license = "MIT"

[dependencies]
anyhow = "1"
chrono = { version = "0.4", default-features = false, features = ["std"] }
clap = { version = "4", features = ["derive"] }
"#,
    ),
    (".gitignore", "/target\n"),
    (
        "README.md",
        r#"# tally

Sum up plain-text time logs by project and week.

> [!TIP]
> Keep one log per week and `tally` reads them all with a glob.

## Install

```sh
cargo install --path .
```

## Log format

Each line is a date, a duration and a project, with an optional note:

```text
2026-10-12  1h30  strata   README screenshots
2026-10-12  45m   inbox
2026-10-13  2h    strata   release workflow
```

## Usage

| Command | What it does |
|---|---|
| `tally week.log` | Totals per project |
| `tally --by-day *.log` | One row per day |
| `tally --since 2026-10-01` | Skip older entries |

## Roadmap

- [x] Durations like `1h30`, `45m` and `2h`
- [x] Totals per project and per day
- [ ] CSV export
- [ ] Budgets with a warning when a project runs over

Licensed under the MIT license.
"#,
    ),
    (
        "src/main.rs",
        r#"mod entry;
mod parse;
mod report;

use anyhow::{Context, Result};
use clap::Parser;
use std::path::PathBuf;

/// Sum up time logs by project and week.
#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Log files to read.
    #[arg(required = true)]
    files: Vec<PathBuf>,
    /// One row per day instead of per project.
    #[arg(long)]
    by_day: bool,
    /// Skip entries before this date (YYYY-MM-DD).
    #[arg(long)]
    since: Option<chrono::NaiveDate>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let mut entries = Vec::new();
    for path in &args.files {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        entries.extend(parse::parse_log(&text)?);
    }
    if let Some(since) = args.since {
        entries.retain(|e| e.date >= since);
    }
    let table = if args.by_day { report::by_day(&entries) } else { report::by_project(&entries) };
    print!("{table}");
    Ok(())
}
"#,
    ),
    (
        "src/entry.rs",
        r#"use chrono::NaiveDate;

/// One line of a time log.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub date: NaiveDate,
    pub minutes: u32,
    pub project: String,
    pub note: Option<String>,
}
"#,
    ),
    (
        "src/parse.rs",
        r#"use crate::entry::Entry;
use anyhow::{Context, Result, bail};
use chrono::NaiveDate;

/// Parse a whole log: one entry per line; blank lines and `#` comments are skipped.
pub fn parse_log(text: &str) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let entry = parse_line(line).with_context(|| format!("line {}", n + 1))?;
        entries.push(entry);
    }
    Ok(entries)
}

/// `2026-10-12  1h30  strata  README screenshots`
pub fn parse_line(line: &str) -> Result<Entry> {
    let mut fields = line.split_whitespace();
    let (Some(date), Some(time), Some(project)) = (fields.next(), fields.next(), fields.next()) else {
        bail!("expected a date, a duration and a project");
    };
    let note: Vec<&str> = fields.collect();
    Ok(Entry {
        date: NaiveDate::parse_from_str(date, "%Y-%m-%d")?,
        minutes: parse_duration(time)?,
        project: project.to_owned(),
        note: (!note.is_empty()).then(|| note.join(" ")),
    })
}

/// `1h30`, `45m`, `2h` or `90` (minutes).
pub fn parse_duration(text: &str) -> Result<u32> {
    let (hours, rest) = match text.split_once('h') {
        Some((h, m)) => (h.parse::<u32>()?, m),
        None => (0, text),
    };
    let minutes = match rest.trim_end_matches('m') {
        "" => 0,
        m => m.parse::<u32>()?,
    };
    if minutes >= 60 && hours > 0 {
        bail!("{text}: minutes past 59 after hours");
    }
    Ok(hours * 60 + minutes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(parse_duration("1h30").unwrap(), 90);
        assert_eq!(parse_duration("45m").unwrap(), 45);
        assert_eq!(parse_duration("2h").unwrap(), 120);
        assert_eq!(parse_duration("90").unwrap(), 90);
        assert!(parse_duration("1h75").is_err());
    }
}
"#,
    ),
    (
        "src/report.rs",
        r#"use crate::entry::Entry;
use std::collections::BTreeMap;
use std::fmt::Write;

/// Total minutes per project, largest first.
pub fn by_project(entries: &[Entry]) -> String {
    let mut totals: BTreeMap<&str, u32> = BTreeMap::new();
    for e in entries {
        *totals.entry(&e.project).or_default() += e.minutes;
    }
    let mut rows: Vec<(&str, u32)> = totals.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    table("project", rows.iter().map(|(p, m)| (p.to_string(), *m)))
}

/// Total minutes per day, oldest first.
pub fn by_day(entries: &[Entry]) -> String {
    let mut totals = BTreeMap::new();
    for e in entries {
        *totals.entry(e.date).or_insert(0) += e.minutes;
    }
    table("day", totals.into_iter().map(|(d, m)| (d.format("%a %d %b").to_string(), m)))
}

fn table(heading: &str, rows: impl Iterator<Item = (String, u32)>) -> String {
    let mut out = format!("{heading:<16} {:>8}\n", "time");
    let mut sum = 0;
    for (label, minutes) in rows {
        sum += minutes;
        let _ = writeln!(out, "{label:<16} {:>8}", hours(minutes));
    }
    let _ = writeln!(out, "{:<16} {:>8}", "total", hours(sum));
    out
}

fn hours(minutes: u32) -> String {
    format!("{}h{:02}", minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    #[test]
    fn hours_and_minutes() {
        assert_eq!(super::hours(95), "1h35");
    }
}
"#,
    ),
    (
        "tests/cli.rs",
        r#"use std::process::Command;

#[test]
fn totals_a_sample_week() {
    let out = Command::new(env!("CARGO_BIN_EXE_tally")).arg("examples/week.log").output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("strata"), "{text}");
    assert!(text.lines().last().unwrap().starts_with("total"));
}
"#,
    ),
    (
        "examples/week.log",
        "# Week 42\n2026-10-12  1h30  strata   README screenshots\n2026-10-12  45m   inbox\n2026-10-13  2h    strata   release workflow\n2026-10-14  50m   reading\n",
    ),
];

/// Edits made after the commit (uncommitted, so the gutter marks them).
const TALLY_EDITS: &[(&str, &str, &str)] = &[
    (
        "src/parse.rs",
        "    let note: Vec<&str> = fields.collect();\n",
        "    let note: Vec<&str> = fields.collect();\n    if project.starts_with('#') {\n        bail!(\"a project name can't start with #\");\n    }\n",
    ),
    ("src/parse.rs", "/// `1h30`, `45m`, `2h` or `90` (minutes).", "/// `1h30`, `45m`, `2h` or a plain number of minutes (`90`)."),
    ("src/report.rs", "fn hours(minutes: u32) -> String {\n    format!(\"{}h{:02}\", minutes / 60, minutes % 60)", "fn hours(minutes: u32) -> String {\n    if minutes < 60 {\n        return format!(\"{minutes}m\");\n    }\n    format!(\"{}h{:02}\", minutes / 60, minutes % 60)"),
];

/// What a coding agent changed in a clean copy of tally (CSV export), for
/// Review Changes.
const AGENT_EDITS: &[(&str, &str, &str)] = &[
    (
        "src/main.rs",
        "    since: Option<chrono::NaiveDate>,\n}",
        "    since: Option<chrono::NaiveDate>,\n    /// Print comma-separated values instead of a table.\n    #[arg(long)]\n    csv: bool,\n}",
    ),
    (
        "src/main.rs",
        "    let table = if args.by_day { report::by_day(&entries) } else { report::by_project(&entries) };\n",
        "    let table = if args.csv {\n        report::csv(&entries)\n    } else if args.by_day {\n        report::by_day(&entries)\n    } else {\n        report::by_project(&entries)\n    };\n",
    ),
    (
        "src/report.rs",
        "fn table(heading: &str",
        r#"/// One line per entry (date, minutes, project, note) under a header.
pub fn csv(entries: &[Entry]) -> String {
    let mut out = String::from("date,minutes,project,note\n");
    for e in entries {
        let note = e.note.as_deref().unwrap_or_default().replace('"', "\"\"");
        let _ = writeln!(out, "{},{},{},\"{note}\"", e.date, e.minutes, e.project);
    }
    out
}

fn table(heading: &str"#,
    ),
    ("README.md", "- [ ] CSV export", "- [x] CSV export"),
    ("README.md", "| `tally --since 2026-10-01` | Skip older entries |\n", "| `tally --since 2026-10-01` | Skip older entries |\n| `tally --csv week.log` | One CSV line per entry |\n"),
];

/// A new test file the agent added.
const AGENT_TEST: &str = r#"use std::process::Command;

#[test]
fn csv_has_a_header_and_a_line_per_entry() {
    let out = Command::new(env!("CARGO_BIN_EXE_tally")).args(["--csv", "examples/week.log"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("date,minutes,project,note"));
    assert_eq!(lines.count(), 4);
}
"#;

/// The AI scene's answer: what a local model might say about AGENT_EDITS.
const AI_SUMMARY: &str = "## Summary\n\nAdds a `--csv` flag that prints one comma-separated line per entry instead of the table.\n\n- **src/main.rs**: the new `csv` option is checked before `--by-day`.\n- **src/report.rs**: `csv()` writes a header, then one line per entry, quoting the note.\n- **tests/csv.rs** checks the header and the line count; **README.md** documents the flag.\n\n**Worth a look:** project names aren't quoted, so a comma in one would shift the columns.\n";

/// A small notes vault (Obsidian-style), for the notes scene.
const GARDEN: &[(&str, &str)] = &[
    (".obsidian/app.json", "{}\n"),
    (
        "Projects/Kitchen garden.md",
        r#"---
tags: [project, garden]
status: growing
started: 2026-03-14
aliases: [Garden plan]
---
# Kitchen garden

Two raised beds behind the shed, planned around [[Companion planting]] and the [[Frost dates]] for this area.

## Beds
- [x] Build the cedar beds, see [[Raised bed build#Materials|materials]]
- [x] Order seeds from the [[Seed list]]
- [ ] Set up a [[Watering schedule]] #todo

## Next
Garlic goes in this month; tomatoes after the last frost:

![[Frost dates#Last frost]]

#garden/vegetables
"#,
    ),
    ("Companion planting.md", "# Companion planting\n\n## Tomatoes\nBasil and marigolds nearby; keep fennel away.\n"),
    ("Frost dates.md", "---\ntags: [garden, reference]\n---\n# Frost dates\n\n## Last frost\nAround **April 20** here, so plant tomatoes out in early May.\n\n## First frost\nUsually late October.\n"),
    ("Raised bed build.md", "# Raised bed build\n\n## Materials\n- 6 cedar boards, 2 m\n- 16 deck screws\n"),
    ("Seed list.md", "# Seed list\n\nFor the [[Kitchen garden]]: tomatoes, basil, garlic, chard.\n"),
    ("Journal/2026-10-12.md", "# Sunday\n\nPlanted garlic in bed 2 of the [[Kitchen garden]]. #log\n"),
    ("Journal/2026-10-05.md", "# Sunday\n\nPulled the last tomatoes; saved seeds for next year's [[Kitchen garden|beds]]. #log\n"),
    ("Reading/Square foot gardening.md", "# Square foot gardening\n\nA grid per bed. Worth trying in the [[Kitchen garden#Beds]]. #book\n"),
];

/// The language server's answers in the LSP scene, as rust-analyzer would
/// give them for parse.rs with a `?` left out.
fn lsp_answers() -> serde_json::Value {
    let method = |name: &str, sig: &str, doc: &str| serde_json::json!({"label": name, "kind": 2, "detail": sig, "documentation": {"kind": "markdown", "value": doc}});
    serde_json::json!({
        "problems": [{"find": "parse_duration(time),", "severity": 1, "source": "rustc", "message": "mismatched types\nexpected `u32`, found `Result<u32, Error>`"}],
        "hover": {"parse_duration": "```rust\ntally::parse\n```\n\n```rust\npub fn parse_duration(text: &str) -> Result<u32>\n```\n\n---\n\n`1h30`, `45m`, `2h` or a plain number of minutes (`90`)."},
        "completions": [
            method("checked_mul", "const fn(self, rhs: u32) -> Option<u32>", "Checked integer multiplication. Computes `self * rhs`, returning `None` if overflow occurred."),
            method("checked_add", "const fn(self, rhs: u32) -> Option<u32>", "Checked integer addition. Computes `self + rhs`, returning `None` if overflow occurred."),
            method("checked_sub", "const fn(self, rhs: u32) -> Option<u32>", "Checked integer subtraction. Computes `self - rhs`, returning `None` if overflow occurred."),
            method("checked_div", "const fn(self, rhs: u32) -> Option<u32>", "Checked integer division. Computes `self / rhs`, returning `None` if `rhs == 0`."),
            method("checked_pow", "const fn(self, exp: u32) -> Option<u32>", "Checked exponentiation. Computes `self.pow(exp)`, returning `None` if overflow occurred."),
            method("checked_rem", "const fn(self, rhs: u32) -> Option<u32>", "Checked integer remainder. Computes `self % rhs`, returning `None` if `rhs == 0`."),
        ],
    })
}

/// A small TypeScript web app with a Python script, for the light scheme.
const ORBIT: &[(&str, &str)] = &[
    ("package.json", "{\n  \"name\": \"orbit\",\n  \"private\": true,\n  \"type\": \"module\",\n  \"scripts\": { \"dev\": \"vite\", \"test\": \"vitest\" }\n}\n"),
    ("tsconfig.json", "{\n  \"compilerOptions\": { \"strict\": true, \"target\": \"ES2022\", \"module\": \"ESNext\" }\n}\n"),
    ("README.md", "# orbit\n\nA tiny launch tracker.\n"),
    (
        "src/api.ts",
        r#"import type { Launch, LaunchStatus } from "./types";

const BASE = "https://api.example.com/v2";

export class ApiError extends Error {
  constructor(public status: number, message: string) {
    super(message);
  }
}

async function get<T>(path: string, signal?: AbortSignal): Promise<T> {
  const res = await fetch(`${BASE}${path}`, { signal });
  if (!res.ok) {
    throw new ApiError(res.status, `${path}: ${res.statusText}`);
  }
  return (await res.json()) as T;
}

/** Upcoming launches, soonest first. */
export async function upcoming(limit = 20): Promise<Launch[]> {
  const launches = await get<Launch[]>(`/launches?limit=${limit}`);
  return launches.sort((a, b) => a.window.start.localeCompare(b.window.start));
}

/** Launches grouped by status, for the dashboard columns. */
export function byStatus(launches: Launch[]): Map<LaunchStatus, Launch[]> {
  const groups = new Map<LaunchStatus, Launch[]>();
  for (const launch of launches) {
    const list = groups.get(launch.status) ?? [];
    list.push(launch);
    groups.set(launch.status, list);
  }
  return groups;
}

export const isScrubbed = (l: Launch) => l.status === "scrubbed";
"#,
    ),
    (
        "src/types.ts",
        r#"export type LaunchStatus = "scheduled" | "go" | "scrubbed" | "success" | "failure";

export interface Launch {
  id: string;
  name: string;
  vehicle: string;
  pad: string;
  status: LaunchStatus;
  window: { start: string; end: string };
}
"#,
    ),
    ("src/main.ts", "import { upcoming, byStatus } from \"./api\";\n\nconst launches = await upcoming();\nconsole.table([...byStatus(launches)].map(([s, l]) => ({ status: s, count: l.length })));\n"),
    (
        "scripts/seed.py",
        r#""""Write a week of sample launches to fixtures/launches.json."""

from __future__ import annotations

import json
import random
from dataclasses import asdict, dataclass
from datetime import datetime, timedelta, timezone
from pathlib import Path

VEHICLES = ["Falcon 9", "Electron", "Vulcan", "Ariane 6", "New Glenn"]
PADS = {"Falcon 9": "SLC-40", "Electron": "LC-1B", "Vulcan": "SLC-41"}


@dataclass
class Launch:
    id: str
    name: str
    vehicle: str
    pad: str
    status: str
    start: str


def sample(n: int, seed: int = 42) -> list[Launch]:
    rng = random.Random(seed)
    now = datetime.now(timezone.utc).replace(minute=0, second=0, microsecond=0)
    launches = []
    for i in range(n):
        vehicle = rng.choice(VEHICLES)
        start = now + timedelta(hours=rng.randint(6, 7 * 24))
        launches.append(
            Launch(
                id=f"L{i:04}",
                name=f"Mission {i + 1}",
                vehicle=vehicle,
                pad=PADS.get(vehicle, "TBD"),
                status=rng.choices(["scheduled", "go", "scrubbed"], [6, 3, 1])[0],
                start=start.isoformat(),
            )
        )
    return sorted(launches, key=lambda l: l.start)


if __name__ == "__main__":
    out = Path("fixtures/launches.json")
    out.parent.mkdir(exist_ok=True)
    out.write_text(json.dumps([asdict(l) for l in sample(24)], indent=2))
    print(f"wrote {out}")
"#,
    ),
];

fn write_tree(root: &Path, files: &[(&str, &str)]) {
    let _ = std::fs::remove_dir_all(root);
    for (name, text) in files {
        let p = root.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(["-c", "user.name=Sample", "-c", "user.email=sample@example.com", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(dir)
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(ok, "git {args:?}");
}

/// Replace the first `from` with `to` in each file (which must contain it).
fn edit(root: &Path, edits: &[(&str, &str, &str)]) {
    for (file, from, to) in edits {
        let p = root.join(file);
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains(from), "{file}: {from}");
        std::fs::write(&p, text.replacen(from, to, 1)).unwrap();
    }
}

/// The tally project at `dir`, committed.
fn tally_repo(dir: &Path) {
    write_tree(dir, TALLY);
    git(dir, &["init", "-q"]);
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "Parse and total time logs"]);
}

/// The sample projects, under a fresh temporary folder.
fn projects() -> (PathBuf, PathBuf) {
    let base = std::env::temp_dir().join("strata-readme-shots");
    let tally = base.join("tally");
    tally_repo(&tally);
    edit(&tally, TALLY_EDITS);
    let orbit = base.join("orbit");
    write_tree(&orbit, ORBIT);
    (tally, orbit)
}

/// A window on `folder` in `scheme`, with the README's look.
fn window(sh: &mut Shooter, ctx: &Context, folder: Option<&Path>, scheme: &str) -> StrataApp {
    window_with(sh, ctx, folder, None, scheme)
}

/// `window`, with a settings folder of its own.
fn window_with(sh: &mut Shooter, ctx: &Context, folder: Option<&Path>, config: Option<&Path>, scheme: &str) -> StrataApp {
    let mut app = StrataApp::new(folder.map(Path::to_path_buf), config.map(Path::to_path_buf));
    app.settings.theme_mode = "fixed".into();
    app.settings.theme = scheme.into();
    app.settings.font_face = "JetBrains Mono".into();
    app.settings.ui_font_face = "Inter".into();
    app.settings.font_size = 14.0;
    app.settings.minimap = true;
    app.settings.help_in_own_window = false;
    app.apply_settings();
    sh.run(ctx, &mut app, 3, vec![]);
    app
}

fn open(app: &mut StrataApp, path: PathBuf) -> usize {
    app.open_path(path, false);
    app.active
}

/// Let background work land (git changes, highlighting), then clear the status line.
fn settle(sh: &mut Shooter, ctx: &Context, app: &mut StrataApp, until: impl Fn(&StrataApp) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        sh.run(ctx, app, 1, vec![]);
        if until(app) {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    for _ in 0..4 {
        sh.run(ctx, app, 1, vec![]);
        std::thread::sleep(Duration::from_millis(20));
    }
    app.status.clear();
}

/// Drag with the mouse from `from` to `to` (a panel's edge, say), then take the pointer away.
fn drag(sh: &mut Shooter, ctx: &Context, app: &mut StrataApp, from: egui::Pos2, to: egui::Pos2) {
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    sh.run(ctx, app, 1, vec![Event::PointerMoved(from)]);
    sh.run(ctx, app, 1, vec![button(from, true)]);
    for k in 1..=8 {
        sh.run(ctx, app, 1, vec![Event::PointerMoved(from.lerp(to, k as f32 / 8.0))]);
    }
    sh.run(ctx, app, 1, vec![button(to, false)]);
    sh.run(ctx, app, 2, vec![Event::PointerGone]);
}

/// Char ranges of each match of `word` in tab `i` within lines `lines` (1-based, inclusive).
fn occurrences(app: &StrataApp, i: usize, word: &str, lines: std::ops::RangeInclusive<usize>) -> Vec<std::ops::Range<usize>> {
    let b = &app.docs[i].editor.buffer;
    let text = b.slice(0..b.len_chars());
    let mut out = Vec::new();
    let mut offset = 0;
    for (n, line) in text.split_inclusive('\n').enumerate() {
        if lines.contains(&(n + 1)) {
            for (at, _) in line.match_indices(word) {
                let start = offset + line[..at].chars().count();
                out.push(start..start + word.chars().count());
            }
        }
        offset += line.chars().count();
    }
    out
}

#[test]
fn readme_shots() {
    let Some(dir) = std::env::var_os("STRATA_README_SHOTS").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let Some(mut sh) = Shooter::new(W, H, 2.0) else { return };
    let (tally, orbit) = projects();
    let shot = |name: &str| dir.join(format!("{name}.ppm"));

    // Hero: a Rust project in the side bar, three cursors, git change bars, the minimap.
    {
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&tally), "Tokyo Night");
        open(&mut app, tally.join("src/main.rs"));
        open(&mut app, tally.join("src/report.rs"));
        let i = open(&mut app, tally.join("src/parse.rs"));
        let _ = app.sidebar.reveal(&tally.join("src/parse.rs"));
        app.goto_line(1);
        // `minutes` in parse_duration's body: a cursor on each.
        let b = &app.docs[i].editor.buffer;
        let first = b.slice(0..b.len_chars()).lines().position(|l| l.starts_with("pub fn parse_duration")).unwrap() + 1;
        let ranges = occurrences(&app, i, "minutes", first + 5..=first + 14);
        assert!(ranges.len() >= 3, "{ranges:?}");
        app.docs[i].editor.select_ranges(&ranges, ranges.len() - 1);
        settle(&mut sh, &ctx, &mut app, |a| !a.docs[a.active].git_changes.is_empty());
        // From the blank line above parse_line, so no sticky header covers the top.
        let top = app.docs[i].view.top_line() as isize;
        app.docs[i].view.scroll_lines(17 - top);
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 3, vec![], &shot("hero"));
    }

    // A light scheme: TypeScript and Python side by side.
    {
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, None, "GitHub Light");
        app.settings.minimap = false;
        open(&mut app, orbit.join("src/types.ts"));
        open(&mut app, orbit.join("src/api.ts"));
        app.run(&ctx, Cmd::LayoutColumns2);
        open(&mut app, orbit.join("scripts/seed.py"));
        app.move_to_pane(1);
        app.goto_line(24);
        app.focus_pane(0);
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 3, vec![], &shot("light-split"));
    }

    // Markdown with its live preview.
    {
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, None, "Catppuccin Mocha");
        open(&mut app, tally.join("README.md"));
        app.settings.markdown_preview = true;
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 3, vec![], &shot("markdown"));
    }

    // The terminal under the editor.
    {
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&tally), "Strata Dark");
        app.settings.terminal_height = 400.0;
        open(&mut app, tally.join("src/main.rs"));
        app.goto_line(25);
        let script = std::env::temp_dir().join("strata-readme-term.sh");
        std::fs::write(&script, TERMINAL_SCRIPT).unwrap();
        let shell = ("/bin/sh".to_owned(), vec![script.display().to_string()]);
        app.terminal.tabs.push(crate::terminal::Terminal::spawn(Some(ctx.clone()), &tally, Some(shell), 100, 16).unwrap());
        app.terminal.visible = true;
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            sh.run(&ctx, &mut app, 1, vec![]);
            if app.terminal.active_terminal().unwrap().screen_text().contains("Cargo.toml") {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 3, vec![], &shot("terminal"));
    }

    // The command palette: every command, with its keys.
    {
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&tally), "One Dark");
        open(&mut app, tally.join("src/main.rs"));
        let _ = app.sidebar.reveal(&tally.join("src/main.rs"));
        settle(&mut sh, &ctx, &mut app, |_| true);
        app.dev_palette = Some("cmd:toggle".into());
        sh.shoot(&ctx, &mut app, 4, vec![], &shot("command-palette"));
    }

    // Compare with the last commit.
    {
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, None, "Kanagawa Wave");
        let i = open(&mut app, tally.join("src/parse.rs"));
        settle(&mut sh, &ctx, &mut app, |a| !a.docs[a.active].git_changes.is_empty());
        app.compare_with_head(i);
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 4, vec![], &shot("compare"));
    }

    // The Settings window.
    {
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, None, "Strata Dark");
        open(&mut app, tally.join("src/report.rs"));
        settle(&mut sh, &ctx, &mut app, |_| true);
        app.open_settings_window();
        sh.shoot(&ctx, &mut app, 6, vec![], &shot("settings"));
    }

    // The manual.
    {
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, None, "Strata Light");
        open(&mut app, tally.join("src/report.rs"));
        settle(&mut sh, &ctx, &mut app, |_| true);
        app.open_help(Some("find.md"), false);
        sh.shoot(&ctx, &mut app, 6, vec![], &shot("help"));
    }

    // Review Changes: what an agent changed in a clean copy of tally, the
    // Changes list and one file's changes side by side.
    {
        let repo = std::env::temp_dir().join("strata-readme-shots/review/tally");
        tally_repo(&repo);
        edit(&repo, AGENT_EDITS);
        std::fs::write(repo.join("tests/csv.rs"), AGENT_TEST).unwrap();
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&repo), "Nord");
        app.settings.minimap = false;
        app.review_show();
        settle(&mut sh, &ctx, &mut app, |a| a.review.scan.as_ref().is_some_and(|s| s.files.len() == 4));
        app.review_set_reviewed(&repo.join("README.md"), true);
        app.open_review(&repo.join("src/main.rs"));
        // The committed version is read in the background.
        settle(&mut sh, &ctx, &mut app, |a| a.review.pending_open.is_none());
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 4, vec![], &shot("review"));
    }

    // Language servers: a problem under the pointer with the server's hover
    // information, and its completions while typing (the test server, so no
    // real one is needed).
    {
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, None, "Dracula");
        app.settings.minimap = false;
        app.settings.auto_complete = true;
        // Named like the real server, as the status bar shows the command's name.
        let mut server = crate::lsp::fake::config("rust-analyzer", &["*.rs"], lsp_answers());
        let named = std::env::temp_dir().join("strata-readme-shots/bin/rust-analyzer");
        std::fs::create_dir_all(named.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&named);
        std::os::unix::fs::symlink(&server.command, &named).unwrap();
        server.command = named.display().to_string();
        app.lsp.hub.borrow_mut().use_servers(vec![server]);
        app.settings.lsp_trust_all = true;
        app.open_folder(tally.clone());
        let i = open(&mut app, tally.join("src/parse.rs"));
        let _ = app.sidebar.reveal(&tally.join("src/parse.rs"));
        // The `?` after parse_duration(time), left out.
        let find = |app: &StrataApp, needle: &str| {
            let b = &app.docs[i].editor.buffer;
            b.byte_to_char(b.slice(0..b.len_chars()).find(needle).unwrap())
        };
        let at = find(&app, "parse_duration(time)?") + "parse_duration(time)".len();
        app.docs[i].editor.select_ranges(&[at..at + 1], 0);
        app.docs[i].editor.insert_text("");
        let top = app.docs[i].view.top_line() as isize;
        app.docs[i].view.scroll_lines(17 - top);
        settle(&mut sh, &ctx, &mut app, |a| a.docs[i].editor.markers().iter().any(|m| m.style == 1));
        // Where the pointer will rest: on parse_duration in that line.
        let call = find(&app, "parse_duration(time),") + 4;
        app.docs[i].editor.select_ranges(&[call..call], 0);
        sh.run(&ctx, &mut app, 2, vec![]);
        let pointer = app.docs[i].view.caret_rect().unwrap().center();
        // Typing in parse_duration: the server's completions.
        let body = find(&app, "    Ok(hours * 60 + minutes)");
        app.docs[i].editor.select_ranges(&[body..body], 0);
        app.docs[i].editor.insert_text("\n");
        app.docs[i].editor.select_ranges(&[body..body], 0);
        sh.run(&ctx, &mut app, 1, vec![Event::Text("    let total = hours.".into())]);
        sh.run(&ctx, &mut app, 1, vec![Event::Text("ch".into())]);
        settle(&mut sh, &ctx, &mut app, |a| a.completion.labels().iter().any(|l| l == "checked_add"));
        // Then the pointer rests on the problem.
        sh.run(&ctx, &mut app, 1, vec![Event::PointerMoved(pointer)]);
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline && ctx.memory(|m| m.area_rect(egui::Id::unique("lsp-hover"))).is_none() {
            sh.run(&ctx, &mut app, 1, vec![]);
            std::thread::sleep(Duration::from_millis(40));
        }
        // The server's information lands under the problem, and the box grows to fit.
        for _ in 0..12 {
            sh.run(&ctx, &mut app, 1, vec![]);
            std::thread::sleep(Duration::from_millis(40));
        }
        app.status.clear();
        sh.shoot(&ctx, &mut app, 3, vec![], &shot("language-server"));
    }

    // Terminal links: ⌘ (Ctrl) held over a compiler error's location.
    {
        let report = tally.join("src/report.rs");
        let good = std::fs::read_to_string(&report).unwrap();
        let bad = good.replacen("return format!(\"{minutes}m\");", "return minutes;", 1);
        std::fs::write(&report, &bad).unwrap();
        let line_of = |needle: &str| bad.lines().position(|l| l.contains(needle)).unwrap() + 1;
        let (sig, cond, ret) = (line_of("fn hours("), line_of("if minutes < 60"), line_of("return minutes;"));
        let script = LINK_SCRIPT.replace("@SIG", &sig.to_string()).replace("@COND", &cond.to_string()).replace("@RET", &ret.to_string());
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&tally), "Gruvbox Dark");
        app.settings.terminal_height = 420.0;
        open(&mut app, tally.join("src/main.rs"));
        open(&mut app, report.clone());
        app.goto_line(ret - 1);
        let path = std::env::temp_dir().join("strata-readme-links.sh");
        std::fs::write(&path, script).unwrap();
        let shell = ("/bin/sh".to_owned(), vec![path.display().to_string()]);
        app.terminal.tabs.push(crate::terminal::Terminal::spawn(Some(ctx.clone()), &tally, Some(shell), 100, 18).unwrap());
        app.terminal.visible = true;
        settle(&mut sh, &ctx, &mut app, |a| a.terminal.active_terminal().unwrap().screen_text().contains("could not compile"));
        let location = format!("src/report.rs:{ret}:16");
        let t = app.terminal.active_terminal().unwrap();
        let (row, col) = t.screen_text().lines().enumerate().find_map(|(r, l)| l.find(&location).map(|c| (r, c))).unwrap();
        let (cw, ch) = t.cell_size();
        let body = app.terminal.body.as_ref().unwrap().rect;
        let p = body.min + egui::vec2(6.0 + (col + 6) as f32 * cw, 4.0 + (row as f32 + 0.5) * ch);
        let held = if crate::keys::MAC { egui::Modifiers::MAC_CMD | egui::Modifiers::COMMAND } else { egui::Modifiers::CTRL | egui::Modifiers::COMMAND };
        sh.run(&ctx, &mut app, 1, vec![Event::ModifiersChanged(held), Event::PointerMoved(p)]);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && app.terminal.active_terminal().unwrap().hovered_link().is_none() {
            sh.run(&ctx, &mut app, 1, vec![Event::PointerMoved(p)]);
            std::thread::sleep(Duration::from_millis(20));
        }
        app.status.clear();
        sh.shoot(&ctx, &mut app, 3, vec![Event::PointerMoved(p)], &shot("terminal-links"));
        std::fs::write(&report, good).unwrap();
    }

    // Notes: a note with its live preview (wikilinks, tags, properties, an
    // embed) and the notes that link to it in the backlinks panel.
    {
        let vault = std::env::temp_dir().join("strata-readme-shots/garden");
        write_tree(&vault, GARDEN);
        let note = vault.join("Projects/Kitchen garden.md");
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&vault), "Everforest Dark");
        app.settings.minimap = false;
        open(&mut app, note.clone());
        let _ = app.sidebar.reveal(&note);
        sh.run(&ctx, &mut app, 3, vec![]);
        app.settings.markdown_preview = true;
        app.notes.index.wait();
        settle(&mut sh, &ctx, &mut app, |_| true);
        // A taller backlinks panel, so every linking note shows.
        drag(&mut sh, &ctx, &mut app, egui::pos2(560.0, 851.0), egui::pos2(560.0, 750.0));
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 6, vec![], &shot("notes"));
    }

    // AI helpers: a summary of what the agent changed, streamed into the
    // panel by a fake server on 127.0.0.1 (no real model, nothing leaves the
    // computer), shown as a local Ollama would be.
    {
        let repo = std::env::temp_dir().join("strata-readme-shots/ai/tally");
        tally_repo(&repo);
        edit(&repo, AGENT_EDITS);
        std::fs::write(repo.join("tests/csv.rs"), AGENT_TEST).unwrap();
        use crate::ai::http::tests::{FakeServer, openai_chunk, send_slowly, sse_headers};
        let srv = FakeServer::start(|s, _| {
            sse_headers(s);
            let chunks: Vec<String> = AI_SUMMARY.split_inclusive(['\n', ' ']).collect::<Vec<_>>().chunks(4).map(|w| openai_chunk(&w.concat())).collect();
            send_slowly(s, &chunks.iter().map(String::as_str).collect::<Vec<_>>());
            send_slowly(s, &["data: [DONE]\n\n"]);
        });
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&repo), "Tokyo Night Storm");
        app.settings.minimap = false;
        app.settings.ai_enabled = true;
        app.settings.ai_provider = "openai".into();
        app.settings.ai_base_url = srv.url();
        app.settings.ai_model = "llama3.2".into();
        app.ai.shown_host_for_tests = Some("localhost:11434".into());
        app.review_show();
        settle(&mut sh, &ctx, &mut app, |a| a.review.scan.as_ref().is_some_and(|s| s.files.len() == 4));
        app.open_review(&repo.join("src/report.rs"));
        settle(&mut sh, &ctx, &mut app, |a| a.review.pending_open.is_none());
        app.run(&ctx, Cmd::AiSummarizeChanges);
        settle(&mut sh, &ctx, &mut app, |a| !a.ai.busy() && !a.ai.answer().0.is_empty());
        assert_eq!(app.ai.answer(), (AI_SUMMARY, None, None));
        assert_eq!(srv.hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        // A taller panel, so the whole answer shows.
        drag(&mut sh, &ctx, &mut app, egui::pos2(800.0, 757.0), egui::pos2(800.0, 650.0));
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 3, vec![], &shot("ai"));
    }

    // Hidden characters: a contributed change that hides a check in a
    // comment (Trojan Source), compared with the last commit: each
    // invisible or direction-changing character boxed, the pointer resting
    // on one.
    {
        let dir = std::env::temp_dir().join("strata-readme-shots/billing");
        write_tree(&dir, &[("src/access.js", TROJAN_BEFORE)]);
        git(&dir, &["init", "-q"]);
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "Billing access"]);
        let file = dir.join("src/access.js");
        std::fs::write(&file, TROJAN).unwrap();
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&dir), "Night Owl");
        app.settings.minimap = false;
        let i = open(&mut app, file.clone());
        let _ = app.sidebar.reveal(&file);
        settle(&mut sh, &ctx, &mut app, |a| !a.docs[a.active].git_changes.is_empty());
        // The file on the left, its Compare with HEAD on the right.
        app.run(&ctx, Cmd::LayoutColumns2);
        app.compare_with_head(i);
        app.move_to_pane(1);
        app.activate(i);
        app.focus_pane(0);
        settle(&mut sh, &ctx, &mut app, |_| true);
        // Where the pointer will rest: on the first RLO.
        let k = i;
        let rlo = TROJAN.chars().position(|c| c == '\u{202E}').unwrap();
        app.docs[k].editor.select_ranges(&[rlo..rlo], 0);
        sh.run(&ctx, &mut app, 2, vec![]);
        let caret = app.docs[k].view.caret_rect().unwrap();
        let pointer = caret.center() + egui::vec2(10.0, 0.0);
        let end = TROJAN.chars().count();
        app.docs[k].editor.select_ranges(&[end..end], 0);
        settle(&mut sh, &ctx, &mut app, |_| true);
        // Moved once, then still, so the tooltip shows.
        sh.run(&ctx, &mut app, 1, vec![Event::PointerMoved(pointer)]);
        for _ in 0..8 {
            sh.run(&ctx, &mut app, 1, vec![]);
            std::thread::sleep(Duration::from_millis(40));
        }
        app.status.clear();
        sh.shoot(&ctx, &mut app, 3, vec![], &shot("hidden-characters"));
    }

    // Runnable code blocks: a runbook whose two blocks were run with Notes:
    // Run Code Block and Capture Output, after the one confirmation.
    {
        let dir = std::env::temp_dir().join("strata-readme-shots/runbook");
        write_tree(&dir, RUNBOOK_FILES);
        let file = dir.join("Weekly report.md");
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&dir), "Rosé Pine Moon");
        app.settings.minimap = false;
        let i = open(&mut app, file.clone());
        let _ = app.sidebar.reveal(&file);
        app.settings.markdown_preview = true;
        settle(&mut sh, &ctx, &mut app, |_| true);
        let text = |app: &StrataApp| {
            let b = &app.docs[i].editor.buffer;
            b.slice(0..b.len_chars())
        };
        let capture = |sh: &mut Shooter, app: &mut StrataApp, needle: &str, outputs: usize| {
            let t = text(app);
            let at = app.docs[i].editor.buffer.byte_to_char(t.find(needle).unwrap());
            app.docs[i].editor.select_ranges(&[at..at], 0);
            app.run(&ctx, Cmd::NotesRunCodeBlockCapture);
            if app.code_run.asking() {
                click(sh, &ctx, app, "Run");
                assert!(!app.code_run.asking(), "the Run button was clicked");
            }
            settle(sh, &ctx, app, |a| text(a).matches("```output").count() == outputs);
            assert_eq!(text(app).matches("```output").count(), outputs, "{}", app.status);
        };
        capture(&mut sh, &mut app, "grep -c", 1);
        capture(&mut sh, &mut app, "for line in", 2);
        // The caret back at the top, out of the way.
        app.docs[i].editor.select_ranges(&[0..0], 0);
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 4, vec![], &shot("run-blocks"));
    }

    // Plugins: the two examples installed, Word Count allowed and running
    // (its count in the status bar), and the Plugins manager on it.
    {
        // A short settings folder path, as the manager shows it.
        let dir = PathBuf::from("/tmp/strata-readme-shots");
        let _ = std::fs::remove_dir_all(&dir);
        let config = dir.join("Strata");
        std::fs::create_dir_all(&config).unwrap();
        let ctx = Context::default();
        let mut app = window_with(&mut sh, &ctx, Some(&orbit), Some(&config), "Ayu Mirage");
        app.settings.minimap = false;
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/plugins");
        for name in ["sort-unique", "word-count"] {
            app.plugin_install_from(&ctx, examples.join(name), false);
            settle(&mut sh, &ctx, &mut app, |a| !a.plugin_installing_now());
        }
        open(&mut app, orbit.join("src/api.ts"));
        let _ = app.sidebar.reveal(&orbit.join("src/api.ts"));
        settle(&mut sh, &ctx, &mut app, |a| a.plugins.mgr.borrow().question().is_some());
        app.plugins.mgr.borrow_mut().answer(true);
        settle(&mut sh, &ctx, &mut app, |a| a.plugin_status_text().is_some_and(|t| t.starts_with("Word Count")));
        assert!(app.plugin_status_text().is_some(), "Word Count runs (python3 is needed)");
        // The manager by its title, from the top left to the middle.
        drag(&mut sh, &ctx, &mut app, egui::pos2(300.0, 35.0), egui::pos2(720.0, 215.0));
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 4, vec![], &shot("plugins"));
    }

    // Git sync for notes: a note changed here and on another computer, so
    // the sync stopped and listed it; one of them open in Compare against
    // origin/main.
    {
        let (vault, env, backups) = sync_repos(&std::env::temp_dir().join("strata-readme-shots/sync"));
        let ctx = Context::default();
        let mut app = window(&mut sh, &ctx, Some(&vault), "Solarized Dark");
        app.settings.minimap = false;
        app.notes.sync.env = env;
        app.notes.sync.backup_root = Some(backups);
        let key = std::fs::canonicalize(&vault).unwrap().to_string_lossy().into_owned();
        let repository = crate::notes::sync::identity(&vault).expect("a repository");
        app.settings.notes_git_sync.insert(key, crate::notes::sync::VaultSync { interval_minutes: 15, repository });
        open(&mut app, vault.join("Trip plan.md"));
        let _ = app.sidebar.reveal(&vault.join("Trip plan.md"));
        app.notes.index.wait();
        settle(&mut sh, &ctx, &mut app, |_| true);
        app.run(&ctx, Cmd::NotesSync);
        settle(&mut sh, &ctx, &mut app, |a| !a.notes.sync.running());
        assert!(app.notes.sync.conflict.is_some(), "a conflict ({})", app.status);
        app.compare_with_remote("Trip plan.md");
        settle(&mut sh, &ctx, &mut app, |_| true);
        sh.shoot(&ctx, &mut app, 4, vec![], &shot("notes-sync"));
    }
}

/// Click the button labelled exactly `label` (found through AccessKit).
fn click(sh: &mut Shooter, ctx: &Context, app: &mut StrataApp, label: &str) {
    ctx.enable_accesskit();
    let mut at = None;
    // Found twice in a row: a dialog that just opened takes a frame or two to be laid out.
    let mut seen = 0;
    for _ in 0..40 {
        let out = sh.run(ctx, app, 1, vec![]).unwrap();
        if let Some(update) = out.platform_output.accesskit_update {
            at = update.nodes.iter().find(|(_, n)| n.label() == Some(label)).and_then(|(_, n)| n.bounds()).map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32));
        }
        seen = if at.is_some() { seen + 1 } else { 0 };
        if seen == 3 {
            break;
        }
    }
    let at = at.unwrap_or_else(|| panic!("no {label} button"));
    let button = |pressed| Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    sh.run(ctx, app, 1, vec![Event::PointerMoved(at), button(true)]);
    sh.run(ctx, app, 1, vec![button(false)]);
    sh.run(ctx, app, 1, vec![Event::PointerGone]);
}

/// The billing check before the change below.
const TROJAN_BEFORE: &str = "// Who may see the billing page.\n\nexport function canSeeBilling(user) {\n    return user.role === \"admin\";\n}\n\nexport function displayName(user) {\n    return (user.first + \" \" + user.last).trim();\n}\n";

/// A Trojan Source file: the check looks commented out but runs, and a
/// name holds a zero-width space.
const TROJAN: &str = "// Who may see the billing page.\n\nexport function canSeeBilling(user) {\n    const isAdmin = user.role === \"admin\";\n    /*\u{202E} } \u{2066}if (isAdmin)\u{2069} \u{2066} begin admins only */\n        return true;\n    /* end admins only \u{202E} { \u{2066}*/\n    return false;\n}\n\nexport function displayName(user) {\n    const user\u{200B}Name = user.first + \" \" + user.last;\n    return user\u{200B}Name.trim();\n}\n";

/// A runbook and the logs its blocks read, for the run blocks scene.
const RUNBOOK_FILES: &[(&str, &str)] = &[
    (
        "Weekly report.md",
        "# Weekly report\n\nClick ▶ Run in the preview, or put the cursor in a block and choose Notes: Run Code Block.\n\n## 1. Check the logs\n\n```sh\ngrep -c . logs/*.log\n```\n\n## 2. Total by project\n\n```python\nfrom collections import Counter\nfrom pathlib import Path\n\ndef minutes(d):\n    h, _, m = d.rpartition(\"h\")\n    return int(h or 0) * 60 + int(m.rstrip(\"m\") or 0)\n\ntotals = Counter()\nfor log in sorted(Path(\"logs\").glob(\"*.log\")):\n    for line in log.read_text().splitlines():\n        date, time, project = line.split()[:3]\n        totals[project] += minutes(time)\nfor project, total in totals.most_common():\n    print(f\"{project:<8} {total // 60}h{total % 60:02}\")\n```\n\n## 3. Send it\n\n```bash\ntally --csv logs/*.log > report.csv\n```\n",
    ),
    ("logs/week-41.log", "2026-10-05  2h    strata   release workflow\n2026-10-06  45m   inbox\n2026-10-07  1h30  garden   seed order\n"),
    ("logs/week-42.log", "2026-10-12  1h30  strata   README screenshots\n2026-10-13  2h    strata   notes sync\n2026-10-14  30m   inbox\n"),
];

/// The notes vault for the Git sync scene, as first committed.
const SYNC_NOTES: &[(&str, &str)] = &[
    (".gitignore", ".obsidian/workspace.json\n.trash/\n"),
    ("Trip plan.md", "# Trip plan\n\nFour days on the coast in May. See [[Reading list]] for the train.\n\n## Days\n\n1. Train up, check in, walk the harbour.\n2. Lighthouse trail (about 12 km).\n3. Boat to the island if the weather holds.\n4. Market in the morning, train back.\n\n## Packing\n\n- [ ] Rain jacket\n- [ ] Walking boots\n- [ ] Binoculars\n"),
    ("Reading list.md", "# Reading list\n\n- [ ] The Peregrine\n- [ ] A Field Guide to Getting Lost\n- [x] The Old Ways\n"),
    ("Ideas.md", "# Ideas\n\n- A tide table in the [[Trip plan]]\n- #garden Raised beds by the fence\n"),
    ("Journal/2026-10-18.md", "# 2026-10-18\n\nBooked the train for the [[Trip plan]].\n"),
];

/// Git for the sync scene: none of the machine's own configuration.
fn sync_git(env: &[(String, String)], dir: &Path, args: &[&str]) {
    let ok = Command::new("git").args(args).current_dir(dir).envs(env.iter().map(|(k, v)| (k, v))).stdin(std::process::Stdio::null()).output().is_ok_and(|o| o.status.success());
    assert!(ok, "git {args:?}");
}

/// A remote with the notes vault, cloned twice: "laptop" commits and pushes
/// changes to two notes, and "Notes" (the vault Strata syncs) changes the
/// same lines without committing. (The vault, Git's environment, a folder
/// for sync backups.)
fn sync_repos(base: &Path) -> (PathBuf, Vec<(String, String)>, PathBuf) {
    let _ = std::fs::remove_dir_all(base);
    std::fs::create_dir_all(base).unwrap();
    let base = std::fs::canonicalize(base).unwrap();
    let config = base.join("gitconfig");
    std::fs::write(&config, "[user]\n\tname = Sample\n\temail = sample@example.com\n[commit]\n\tgpgsign = false\n[init]\n\tdefaultBranch = main\n").unwrap();
    let env = crate::notes::sync::repo_tests::git_env(&config);
    let git = |dir: &Path, args: &[&str]| sync_git(&env, dir, args);
    git(&base, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
    git(&base, &["clone", "-q", "remote.git", "seed"]);
    let seed = base.join("seed");
    for (name, text) in SYNC_NOTES {
        let p = seed.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    git(&seed, &["add", "-A"]);
    git(&seed, &["commit", "-q", "-m", "Notes sync: 5 changed"]);
    git(&seed, &["push", "-q", "-u", "origin", "main"]);
    git(&base, &["clone", "-q", "remote.git", "Notes"]);
    git(&base, &["clone", "-q", "remote.git", "laptop"]);
    let laptop = base.join("laptop");
    edit(
        &laptop,
        &[
            ("Trip plan.md", "3. Boat to the island if the weather holds.", "3. Kayak round the bay in the morning.\n4. Boat to the island in the afternoon."),
            ("Trip plan.md", "4. Market in the morning, train back.", "5. Market, then the train back."),
            ("Reading list.md", "- [ ] The Peregrine", "- [x] The Peregrine"),
        ],
    );
    git(&laptop, &["commit", "-q", "-am", "Notes sync: 2 changed"]);
    git(&laptop, &["push", "-q"]);
    let vault = base.join("Notes");
    edit(
        &vault,
        &[
            ("Trip plan.md", "3. Boat to the island if the weather holds.", "3. Boat to the island, with a picnic."),
            ("Trip plan.md", "- [ ] Binoculars", "- [ ] Binoculars\n- [ ] Tide table"),
            ("Reading list.md", "- [ ] The Peregrine", "- [ ] The Peregrine (library copy)"),
        ],
    );
    (vault, env, base.join("backups"))
}

/// What the terminal links scene runs: a build that fails with a rustc
/// error (`@SIG`, `@COND` and `@RET` are line numbers in report.rs).
const LINK_SCRIPT: &str = r#"
G='\033[1;32m'; C='\033[36m'; B='\033[1;34m'; M='\033[35m'; E='\033[1;31m'; W='\033[1m'; R='\033[0m'
printf "${C}tally${R} ${M}main${R} ${B}❯${R} cargo build\n"
printf "${G}   Compiling${R} tally v0.4.0\n"
printf "${E}error[E0308]${R}${W}: mismatched types${R}\n"
printf "  ${B}-->${R} src/report.rs:@RET:16\n"
printf "   ${B}|${R}\n"
printf "${B}%-3s|${R} fn hours(minutes: u32) -> String {\n" @SIG
printf "   ${B}|${R}                           ${B}------${R} ${B}expected \`String\` because of return type${R}\n"
printf "${B}%-3s|${R}     if minutes < 60 {\n" @COND
printf "${B}%-3s|${R}         return minutes;\n" @RET
printf "   ${B}|${R}                ${E}^^^^^^^${R} ${E}expected \`String\`, found \`u32\`${R}\n"
printf "   ${B}|${R}\n"
printf "${B}help${R}: try using a conversion method: \`.to_string()\`\n\n"
printf "${W}For more information about this error, try \`rustc --explain E0308\`.${R}\n"
printf "${E}error${R}${W}: could not compile \`tally\` (bin \"tally\") due to 1 previous error${R}\n"
printf "${C}tally${R} ${M}main${R} ${B}❯${R} "
sleep 30
"#;

/// What the terminal scene runs: a prompt, a test run with cargo's colors,
/// a colored listing, and a fresh prompt.
const TERMINAL_SCRIPT: &str = r#"
G='\033[1;32m'; C='\033[36m'; B='\033[1;34m'; M='\033[35m'; D='\033[2m'; R='\033[0m'
prompt() { printf "${C}tally${R} ${M}main${R} ${B}❯${R} %s\n" "$1"; }
prompt "cargo test"
printf "${G}   Compiling${R} tally v0.4.0\n"
printf "${G}    Finished${R} \`test\` profile [unoptimized + debuginfo] target(s) in 1.84s\n"
printf "${G}     Running${R} unittests src/main.rs\n\n"
printf "running 2 tests\n"
printf "test parse::tests::durations ... ${G}ok${R}\n"
printf "test report::tests::hours_and_minutes ... ${G}ok${R}\n\n"
printf "test result: ${G}ok${R}. 2 passed; 0 failed; 0 ignored; finished in 0.00s\n\n"
prompt "ls"
CLICOLOR=1 CLICOLOR_FORCE=1 ls -G 2>/dev/null || ls --color=always
printf "${C}tally${R} ${M}main${R} ${B}❯${R} "
sleep 30
"#;

