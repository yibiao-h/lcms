# Gray16 and packed RGB matrix benchmarks

These single-threaded measurements compare [the previous PR head](https://github.com/yibiao-h/lcms/commit/c2bb997b053a689d78f8707fa237b118ce0b3a57) with [the three new optimizations](https://github.com/yibiao-h/lcms/commit/4b8d807a6044f347508664f1eb540a28d9d44833). Both revisions are pinned in Cargo.lock. The benchmark also builds regular C Little CMS 2.20 and Rust `lcms` 0.1.2 from crates.io. All three `lcms` builds use `Plan`, the same features and reusable scratch. The library workspace has no dependency on this benchmark.

## Reproduction

Run these commands from the repository root on this branch with Rust, a C compiler and Python 3.9 or later.

```sh
cd rust/bench/matrix-gray
LCMS_BENCH_IDLE=1 LCMS_BENCH_STEADY=1 cargo run --locked --release > results.csv
python3 summary.py results.csv

LCMS_BENCH_IDLE=1 LCMS_BENCH_STEADY=1 cargo run --locked --release --features compare-mox,long-samples > mox.csv
python3 summary.py mox.csv

cargo run --locked --release --example first_use > first-use.csv
python3 summary.py first-use.csv
```

Set `LCMS_BENCH_SMOKE=1` for one correctness round per case. The timing summary requires 12 complete rounds per case. The separate first-use example always records all 18 pairs. The host load filter is specific to macOS. All conversion tables show nanoseconds per pixel, with lower values indicating less time.

## Default conversions

Each result buffer must match C byte for byte. Speedup is the previous PR median divided by the new PR median. The fourth engine is the released Rust crate. The RGB8 to RGB16 row controls for preserving the existing 16-bit output lookup.

| Case | C 2.20 | Released | Previous | New | Speedup |
|---|---:|---:|---:|---:|---:|
| Gray16-CMYK16 | 2.761 | 3.086 | 1.231 | 0.480 | 2.57× |
| Gray16-CMY16 | 3.001 | 3.493 | 1.422 | 0.534 | 2.67× |
| Gray16-RGB8 | 3.262 | 4.483 | 2.281 | 0.486 | 4.69× |
| Gray16-RGB16 | 2.965 | 3.454 | 1.515 | 0.537 | 2.82× |
| P3-sRGB8 | 3.962 | 1.148 | 1.022 | 0.815 | 1.25× |
| P3-sRGBA8+A | 6.146 | 1.153 | 1.176 | 0.952 | 1.24× |
| P3-ARGB8-BGRA8+A | 4.479 | 6.214 | 1.149 | 0.961 | 1.20× |
| sRGB-P3-8 | 3.965 | 1.167 | 1.026 | 0.812 | 1.26× |
| Adobe-sRGB8 | 3.905 | 1.077 | 1.028 | 0.811 | 1.27× |
| P3-RGB8-sRGB16 | 3.292 | 3.606 | 0.932 | 0.930 | 1.00× |

## Optional direct RGB16

The fourth engine uses `PlanOptions::direct_rgb16(true)`. This setting can change output and is disabled by default. Speedup compares the new default with this option. Both default Rust paths must still match regular C byte for byte. Direct output is checked for stability after every timed sample. A separate C transform with `NO_OPTIMIZE` and the same native word formats supplies the accuracy reference. The table reports mean absolute error and maximum error in 16-bit color codes. Copied alpha must match exactly.

| Case | C 2.20 | Previous | New default | Direct | Speedup | Default MAE / max | Direct MAE / max |
|---|---:|---:|---:|---:|---:|---:|---:|
| P3-sRGB16 | 14.993 | 2.511 | 2.505 | 1.788 | 1.40× | 13.593 / 2707 | 0.00408 / 1 |
| P3-sRGBA16+A | 17.469 | 2.760 | 2.773 | 1.984 | 1.40× | 13.524 / 2815 | 0.00412 / 1 |
| sRGB-P3-16 | 14.956 | 2.509 | 2.499 | 1.634 | 1.53× | 1.431 / 51 | 0.00510 / 1 |
| Adobe-sRGB16 | 14.956 | 2.506 | 2.493 | 1.753 | 1.42× | 12.626 / 4183 | 0.00414 / 1 |

## Same-depth comparison with moxcms 0.9.3

The optional `compare-mox` feature replaces the timed C slot with moxcms. Regular C still verifies the two default paths byte for byte. This separate run uses the same public profiles, inputs, relative colorimetric intent, batch size, warmups, ordering and filters. Black point compensation is omitted from the Little CMS flags in this run. The `lcms` and C plans retain high-resolution precalculation and disabled single-pixel caching. moxcms uses its defaults apart from the intent. These settings align the workload while allowing each library to choose its own algorithm. Mixed depths, channel swaps and printer-profile targets are outside this comparison.

The `long-samples` feature times 16 passes per sample for all four engines. In an earlier run with aggregate host counters, four-pass samples of fast transforms sometimes triggered hundreds of whole-round retries. Longer samples reduce the effects of coarse host CPU counters. Neither acceptance threshold nor batch size changes.

The `mox/x` ratio is moxcms time divided by the new default for Gray16 and RGB8, or by direct time for RGB16. Ratios below 1 favor moxcms. Errors show the mean absolute deviation and maximum deviation from unoptimized C at the native output depth. All copied alpha values are checked. The program also checks each moxcms output against its untimed result after every sample.

| Case | moxcms | Previous | Default | Direct | mox/x | Paired P10–P90 | Wins | moxcms MAE / max | Default MAE / max | Direct MAE / max |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Gray16-RGB16 | 0.382 | 1.474 | 0.555 | — | 0.69× | 0.65–0.74× | 0/12 | 0.71528 / 7 | 3.37654 / 68 | — |
| P3-sRGB8 | 0.722 | 1.087 | 0.841 | — | 0.86× | 0.82–0.88× | 0/12 | 0.03287 / 1 | 0.00885 / 1 | — |
| P3-sRGBA8+A | 0.717 | 1.226 | 0.967 | — | 0.74× | 0.71–0.77× | 0/12 | 0.03259 / 1 | 0.00883 / 1 | — |
| sRGB-P3-8 | 0.722 | 1.088 | 0.841 | — | 0.86× | 0.83–0.87× | 0/12 | 0.04069 / 1 | 0.00889 / 1 | — |
| Adobe-sRGB8 | 0.718 | 1.077 | 0.840 | — | 0.85× | 0.85–0.87× | 0/12 | 0.04119 / 1 | 0.01199 / 1 | — |
| P3-sRGB16 | 2.076 | 2.504 | 2.496 | 1.791 | 1.16× | 1.12–1.18× | 12/12 | 0.62500 / 22 | 13.59257 / 2,707 | 0.00408 / 1 |
| P3-sRGBA16+A | 2.131 | 2.758 | 2.759 | 2.057 | 1.04× | 1.03–1.05× | 12/12 | 0.62617 / 23 | 13.52405 / 2,815 | 0.00412 / 1 |
| sRGB-P3-16 | 2.243 | 2.494 | 2.500 | 1.671 | 1.34× | 1.30–1.36× | 12/12 | 0.68180 / 20 | 1.43144 / 51 | 0.00510 / 1 |
| Adobe-sRGB16 | 2.054 | 2.494 | 2.492 | 1.798 | 1.14× | 1.12–1.16× | 12/12 | 0.73830 / 22 | 12.62592 / 4,183 | 0.00414 / 1 |

[Raw moxcms comparison](apple-m6-mox.csv) with 108 accepted rounds and 17 whole-round retries. This run measures a separate set of transforms. Keep comparisons within each row. The [four-pass run](apple-m6-mox-short.csv) used `--features compare-mox` alone, with 42 retries across 108 accepted rounds. All errors agreed across the two runs. Results are kept separate.

## First pass with a fresh Gray16 plan

Each sample creates a fresh plan and scratch outside the timer. The timer covers the entire first pass, including any lazy expansion and all transform calls. Inputs cycle through the 65,536 possible words. Both results must match regular C byte for byte. The first two pairs warm up the code. The medians use the following 16 pairs in alternating order without load-based retries. The [raw file](apple-m6-first-use.csv) records total nanoseconds per pass. The table divides by the number of pixels.

| Case | Total pixels | Pixels per call | Previous | New | Previous / new |
|---|---:|---:|---:|---:|---:|
| Gray16-CMYK16 | 65,536 | 4,096 | 1.177 | 1.175 | 1.00× |
| Gray16-CMYK16 | 262,144 | 4,096 | 1.176 | 1.177 | 1.00× |
| Gray16-CMYK16 | 266,240 | 4,096 | 1.206 | 1.722 | 0.70× |
| Gray16-CMYK16 | 524,288 | 4,096 | 1.179 | 1.148 | 1.03× |
| Gray16-CMYK16 | 1,048,576 | 4,096 | 1.177 | 0.849 | 1.39× |
| Gray16-CMYK16 | 262,144 | 262,144 | 1.179 | 1.079 | 1.09× |
| Gray16-CMYK16 | 1,048,576 | 1,048,576 | 1.177 | 0.676 | 1.74× |
| Gray16-RGB8 | 65,536 | 4,096 | 2.186 | 2.187 | 1.00× |
| Gray16-RGB8 | 262,144 | 4,096 | 2.174 | 2.174 | 1.00× |
| Gray16-RGB8 | 266,240 | 4,096 | 2.177 | 2.852 | 0.76× |
| Gray16-RGB8 | 524,288 | 4,096 | 2.176 | 1.719 | 1.27× |
| Gray16-RGB8 | 1,048,576 | 4,096 | 2.182 | 1.136 | 1.92× |
| Gray16-RGB8 | 262,144 | 262,144 | 2.176 | 1.247 | 1.74× |
| Gray16-RGB8 | 1,048,576 | 1,048,576 | 2.183 | 0.724 | 3.01× |

A single call of at least 262,144 pixels expands the table immediately. With smaller calls, expansion starts on the first call after the plan has already served at least 262,144 pixels. Stopping just after that threshold can cost time. A reused plan shares the table across scratch instances.

## Measurement details

- Apple M6, native ARM64, macOS 27.2.1, rustc 1.100.1. Each transform processes 1,048,576 deterministic pseudorandom pixels. Each main sample includes four full passes in blocks of 4,096 pixels. Timing excludes input generation, allocation, linking, validation and the three warmup rounds. The Gray16 table is warm. Short calls and first use can have different costs.
- The repository supplies `graylcms2.icc` and `lcms2cmyk.icc`. The CMY target derives from the synthetic three-channel LUT in the C parity tests. Display P3 and Adobe RGB use the same public test helpers. The sRGB profile is the serialized built-in profile. No private image or profile files are required.
- The main comparison uses relative colorimetric intent, black point compensation, high-resolution precalculation and disabled one-pixel caching. The direct mode keeps a matrix for eligible profiles, so no 3D CLUT is sampled there. `+A` enables `COPY_ALPHA`. All engines see identical profiles, pixel buffers and source depth.
- Each engine occupies each position three times over 12 accepted rounds. The four orders also balance immediate predecessors. `LCMS_BENCH_IDLE` retries the whole round in the same order if thread CPU time falls below 98% of wall time for any engine, estimated other host load exceeds 20% of capacity or the CPU counters do not advance.
- The [main run](apple-m6.csv) retained 168 rounds and retried 112. `LCMS_BENCH_STEADY` times an independent integer loop before and after each backend, outside the conversion timer. A probe taking more than 125% of the fastest probe seen for that case retries the entire round. The final harness sums per-core CPU counters and pauses for 100 ms after every fifth failed attempt. The moxcms run uses the same checks.
- Two earlier runs at [`57ae62fa`](https://github.com/yibiao-h/lcms/commit/57ae62faa57f127cb21cbb4317d7c55ffa16d53c) predate the layout dispatch fix. The [initial run](apple-m6-57ae62f-initial.csv) used the idle filter alone (344 retries). The [repeat](apple-m6-57ae62f.csv) also enabled the speed probe (1,477 retries). Both used aggregate CPU counters and waited 250 ms and 100 ms per retry, respectively. Each has 168 accepted rounds. Neither is pooled with the new measurements.
- The summary reports the ratio of medians as `speed`, the median of per-round ratios as `paired` and the control median divided by the tested candidate as `C/x` or `mox/x`. The P10–P90 interval and win count use paired control-to-candidate ratios. A win means the candidate took less time. The descriptive results apply to this CPU and these fixtures. Timings have no bearing on printer, screening or I/O throughput.

### Repeatability

A [second fully guarded run](apple-m6-repeat.csv) of the main cases used the same binary, library revisions and workload. It retained 168 rounds and retried 47 whole rounds. Gray16 speedups were 2.29–4.80×, RGB8 to byte output 1.24–1.28× and direct RGB16 versus the current default 1.36–1.50×. The RGB8 to RGB16 control measured 1.07×. The main tables above use the first complete run with both guards, without pooling across executions.

At the earlier revision, two extra four-pass runs stopped under persistent load (32/168 main rounds and 59/108 moxcms rounds). Both are excluded in full.

## Consumer size

The [same minimal consumer](../packed-clut/footprint) with thin LTO and one codegen unit grew from 1,614,800 to 1,640,672 bytes (+1.60%). Its `__text` section changed by +28,032 bytes. The program uses the default API. The final code size depends on the linker and the caller. Per-plan lookup tables are allocated at run time.

To reproduce, use the [footprint instructions](../packed-clut/README.md#consumer-size-and-rebuild-cost) with `c2bb997b053a689d78f8707fa237b118ce0b3a57` and `4b8d807a6044f347508664f1eb540a28d9d44833`. With dependencies cached, the median rebuild of library and consumer took 11.57 s and 12.25 s across four pairs in alternating order after one warmup per revision. The [eight samples](footprint.csv) include output hashes for the RGB8 and Gray16 inputs. For the Gray16 check use `graylcms2.icc` and input format `3000a`.

## Windows x64 code generation

The dispatch change between `57ae62fa` and `4b8d807a` moves layout selection ahead of SIMD dispatch. The v3 kernels now retain their target features. This static inspection counts calls to `___simd_inner` and selected vector instructions across all specializations. It measures neither executed instruction counts nor x64 throughput.

| Layout family | v3 kernels | Helper sites before | Helper sites after | Selected instructions after |
|---|---:|---:|---:|---|
| RGB8 | 8 | 92 | 0 | 80 `vpaddd`, 40 `vpsrad`, 36 `vpackusdw` |
| RGB16 | 4 | 224 | 0 | 20 `vmulpd`, 20 `vaddpd`, 40 `vfmadd231pd` |

The [inspection script](codegen.py) expects the symbol names and assembly syntax emitted by rustc 1.100.1 for `x86_64-pc-windows-msvc`. With that Rust target installed and the two commits available locally, run from `rust/bench/matrix-gray` in a checkout of this fork.

```sh
set -eu
root=$(git rev-parse --show-toplevel)
scratch=$(mktemp -d)
matrix_assembly() {
    version=$1
    dir="$scratch/$version"
    mkdir -p "$dir"
    git -C "$root" archive "$version" rust 'LICENSE*' | tar -xf - -C "$dir"
    (
        cd "$dir/rust"
        cargo rustc --locked --release --target-dir "$dir/target" \
            --target x86_64-pc-windows-msvc -p lcms --lib \
            --features little-cms-api,lcms2-api -- --emit=asm
    )
    find "$dir/target" -name 'lcms*.s' -print
}
before=$(matrix_assembly 57ae62faa57f127cb21cbb4317d7c55ffa16d53c)
after=$(matrix_assembly 4b8d807a6044f347508664f1eb540a28d9d44833)
python3 codegen.py "$before" "$after"
```
