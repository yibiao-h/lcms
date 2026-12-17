"""Trace both revisions with identical C-parity cases in disposable trees.

Run from a full checkout with reference/lcms2 initialized. No instrumentation
is linked into the timed binary. The probes are specific to these two commits.
"""
import csv
import platform
import subprocess
import tempfile
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
REVISIONS = {
    "pre": "796beab461ad7face85ce98bb245f2ba1b9b5780",
    "post": "b415c3c36ab260130aa5b1ec597f7793dfff6865",
}
SUITES = [
    ("clut", "packed_integer_format_matrix_matches_c", 776, 324),
    ("p3", "packed_matrix_shaper8_cross_format_and_alpha_match_c", 208, 72),
    ("trc", "packed_per_channel_curves_match_c", 208, 144),
]
TEST = "rust/crates/lcms/tests/c_parity_xform_matrix.rs"


def prepare(work, version):
    root = work / version
    root.mkdir()
    archive = root / "source.tar"
    with archive.open("wb") as file:
        subprocess.run(
            ["git", "archive", REVISIONS[version], "rust", "LICENSE*"],
            cwd=ROOT, check=True, stdout=file,
        )
    subprocess.run(["tar", "-xf", archive], cwd=root, check=True)
    (root / "reference").symlink_to(ROOT / "reference", target_is_directory=True)
    cases = subprocess.check_output(
        ["git", "show", REVISIONS["post"] + ":" + TEST], cwd=ROOT, text=True
    )
    at = cases.index("    plan.apply_strided(")
    log = '    eprintln!("PAIR {:x} {:x} {:x}", src_format.code(), dst_format.code(), flags);\n'
    (root / TEST).write_text(cases[:at] + log + cases[at:])
    path = root / "rust/crates/lcms/src/xform.rs"
    source = path.read_text()
    if version == "pre":
        for entry, route in [
            ("apply_packed_gray8(p,", "gray8"),
            ("return apply_packed_rgb_clut(", "3D"),
            ("return apply_packed_cmyk_clut(", "4D"),
            ("return run(\n                        grid,", "gray16"),
            ("archmage::attuned!(packed_mat_shaper8_run(", "matrix"),
        ]:
            assert source.count(entry) == 1
            source = source.replace(entry, f'eprintln!("ROUTE {route}");\n            ' + entry)
    else:
        entry = "if let (Some(kernel), Some(lut)) = (&self.packed, &self.lut) {"
        assert source.count(entry) == 1
        source = source.replace(entry, entry + '''
            eprintln!("ROUTE {}", match kernel {
                Prepared::Gray8(_) => "gray8", Prepared::Gray16(_) => "gray16",
                Prepared::Matrix(_) => "matrix", Prepared::Curves(_) => "curves",
                Prepared::Clut(_) => if t_channels(self.input_format) == 3 { "3D" } else { "4D" },
            });''')
    path.write_text(source)
    return root / "rust"


def trace(work, rust, suite, test, count, pairs, version):
    result = subprocess.run(
        ["cargo", "test", "--locked", "--target-dir", work / "target", "-p", "lcms",
         "--features", "little-cms-api,lcms2-api", "--test", "c_parity_xform_matrix",
         test, "--", "--exact", "--nocapture"],
        cwd=rust, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
    )
    if result.returncode:
        raise SystemExit(result.stdout)
    cases = []
    for line in result.stdout.splitlines():
        if line.startswith("PAIR "):
            cases.append(line.split()[1:] + ["other"])
        if line.startswith("ROUTE "):
            assert cases[-1][-1] == "other"
            cases[-1][-1] = line.split()[1]
    assert len(cases) == count
    groups = defaultdict(set)
    for source, destination, flags, route in cases:
        groups[source, destination].add(route)
    assert len(groups) == pairs and all(len(group) == 1 for group in groups.values())
    routes = Counter(next(iter(group)) for group in groups.values())
    if version == "post":
        assert "other" not in routes
    print(version, suite, count, "C matches,", pairs, "format pairs", dict(routes))
    with open(f"routes-{suite}-{version}.csv", "x", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["input_code_hex", "output_code_hex", "flags_hex", "kernel"])
        writer.writerows(cases)


def main():
    assert platform.machine() in ("arm64", "aarch64")
    assert (ROOT / "reference/lcms2/src/cmsxform.c").is_file()
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        for version in REVISIONS:
            rust = prepare(work, version)
            for spec in SUITES:
                trace(work, rust, *spec, version)


if __name__ == "__main__":
    main()
