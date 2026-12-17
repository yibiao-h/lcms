"""Replay one 4,096-pixel call per public fixture, outside the timing run."""
import csv
import os
import platform
import shutil
import subprocess
import tempfile
from collections import Counter
from pathlib import Path

from trace_layouts import ROOT, REVISIONS, prepare


def trace(work, version):
    rust = prepare(work, version)
    path = rust / "crates/lcms/src/math_zen_simd.rs"
    source = path.read_text()
    start = source.index("    attuned!(run_stage_chain(")
    end = source.index("\n}", start)
    source = source[:start] + "    let handled = " + source[start:end] + """;
    if handled {
        let name = if chain.ink.is_some() { "cie-ink" } else { "cie" };
        eprintln!("ROUTE {name}");
    }
    handled""" + source[end:]
    path.write_text(source)

    # Each run instruments only the path dependency. Both git and registry
    # baselines remain unmodified, as does the C reference.
    harness = rust / "bench/packed-clut"
    (harness / "src").mkdir(parents=True)
    for name in ["Cargo.lock", "Cargo.toml", "src/main.rs", "src/load.rs"]:
        shutil.copyfile(ROOT / "rust/bench/packed-clut" / name, harness / name)
    main = harness / "src/main.rs"
    source = main.read_text()
    for original, replacement in [
        ("const PIXELS: usize = 1 << 20;", "const PIXELS: usize = 4096;"),
        ("const LOOPS: usize = 4;", "const LOOPS: usize = 1;"),
        ("    let mut seed =", '    eprintln!("CASE {name}");\n    let mut seed ='),
    ]:
        assert source.count(original) == 1
        source = source.replace(original, replacement)
    main.write_text(source)
    env = dict(os.environ, LCMS_BENCH_SMOKE="1")
    env.pop("LCMS_BENCH_IDLE", None)
    result = subprocess.run(
        ["cargo", "run", "--release", "--locked", "--target-dir", work / "target"],
        cwd=harness, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True, env=env,
    )
    if result.returncode:
        raise SystemExit(result.stderr)
    records = {}
    for line in result.stderr.splitlines():
        if line.startswith("CASE "):
            case = line.split()[1]
            assert case not in records
            records[case] = "other"
        if line.startswith("ROUTE "):
            assert records[case] == "other"
            records[case] = line.split()[1]
    assert len(records) == 65
    print(version, dict(Counter(records.values())), flush=True)
    return records


def main():
    assert platform.machine() in ("arm64", "aarch64")
    with tempfile.TemporaryDirectory() as tmp:
        previous, current = [trace(Path(tmp), v) for v in REVISIONS]
    assert previous.keys() == current.keys()
    with open("sample-routes.csv", "x", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["case", "previous", "current"])
        for case, route in current.items():
            writer.writerow([case, previous[case], route])


if __name__ == "__main__":
    main()
