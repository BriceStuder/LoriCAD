#![allow(clippy::print_stdout, clippy::print_stderr, clippy::unwrap_used)] // a command-line tool
//! The benchmarks CI keeps: small, fixed pieces of work whose cost is
//! counted in instructions under valgrind and compared with the counts kept
//! in `baseline.json` (`scripts/bench_ci.py` does the counting).
//!
//! Instructions, not time: a shared CI machine's timings wander by tens of
//! percent from run to run, while the instructions a piece of work takes are
//! the same to well under one percent. Only the work inside [`bench_ci_measured`] is
//! counted (`--toggle-collect`), so building the drawing is left out.
//!
//! Run alone it times each case instead, which is useful on its own machine:
//!   cargo run --release -p loricad-app --example bench_ci [case]

#[path = "../bench_features/scenes.rs"]
#[allow(dead_code)]
mod scenes;
mod setup;

use std::time::Instant;

/// The one place the counted work runs. Its name is what the script asks
/// callgrind to count inside, so keep it, and keep it out of line.
#[inline(never)]
fn bench_ci_measured(work: &mut dyn FnMut()) {
    work();
}

fn main() {
    if cfg!(debug_assertions) {
        eprintln!("warning: debug build; numbers are not meaningful. Use --release.");
    }
    let wanted = std::env::args().nth(1);
    if wanted.as_deref() == Some("--list") {
        for (name, _) in setup::CASES {
            println!("{name}");
        }
        return;
    }
    let mut ran = false;
    for (name, make) in setup::CASES {
        if wanted.as_deref().is_some_and(|w| w != *name) {
            continue;
        }
        ran = true;
        let mut work = make();
        let start = Instant::now();
        bench_ci_measured(&mut *work);
        println!("{name:<28} {:>9.2} ms", start.elapsed().as_secs_f64() * 1e3);
    }
    if !ran {
        eprintln!(
            "no case named {}; --list gives them",
            wanted.unwrap_or_default()
        );
        std::process::exit(2);
    }
}
