//! Ratchets: counts of things the architecture wants fewer of. Each may fall
//! but not rise, so a regression fails here and an improvement is locked in by
//! lowering the number. Only production code is counted: test files, `tests/`,
//! `examples/`, `benches/`, `build.rs` and everything from `#[cfg(test)] mod tests`
//! on are skipped.
//!
//! 1. Mutable process-wide state (docs/ARCHITECTURE.md, "What commands remember").
//! 2. `Result<_, String>` errors, per crate.
//! 3. Long functions.
//! 4. The number of top-level fields of `AppState`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn collect(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

/// A production source file: its path from the repository root (forward
/// slashes) and its text up to the inline test module.
struct Source {
    path: String,
    text: String,
}

fn production_sources() -> Vec<Source> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    collect(&root.join("crates"), &mut files);
    let mut out = Vec::new();
    for file in files {
        let path = file
            .strip_prefix(&root)
            .unwrap_or(&file)
            .to_string_lossy()
            .replace('\\', "/");
        let path = path.trim_start_matches("../../").to_owned();
        let name = path.rsplit('/').next().unwrap_or("");
        let is_test = ["/tests/", "/examples/", "/benches/", "/target/"]
            .iter()
            .any(|part| path.contains(part))
            || name.ends_with("tests.rs")
            || name.starts_with("test")
            || name == "build.rs"
            || path.contains("_tests/");
        if is_test {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let end = text
            .find("#[cfg(test)]\nmod tests")
            .or_else(|| text.find("#[cfg(test)]\r\nmod tests"))
            .unwrap_or(text.len());
        out.push(Source {
            path,
            text: text[..end].to_owned(),
        });
    }
    assert!(out.len() > 100, "found the source tree");
    out
}

fn crate_of(path: &str) -> &str {
    path.split('/').nth(1).unwrap_or("")
}

// ---------------------------------------------------------------------------
// 1. Mutable process-wide state
// ---------------------------------------------------------------------------

/// Files allowed to hold mutable process-wide state (a `static` of `Mutex`,
/// `RwLock`, an atomic or `Once`, or a `thread_local!`), and how many each.
/// Build-once `OnceLock` tables are fine and are not counted. A new entry
/// needs a reason in docs/ARCHITECTURE.md ("What commands remember").
const MUTABLE_STATE: &[(&str, usize)] = &[
    ("crates/loricad-app/src/clipboard/autocad.rs", 1),
    ("crates/loricad-app/src/recovery.rs", 1),
    ("crates/loricad-app/src/window_memory.rs", 1),
    ("crates/loricad-canvas/src/view/hatch_paint.rs", 1),
    ("crates/loricad-canvas/src/view/text_paint.rs", 1),
    ("crates/loricad-canvas/src/view/text_raster.rs", 1),
    ("crates/loricad-commands/src/session.rs", 1),
    ("crates/loricad-core/src/dimension.rs", 1),
    ("crates/loricad-core/src/text/memo.rs", 1),
    ("crates/loricad-files/src/lib.rs", 1),
    ("crates/loricad-files/src/plot_picture.rs", 1),
];

/// Counts declarations of mutable process-wide state in `text`: a `static`
/// whose type names `Mutex`, `RwLock`, `Atomic*` or `Once` (not `OnceLock`),
/// and each `thread_local!`. A `OnceLock` that wraps a `Mutex` in a named type
/// is not seen.
fn mutable_state(text: &str) -> usize {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .iter()
        .enumerate()
        .filter(|&(i, line)| {
            let line = line.trim_start();
            if line.starts_with("//") || (i > 0 && lines[i - 1].trim() == "#[cfg(test)]") {
                return false;
            }
            if line.starts_with("thread_local!") {
                return true;
            }
            let Some(rest) = line
                .strip_prefix("pub static ")
                .or_else(|| line.strip_prefix("pub(crate) static "))
                .or_else(|| line.strip_prefix("static "))
            else {
                return false;
            };
            let Some((_, ty)) = rest.split_once(':') else {
                return false;
            };
            let ty = ty.split('=').next().unwrap_or(ty);
            ty.contains("Mutex")
                || ty.contains("RwLock")
                || ty.contains("Atomic")
                || ty.replace("OnceLock", "").contains("Once")
        })
        .count()
}

#[test]
fn mutable_global_state_is_the_listed_state() {
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    for source in production_sources() {
        let n = mutable_state(&source.text);
        if n > 0 {
            found.insert(source.path, n);
        }
    }
    let mut problems = Vec::new();
    for (path, n) in &found {
        match MUTABLE_STATE.iter().find(|(p, _)| p == path) {
            None => problems.push(format!(
                "{path}: {n} new mutable static(s); use a OnceLock table or pass the state in"
            )),
            Some(&(_, allowed)) if *n > allowed => {
                problems.push(format!("{path}: {n} mutable statics (allowed {allowed})"));
            }
            Some(&(_, allowed)) if *n < allowed => {
                problems.push(format!(
                    "{path}: only {n} left, lower its allowance from {allowed}"
                ));
            }
            Some(_) => {}
        }
    }
    for (path, _) in MUTABLE_STATE {
        if !found.contains_key(*path) {
            problems.push(format!("{path}: none left, remove it from MUTABLE_STATE"));
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

// ---------------------------------------------------------------------------
// 2. `Result<_, String>` errors
// ---------------------------------------------------------------------------

/// Most `-> Result<_, String>` signatures allowed per crate (single-line
/// signatures only). Lower these as the errors become typed.
const STRING_ERRORS: &[(&str, usize)] = &[
    ("loricad-app", 63),
    ("loricad-commands", 5),
    ("loricad-content", 4),
    ("loricad-core", 12),
    ("loricad-dwg", 1),
    ("loricad-files", 1),
    ("loricad-ui", 4),
];

#[test]
fn string_errors_do_not_increase() {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let sources = production_sources();
    for source in &sources {
        let n = source
            .text
            .lines()
            .filter(|l| l.contains("-> Result<") && l.contains(", String>"))
            .count();
        if n > 0 {
            *counts.entry(crate_of(&source.path)).or_default() += n;
        }
    }
    let mut problems = Vec::new();
    for (name, n) in &counts {
        let allowed = STRING_ERRORS
            .iter()
            .find(|(c, _)| c == name)
            .map_or(0, |&(_, a)| a);
        if *n != allowed {
            problems.push(format!("{name}: {n} String errors, allowed {allowed}"));
        }
    }
    for (name, allowed) in STRING_ERRORS {
        if *allowed > 0 && !counts.contains_key(name) {
            problems.push(format!("{name}: none left, set its allowance to 0"));
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

// ---------------------------------------------------------------------------
// 3. Long functions
// ---------------------------------------------------------------------------

/// Most functions allowed over 150 and over 200 lines. Lower them as long
/// functions are split.
const OVER_150: usize = 32;
const OVER_200: usize = 13;

/// Length in lines of each function in `text`, found by indentation: a `fn`
/// line that opens a body, closed by the next `}` at the same indent. This
/// relies on rustfmt layout, which CI checks.
fn function_lengths(text: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (start, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let mut words = trimmed.split_whitespace();
        let mut word = words.next();
        while matches!(
            word,
            Some("pub" | "const" | "async" | "unsafe" | "extern" | "default")
        ) || word.is_some_and(|w| w.starts_with("pub(") || w.starts_with("extern"))
        {
            word = words.next();
        }
        if word != Some("fn") {
            continue;
        }
        // The signature ends at the first line ending in `{` (a body) or `;`.
        let mut open = None;
        for (i, l) in lines.iter().enumerate().skip(start) {
            let l = l.trim_end();
            if l.ends_with('{') {
                open = Some(i);
                break;
            }
            if l.ends_with(';') || i > start + 40 {
                break;
            }
        }
        let Some(open) = open else {
            continue;
        };
        let close = format!("{}}}", " ".repeat(indent));
        let end = lines.iter().enumerate().skip(open).find(|(_, l)| {
            let l = l.trim_end();
            l == close || l == format!("{close};") || l.starts_with(&format!("{close} "))
        });
        if let Some((end, _)) = end {
            out.push((start + 1, end - start + 1));
        }
    }
    out
}

#[test]
fn long_functions_do_not_increase() {
    let mut over_150 = Vec::new();
    let mut over_200 = 0;
    for source in production_sources() {
        for (line, len) in function_lengths(&source.text) {
            if len > 150 {
                over_150.push(format!("{}:{line} ({len} lines)", source.path));
            }
            if len > 200 {
                over_200 += 1;
            }
        }
    }
    let mut problems = Vec::new();
    if over_200 != OVER_200 {
        problems.push(format!(
            "{over_200} functions over 200 lines, allowed {OVER_200}"
        ));
    }
    if over_150.len() != OVER_150 {
        problems.push(format!(
            "{} functions over 150 lines, allowed {OVER_150}",
            over_150.len()
        ));
    }
    assert!(
        problems.is_empty(),
        "\n{}\nover 150 lines:\n{}",
        problems.join("\n"),
        over_150.join("\n")
    );
}

// ---------------------------------------------------------------------------
// 4. `AppState` fields
// ---------------------------------------------------------------------------

/// Most top-level fields `AppState` may have. It is the app's god object: new
/// state goes in an area struct (`CommandDialogs` for a dialog a command opens,
/// `CommandDefaults` for what a command remembers), not a new field. Lower
/// the number when fields move out.
const APP_STATE_FIELDS: usize = 43;

/// The fields of `pub struct AppState`: lines indented four spaces that start
/// a `name:` (with or without `pub`).
fn app_state_fields(text: &str) -> usize {
    text.lines()
        .skip_while(|line| !line.starts_with("pub struct AppState {"))
        .skip(1)
        .take_while(|line| *line != "}")
        .filter(|line| {
            let Some(rest) = line.strip_prefix("    ") else {
                return false;
            };
            let rest = rest
                .strip_prefix("pub(crate) ")
                .or_else(|| rest.strip_prefix("pub "))
                .unwrap_or(rest);
            let name = rest.split(':').next().unwrap_or("");
            rest.contains(':')
                && !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
        .count()
}

#[test]
fn app_state_does_not_gain_fields() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/state.rs");
    let text = fs::read_to_string(path).expect("state.rs");
    let n = app_state_fields(&text);
    assert!(
        n <= APP_STATE_FIELDS,
        "AppState has {n} fields (allowed {APP_STATE_FIELDS}): put new state in CommandDialogs, \
         CommandDefaults or another area struct"
    );
    assert!(
        n >= APP_STATE_FIELDS,
        "AppState has only {n} fields: lower APP_STATE_FIELDS from {APP_STATE_FIELDS}"
    );
}
