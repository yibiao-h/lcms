# Packed integer transforms on Apple Silicon

This standalone benchmark compares [`b415c3c3`](https://github.com/yibiao-h/lcms/commit/b415c3c36ab260130aa5b1ec597f7793dfff6865) with the previous PR head [`796beab4`](https://github.com/yibiao-h/lcms/commit/796beab461ad7face85ce98bb245f2ba1b9b5780), Rust `lcms` 0.1.2 from crates.io and regular C Little CMS 2.20 from `lcms2-sys` 4.2.0. The benchmark and its dependencies live outside the library workspace.

## Reproduce the timing run

Use a Rust toolchain, C compiler and Python 3.9 or newer. Run from the repository root on this branch. The optional host load filter is specific to macOS.

```sh
LCMS_BENCH_IDLE=1 cargo run --locked --release --manifest-path rust/bench/packed-clut/Cargo.toml > results.csv
python3 rust/bench/packed-clut/summary.py results.csv
```

Set `LCMS_BENCH_SMOKE=1` to run a single byte comparison per case without warmups. The summary script requires a complete timing run.

- Each case uses 1,048,576 deterministic pixels. Byte and word formats use pseudorandom bytes. Lab and XYZ use bounded triples of doubles. The four engines read identical serialized profiles and use relative colorimetric intent, black point compensation, high-resolution precalculation and no one-pixel cache. The three Rust builds use the same features, `Plan` and reusable scratch.
- The repository supplies `sRGBlcms2.icc`, `graylcms2.icc` and `lcms2cmyk.icc`. CMYK-to-CMYK uses the same profile at both ends. CMY uses the synthetic three-component LUT from the C-parity tests with its class, data space and tag changed for the selected direction. The other fixtures use a synthetic RGB LUT, built-in sRGB or D50 Lab/XYZ. These profiles exercise different pipelines. Performance also depends on the chosen profiles and input data.
- `P3` uses Display P3 to sRGB. `TRC` uses sRGB to a profile with the same primaries and three distinct output curves. `+A` enables `COPY_ALPHA`. Otherwise the destination extra channel keeps its initial zero. Separate tests use nonzero sentinels and padded rows.
- One thread makes four passes per sample in calls of 4,096 pixels. The timer covers only the conversion loop. Profile creation, input preparation, allocation and byte comparisons happen outside it. All four complete outputs must match the C reference after each timed sample.
- Three unrecorded warmups precede 12 accepted rounds. A four-order rotation balances positions and immediate predecessors. The macOS filter retries a complete round in the same order if any engine receives less than 98% thread CPU time, estimated other load exceeds 20% of host capacity or CPU counters do not advance. The CSV records the number of attempts including the accepted one.
- An initial run with large scheduling fluctuations was stopped after ten cases and excluded in full. The table uses a single complete run with 453 rejected attempts and 780 accepted rounds. No accepted samples were removed.

## Layout coverage

The same C-parity cases were run on both revisions with trace points at the selected integer kernels. The traces run in separate, disposable copies. With a full Git history and the reference submodule initialized, use a new empty directory for the trace CSVs.

```sh
git submodule update --init reference/lcms2
bench="$PWD/rust/bench/packed-clut"
out=$(mktemp -d)
(cd "$out" && python3 "$bench/trace_layouts.py")
(cd "$out" && python3 "$bench/trace_samples.py")
```

| Test pipeline | Previous pairs | Current pairs | Comparisons against C per revision |
|---|---:|---:|---:|
| Forced five-point CLUT | 58/324 | 324/324 | 776 |
| Display P3 matrix and shapers, two destinations | 16/72 | 72/72 | 208 |
| Independent RGB curves | 0/144 | 144/144 | 208 |

The three sets overlap. The counts describe the tested kernels in these fixtures. An earlier `other` route can include a separate fast path. Real transforms can use different pipelines for the same pair. The CLUT tests include cached and uncached calls. Pairs with an extra channel at both ends are also checked with alpha copying. Every comparison matched C byte for byte, including padding.

[The separate benchmark trace](sample-routes.csv) uses one 4,096-pixel call per case with the same serialized profile construction and flags as the timed run. It checks the output against C. The 57 integer cases reached a tracked kernel in 30 cases on the previous revision and all 57 on the current revision. All eight double-input cases retained their existing paths. Of the 27 additional cases, 26 were faster than the previous PR head. The median of their 27 speedup ratios was 5.99×. The exception was `TRCRGB16-RGB16` (+2.4% time). That group is a subset selected by execution path, so it does not describe the full benchmark.

## Consumer size and rebuild cost

The [minimal Plan consumer](footprint) selects both formats at runtime, keeping all eligible integer paths reachable. It uses the default features, thin LTO, a single codegen unit and separate target directories for each revision. With dependencies already built, each sample rebuilds only `lcms` and its consumer. Exclude the first build of each, then alternate their order for four pairs. The table reports medians over the four pairs in [footprint/apple-m6.csv](footprint/apple-m6.csv). A separate rebuild using the paths below produced identical code section sizes and output but slightly different file sizes (1,542,032 and 1,615,008 bytes). File layout, linker and machine load can affect these measurements.

| Version | Mach-O bytes | `__text` bytes | Wall seconds | CPU seconds |
|---|---:|---:|---:|---:|
| Previous | 1,542,096 | 1,071,796 | 10.00 | 11.88 |
| Current | 1,614,752 | 1,122,420 | 10.99 | 12.87 |
| Change | +4.71% | +4.72% | +9.91% | +8.35% |

A reproduction from the repository root can use disposable source trees. For each revision, first warm its dependencies with the command below. Touch `rust/crates/lcms/src/xform.rs` inside the disposable tree before each rebuild. `size -m` reports the `__text` section. Both binaries produce 32,768 identical bytes with SHA-256 `c35020473aed1b4642cd726cad727b63fff2824ad68cedd7ffb73c7cbd890479`.

```sh
set -eu
work=$(mktemp -d)
for rev in 796beab461ad7face85ce98bb245f2ba1b9b5780 b415c3c36ab260130aa5b1ec597f7793dfff6865
do
  dst="$work/$rev"
  mkdir -p "$dst"
  git archive "$rev" rust 'LICENSE*' | tar -xf - -C "$dst"
  mkdir -p "$dst/rust/bench/packed-clut/footprint"
  cp -R rust/bench/packed-clut/footprint/. "$dst/rust/bench/packed-clut/footprint/"
  (cd "$dst/rust" && cargo build --locked --release --target-dir "$dst/target" --manifest-path bench/packed-clut/footprint/Cargo.toml)
  bin="$dst/target/release/plan-footprint"
  size -m "$bin"
  wc -c "$bin"
  "$bin" "$dst/rust/sRGBlcms2.icc" "$dst/rust/lcms2cmyk.icc" 40019 60022 | shasum -a 256
done
```

## Transform-only measurements

Apple M6, native arm64, macOS 27.2.1, rustc 1.100.1. The four time columns show median ns/pixel, lower is faster. Each speedup is a baseline median divided by the current median. The final two columns show the inclusive 10th and 90th percentiles of the within-round ratios.

Of these 65 cases, 56 had a lower median time than the previous PR head. 37 took over 5% less time, 28 were within 5% and 0 took over 5% longer. The largest increases among the 9 slower cases were `Gray8-CMYK16` (+3.9%), `Gray8-RGB8` (+2.8%), `TRCRGB16-RGB16` (+2.4%). The current median was lower than C in 65/65 cases and lower than Rust 0.1.2 in 62/65. These are descriptive comparisons. Several short loops showed substantial variation even after load filtering. See the paired ranges before extrapolating a median.

| Transform | C 2.20 | Rust 0.1.2 | Previous | Current | vs C | vs Rust | vs previous | Paired vs C, P10–P90 | Paired vs previous, P10–P90 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| RGB8 → CMYK16 | 16.240 | 16.244 | 1.742 | 1.477 | 11.00× | 11.00× | 1.18× | 10.58–11.19× | 1.15–4.85× |
| RGBA8 → CMYK16 | 17.338 | 16.588 | 1.752 | 1.518 | 11.42× | 10.93× | 1.15× | 11.25–11.52× | 1.15–1.17× |
| CMYK8 → CMYK16 | 20.475 | 23.835 | 2.909 | 2.858 | 7.16× | 8.34× | 1.02× | 2.80–7.25× | 0.40–1.03× |
| RGB16 → CMYK16 | 15.474 | 15.402 | 2.259 | 2.304 | 6.72× | 6.69× | 0.98× | 2.36–8.66× | 0.35–0.99× |
| CMYK16 → CMYK16 | 20.271 | 22.097 | 4.039 | 3.685 | 5.50× | 6.00× | 1.10× | 5.44–5.56× | 1.09–1.25× |
| CMYK16 → RGB8 | 19.742 | 20.148 | 4.417 | 4.252 | 4.64× | 4.74× | 1.04× | 4.62–4.66× | 1.03–1.05× |
| CMYK8 → RGB8 | 20.480 | 21.440 | 3.012 | 3.068 | 6.67× | 6.99× | 0.98× | 6.59–8.24× | 0.97–0.99× |
| Gray8 → CMYK16 | 2.841 | 4.143 | 0.196 | 0.203 | 13.98× | 20.39× | 0.96× | 3.46–14.54× | 0.92–1.88× |
| Gray16 → CMYK16 | 2.902 | 2.990 | 1.170 | 1.176 | 2.47× | 2.54× | 0.99× | 0.48–2.98× | 0.18–1.00× |
| RGB8 → CMY16 | 15.664 | 14.994 | 1.652 | 1.613 | 9.71× | 9.30× | 1.02× | 9.62–9.84× | 1.02–4.44× |
| RGBA8 → CMY16 | 16.329 | 15.636 | 1.645 | 1.620 | 10.08× | 9.65× | 1.02× | 9.52–10.42× | 0.96–1.03× |
| RGB16 → CMY16 | 14.834 | 14.365 | 2.637 | 2.406 | 6.17× | 5.97× | 1.10× | 2.24–6.23× | 0.40–1.10× |
| CMYK8 → CMY16 | 20.291 | 21.393 | 2.784 | 2.739 | 7.41× | 7.81× | 1.02× | 7.29–7.45× | 1.00–1.18× |
| CMYK16 → CMY16 | 19.707 | 19.527 | 4.268 | 3.531 | 5.58× | 5.53× | 1.21× | 5.50–5.60× | 1.19–1.22× |
| Gray8 → CMY16 | 3.110 | 3.915 | 0.302 | 0.300 | 10.36× | 13.04× | 1.01× | 10.21–10.44× | 1.01–1.01× |
| Gray16 → CMY16 | 2.755 | 3.272 | 1.408 | 1.408 | 1.96× | 2.32× | 1.00× | 0.58–5.75× | 0.30–1.01× |
| CMY16 → RGB8 | 14.961 | 14.579 | 2.917 | 2.746 | 5.45× | 5.31× | 1.06× | 5.37–5.50× | 1.06–1.07× |
| RGB16 → RGB8 | 15.044 | 14.578 | 2.962 | 2.752 | 5.47× | 5.30× | 1.08× | 5.40–5.51× | 1.06–3.31× |
| RGB16 → RGBA8 | 15.070 | 15.227 | 3.065 | 2.745 | 5.49× | 5.55× | 1.12× | 5.45–5.50× | 1.11–2.75× |
| Gray8 → RGB8 | 3.358 | 0.302 | 0.295 | 0.303 | 11.07× | 0.99× | 0.97× | 10.93–27.82× | 0.97–0.98× |
| Gray16 → RGB8 | 3.200 | 4.178 | 2.176 | 2.180 | 1.47× | 1.92× | 1.00× | 0.56–3.79× | 0.35–1.00× |
| Gray16 → RGBA8 | 3.112 | 4.414 | 2.181 | 2.178 | 1.43× | 2.03× | 1.00× | 1.41–3.37× | 1.00–1.00× |
| Gray16 → RGB16 | 2.926 | 3.294 | 1.410 | 1.408 | 2.08× | 2.34× | 1.00× | 1.95–2.36× | 1.00–4.28× |
| CMYK16 → Gray16 | 15.158 | 16.607 | 4.314 | 3.483 | 4.35× | 4.77× | 1.24× | 4.30–4.43× | 1.22–2.77× |
| BGR8 → CMYK16 | 16.455 | 16.197 | 16.143 | 1.484 | 11.09× | 10.92× | 10.88× | 10.80–11.14× | 10.79–13.90× |
| BGRA8 → CMYK16 | 16.082 | 16.285 | 16.160 | 1.513 | 10.63× | 10.76× | 10.68× | 10.51–10.91× | 10.66–10.73× |
| ARGB8 → CMYK16 | 15.998 | 16.313 | 16.215 | 1.514 | 10.57× | 10.77× | 10.71× | 10.53–10.59× | 10.68–10.74× |
| ABGR16 → CMY16 | 14.686 | 14.333 | 14.331 | 2.393 | 6.14× | 5.99× | 5.99× | 6.02–7.97× | 5.94–6.04× |
| RGB8 → RGB16 | 12.096 | 15.114 | 14.914 | 1.614 | 7.49× | 9.36× | 9.24× | 7.40–10.35× | 9.22–9.28× |
| RGB8 → RGB8 | 12.829 | 15.191 | 1.723 | 1.657 | 7.74× | 9.17× | 1.04× | 7.61–7.79× | 1.02–1.05× |
| RGB8 → Gray16 | 13.578 | 12.760 | 12.819 | 1.471 | 9.23× | 8.67× | 8.71× | 2.62–12.50× | 2.41–11.91× |
| RGBA16 → ABGR8 | 16.908 | 15.828 | 15.852 | 2.756 | 6.14× | 5.74× | 5.75× | 6.08–6.25× | 5.72–5.77× |
| BGRA8 → BGRA8 | 12.862 | 15.497 | 1.720 | 1.685 | 7.63× | 9.20× | 1.02× | 7.41–7.67× | 1.02–1.03× |
| ABGR8 → ARGB16 | 12.096 | 15.625 | 15.578 | 1.647 | 7.34× | 9.49× | 9.46× | 7.26–7.66× | 9.40–9.48× |
| BGR16 → BGR16 | 14.503 | 14.689 | 2.653 | 2.406 | 6.03× | 6.11× | 1.10× | 5.97–7.83× | 1.10–1.11× |
| CMYK8 → BGRA8 | 20.572 | 22.359 | 22.317 | 3.071 | 6.70× | 7.28× | 7.27× | 6.64–6.73× | 7.19–8.51× |
| CMYK16 → ARGB8 | 19.806 | 20.622 | 20.490 | 4.134 | 4.79× | 4.99× | 4.96× | 4.75–4.82× | 4.93–5.09× |
| CMYK8 → Gray16 | 15.915 | 18.617 | 18.658 | 2.828 | 5.63× | 6.58× | 6.60× | 5.55–5.72× | 6.55–6.62× |
| CMYK8 → RGB16 | 20.305 | 21.450 | 21.324 | 2.880 | 7.05× | 7.45× | 7.40× | 7.02–7.14× | 7.36–7.51× |
| CMYK16 → CMYK8 | 19.965 | 22.032 | 21.856 | 4.099 | 4.87× | 5.37× | 5.33× | 4.85–4.93× | 5.29–6.50× |
| Gray8 → CMYK8 | 3.255 | 3.442 | 3.431 | 0.176 | 18.50× | 19.56× | 19.50× | 5.49–18.61× | 3.96–19.69× |
| Gray8 → RGBA16 | 3.114 | 4.445 | 4.460 | 0.306 | 10.18× | 14.53× | 14.58× | 10.09–10.22× | 13.92–27.76× |
| Gray16 → BGRA8 | 3.120 | 4.435 | 4.424 | 2.182 | 1.43× | 2.03× | 2.03× | 0.57–1.61× | 0.80–2.04× |
| Gray16 → CMYK8 | 3.101 | 3.891 | 3.888 | 2.133 | 1.45× | 1.82× | 1.82× | 1.35–1.93× | 1.80–1.83× |
| P3ARGB8 → BGRA8 | 3.713 | 4.944 | 4.910 | 1.013 | 3.67× | 4.88× | 4.85× | 1.22–3.71× | 1.49–4.86× |
| P3RGB8 → RGBA8 | 3.744 | 1.136 | 1.138 | 1.021 | 3.67× | 1.11× | 1.12× | 3.38–7.54× | 1.11–4.07× |
| P3RGB8 → RGB8 | 3.732 | 1.048 | 1.062 | 1.018 | 3.67× | 1.03× | 1.04× | 2.03–3.78× | 1.04–1.96× |
| P3RGBA8 → RGBA8+A | 6.123 | 1.126 | 1.132 | 1.144 | 5.35× | 0.98× | 0.99× | 2.82–5.45× | 0.97–2.51× |
| P3RGBA8 → ABGR8+A | 5.967 | 7.050 | 7.062 | 1.147 | 5.20× | 6.14× | 6.16× | 4.98–9.27× | 6.06–6.19× |
| P3RGB8 → BGR16 | 3.119 | 3.379 | 3.391 | 0.929 | 3.36× | 3.64× | 3.65× | 0.90–3.36× | 0.72–3.67× |
| P3ARGB8 → ABGR16+A | 3.809 | 4.989 | 5.098 | 1.103 | 3.45× | 4.52× | 4.62× | 0.89–3.50× | 1.02–4.67× |
| TRCRGB8 → RGB8 | 3.013 | 0.522 | 0.522 | 0.481 | 6.26× | 1.09× | 1.09× | 1.51–17.27× | 0.24–1.09× |
| TRCABGR8 → RGB16 | 2.450 | 2.726 | 2.728 | 0.489 | 5.01× | 5.57× | 5.57× | 4.57–5.03× | 5.52–5.59× |
| TRCRGB16 → RGB16 | 2.472 | 1.113 | 1.121 | 1.148 | 2.15× | 0.97× | 0.98× | 2.12–6.70× | 0.96–0.99× |
| TRCBGR16 → RGBA8 | 2.439 | 2.494 | 2.519 | 1.099 | 2.22× | 2.27× | 2.29× | 2.19–6.07× | 2.27–6.18× |
| RGBA8 → ARGB16+A | 14.410 | 16.483 | 16.602 | 1.835 | 7.85× | 8.98× | 9.05× | 7.82–8.15× | 8.96–9.10× |
| ABGR16 → BGRA8+A | 15.806 | 16.216 | 16.196 | 2.966 | 5.33× | 5.47× | 5.46× | 2.07–5.36× | 2.12–5.49× |
| Lab64 → CMYK16 | 85.068 | 95.044 | 33.063 | 32.925 | 2.58× | 2.89× | 1.00× | 2.56–2.62× | 0.99–1.01× |
| XYZ64 → CMYK16 | 124.125 | 123.112 | 46.830 | 46.790 | 2.65× | 2.63× | 1.00× | 2.63–2.66× | 1.00–1.01× |
| Lab64 → CMY16 | 82.661 | 88.611 | 30.202 | 29.892 | 2.77× | 2.96× | 1.01× | 2.66–2.79× | 0.99–1.02× |
| XYZ64 → CMY16 | 124.333 | 116.312 | 45.250 | 44.799 | 2.78× | 2.60× | 1.01× | 2.71–2.79× | 1.00–1.02× |
| Lab64 → RGB16 | 98.675 | 89.248 | 30.857 | 30.590 | 3.23× | 2.92× | 1.01× | 3.20–3.24× | 1.01–1.01× |
| XYZ64 → RGB16 | 82.407 | 75.176 | 26.302 | 26.050 | 3.16× | 2.89× | 1.01× | 3.05–3.26× | 0.96–1.04× |
| Lab64 → Gray16 | 49.681 | 58.106 | 12.746 | 12.753 | 3.90× | 4.56× | 1.00× | 3.83–3.91× | 0.99–1.00× |
| XYZ64 → Gray16 | 39.078 | 47.791 | 10.075 | 9.940 | 3.93× | 4.81× | 1.01× | 3.88–3.95× | 1.00–1.03× |
