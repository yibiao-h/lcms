# Packed color transforms on Apple Silicon

This standalone harness compares [the library at 796beab4](https://github.com/yibiao-h/lcms/commit/796beab461ad7face85ce98bb245f2ba1b9b5780) with the crates.io release 0.1.2 and regular C Little CMS 2.20 from lcms2-sys 4.2.0. The comparison lives on a separate branch to keep its dependencies out of the library.

## Reproduction

Run from the repository root with a Rust toolchain, C compiler and Python 3. The optional load filter used here is macOS-specific.

```sh
LCMS_BENCH_IDLE=1 cargo run --locked --release --manifest-path rust/bench/packed-clut/Cargo.toml > results.csv
python3 rust/bench/packed-clut/summary.py results.csv
```

- Each case uses 1,048,576 deterministic pixels. Byte and word formats use pseudorandom bytes. Lab and XYZ use bounded triples of doubles. All three engines read identical profile bytes and use relative colorimetric intent, black point compensation, high-resolution precalculation and no one-pixel cache.
- The separation profiles are the repository's sRGBlcms2.icc, graylcms2.icc and lcms2cmyk.icc. CMYK-to-CMYK uses that same CMYK file at both ends. For CMY, the harness adapts the public synthetic RGB LUT in the parity tests, changing the class, data space and tag for the requested direction. The RGB16-to-display cases use the unmodified synthetic LUT as the source. These samples exercise the code paths without representing a calibrated printer.
- Display conversions to RGB8, RGBA8 and RGB16 use a serialized built-in sRGB profile except for CMYK-to-RGB8, which uses sRGBlcms2.icc. Lab and XYZ use the built-in D50 profiles. Alpha copying is off. Each RGBA destination starts with zero alpha.
- One thread runs four passes per sample in 4,096-pixel calls. The Rust paths use Plan with reusable scratch. Only the conversion loop is timed. Parsing, transform setup, allocations and validation are outside the clock. After each timed loop the entire buffer must exactly equal a whole-buffer C reference.
- Each of the six execution orders occurs twice after three warm-up rounds. With the macOS filter, a round is retried in the same order if any timed thread runs for under 98% of its wall time, if host load outside those loops exceeds an estimated 20% of total capacity, or if CPU ticks do not advance. The attempts column includes the accepted attempt. An earlier run under sustained load was stopped after 24 cases and excluded in full. The complete rerun below recorded 361 rejected attempts. Accepted samples can still vary with system load and CPU scheduling.

## Local results

Apple M6, native arm64, macOS 27.2.1, rustc 1.100.1, release build. Each time is the median in ns/pixel over twelve accepted rounds in [apple-m6.csv](apple-m6.csv). Speedups divide each baseline median by the patched median. The final column describes the spread across the twelve paired C/patched ratios, using inclusive percentiles. These are descriptive percentiles of individual runs. Other profiles, batch sizes and hardware can change the results.

| Transform | C 2.20 | Rust 0.1.2 | This PR | vs Rust | vs C | Paired vs C, P10–P90 |
|---|---:|---:|---:|---:|---:|---:|
| RGB8 → CMYK16 | 16.08 | 16.16 | 1.76 | 9.19× | 9.15× | 9.01–9.18× |
| RGBA8 → CMYK16 | 16.86 | 16.56 | 1.74 | 9.52× | 9.70× | 9.62–10.07× |
| CMYK8 → CMYK16 | 23.45 | 25.85 | 3.46 | 7.47× | 6.78× | 5.67–8.12× |
| RGB16 → CMYK16 | 15.04 | 15.40 | 2.26 | 6.82× | 6.66× | 6.60–6.84× |
| CMYK16 → CMYK16 | 20.21 | 21.83 | 4.01 | 5.44× | 5.04× | 5.01–5.05× |
| CMYK16 → RGB8 | 22.55 | 22.36 | 5.37 | 4.16× | 4.20× | 3.94–4.43× |
| CMYK8 → RGB8 | 21.91 | 22.96 | 3.03 | 7.58× | 7.24× | 6.76–7.77× |
| Gray8 → CMYK16 | 3.16 | 4.96 | 0.23 | 21.71× | 13.82× | 5.80–18.04× |
| Gray16 → CMYK16 | 2.84 | 3.33 | 1.17 | 2.84× | 2.43× | 0.62–2.46× |
| RGB8 → CMY16 | 15.43 | 14.87 | 1.65 | 9.03× | 9.37× | 4.07–15.21× |
| RGBA8 → CMY16 | 16.27 | 15.32 | 1.64 | 9.34× | 9.92× | 2.32–14.88× |
| RGB16 → CMY16 | 14.42 | 14.29 | 2.62 | 5.46× | 5.51× | 2.14–5.54× |
| CMYK8 → CMY16 | 20.10 | 21.14 | 2.71 | 7.81× | 7.43× | 4.34–7.46× |
| CMYK16 → CMY16 | 19.44 | 19.34 | 4.07 | 4.76× | 4.78× | 4.66–4.80× |
| Gray8 → CMY16 | 3.24 | 4.22 | 0.30 | 13.96× | 10.73× | 2.30–19.25× |
| Gray16 → CMY16 | 3.16 | 3.68 | 1.69 | 2.18× | 1.88× | 1.43–2.50× |
| CMY16 → RGB8 | 14.44 | 14.51 | 2.88 | 5.04× | 5.01× | 4.93–5.01× |
| RGB16 → RGB8 | 14.46 | 14.49 | 2.89 | 5.02× | 5.00× | 4.93–5.03× |
| RGB16 → RGBA8 | 14.38 | 15.00 | 3.03 | 4.95× | 4.75× | 1.82–7.24× |
| Gray8 → RGB8 | 4.60 | 0.42 | 0.46 | 0.91× | 10.03× | 7.02–20.27× |
| Gray16 → RGB8 | 3.18 | 4.12 | 2.22 | 1.86× | 1.43× | 0.68–1.68× |
| Gray16 → RGBA8 | 3.07 | 4.44 | 2.10 | 2.11× | 1.46× | 0.74–4.02× |
| Gray16 → RGB16 | 3.33 | 4.03 | 1.64 | 2.46× | 2.03× | 0.70–3.81× |
| CMYK16 → Gray16 | 14.87 | 16.07 | 3.96 | 4.06× | 3.75× | 1.55–5.43× |
| Lab64 → CMYK16 | 83.50 | 92.10 | 32.62 | 2.82× | 2.56× | 2.55–2.57× |
| XYZ64 → CMYK16 | 120.30 | 118.50 | 46.08 | 2.57× | 2.61× | 2.59–2.62× |
| Lab64 → CMY16 | 80.61 | 86.64 | 28.67 | 3.02× | 2.81× | 2.80–2.84× |
| XYZ64 → CMY16 | 117.98 | 113.36 | 42.87 | 2.64× | 2.75× | 2.74–2.76× |
| Lab64 → RGB16 | 96.29 | 86.20 | 29.76 | 2.90× | 3.24× | 3.23–3.25× |
| XYZ64 → RGB16 | 81.14 | 71.50 | 25.47 | 2.81× | 3.19× | 3.15–3.19× |
| Lab64 → Gray16 | 48.54 | 56.05 | 12.55 | 4.46× | 3.87× | 3.85–3.94× |
| XYZ64 → Gray16 | 38.14 | 45.17 | 9.99 | 4.52× | 3.82× | 3.32–3.87× |
