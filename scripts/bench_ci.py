#!/usr/bin/env python3
"""Count the instructions each `bench_ci` case takes and compare them with
the counts kept in `crates/loricad-app/examples/bench_ci/baseline.json`.

Linux only: it runs each case under valgrind's callgrind, counting only
inside `bench_ci_measured` (so the drawing a case builds first is left out).

    python3 scripts/bench_ci.py                 # compare; exit 1 on a slowdown
    python3 scripts/bench_ci.py --bless         # keep these counts as the baseline
    python3 scripts/bench_ci.py --toolchain     # print the Rust the counts were made with

A case fails when it takes more than THRESHOLD more instructions than kept.
One that takes more than THRESHOLD fewer is reported so the baseline can be
blessed down (otherwise a later slowdown would hide in the gain). A case with
no kept count is reported and passes, so a new case's first run gives its
number. The counts are written to `--out` as well, for blessing from a CI
run: download that file and copy it over the baseline.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = ROOT / "crates" / "loricad-app" / "examples" / "bench_ci" / "baseline.json"
BINARY = ROOT / "target" / "release" / "examples" / "bench_ci"
# Fails above this; the counts of one case move by well under 1% from run
# to run (hash seeds, thread timing), so this leaves room and still catches
# a real slowdown of one area.
THRESHOLD = 0.10


def count(binary: Path, case: str) -> int:
    """The instructions `case` takes inside `bench_ci_measured`."""
    with tempfile.TemporaryDirectory() as scratch:
        out = Path(scratch) / "callgrind.out"
        subprocess.run(
            [
                "valgrind",
                "--tool=callgrind",
                "--toggle-collect=*bench_ci_measured*",
                f"--callgrind-out-file={out}",
                str(binary),
                case,
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        text = out.read_text()
    found = re.search(r"^totals:\s*(\d+)", text, re.M) or re.search(
        r"^summary:\s*(\d+)", text, re.M
    )
    if not found:
        raise SystemExit(f"{case}: no instruction count in callgrind's output")
    return int(found.group(1))


def rustc_version() -> str:
    out = subprocess.run(["rustc", "--version"], capture_output=True, text=True, check=True)
    return out.stdout.split()[1]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--bless", action="store_true", help="keep these counts")
    parser.add_argument("--toolchain", action="store_true", help="print the kept Rust version")
    parser.add_argument("--binary", type=Path, default=BINARY)
    parser.add_argument("--out", type=Path, help="write the counts here too")
    args = parser.parse_args()

    kept = json.loads(BASELINE.read_text()) if BASELINE.exists() else {}
    if args.toolchain:
        print(kept.get("rustc", "stable"))
        return 0

    listed = subprocess.run(
        [str(args.binary), "--list"], capture_output=True, text=True, check=True
    )
    cases = listed.stdout.split()
    counts = {case: count(args.binary, case) for case in cases}
    made = {"rustc": rustc_version(), "counts": counts}
    if args.out:
        args.out.write_text(json.dumps(made, indent=2) + "\n")
    if args.bless:
        BASELINE.write_text(json.dumps(made, indent=2) + "\n")
        print(f"kept {len(counts)} counts in {BASELINE.relative_to(ROOT)}")
        return 0

    if kept.get("rustc") not in (None, made["rustc"]):
        print(f"note: counts kept with Rust {kept['rustc']}, made with {made['rustc']}")
    rows, slower, faster = [], [], []
    for case, now in counts.items():
        before = kept.get("counts", {}).get(case)
        if before is None:
            rows.append((case, "-", f"{now:,}", "new"))
            continue
        change = now / before - 1.0
        verdict = "ok"
        if change > THRESHOLD:
            verdict = "SLOWER"
            slower.append(case)
        elif change < -THRESHOLD:
            verdict = "faster: bless"
            faster.append(case)
        rows.append((case, f"{before:,}", f"{now:,}", f"{change:+.1%} {verdict}"))
    gone = sorted(set(kept.get("counts", {})) - set(counts))

    table = ["| case | kept | now | change |", "|---|---:|---:|---|"]
    table += [f"| {a} | {b} | {c} | {d} |" for a, b, c, d in rows]
    table += [f"| {case} | kept | gone | bless to drop it |" for case in gone]
    report = "\n".join(table)
    print(report)
    print(json.dumps(made, indent=2))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as f:
            f.write("## Instruction counts\n\n" + report + "\n")
    if slower:
        print(f"\n{len(slower)} case(s) more than {THRESHOLD:.0%} slower: {', '.join(slower)}")
        print("If the cost is meant, bless the counts in the same change (see the script's notes).")
        return 1
    if faster:
        print(f"\n{len(faster)} case(s) more than {THRESHOLD:.0%} faster: bless the counts.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
