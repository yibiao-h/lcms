# Gray8 to CMYK16 conversion

This standalone benchmark compares the checked-out source with the published lcms 0.1.2 and the static Little CMS 2.20 in lcms2-sys 4.2.0. The extra dependencies stay on this benchmark branch. The Gray16 row is an unchanged control.

Run from the repository root with a Rust toolchain and C compiler.

```sh
cargo run --release --locked --manifest-path rust/bench/gray8/Cargo.toml > results.csv
python3 rust/bench/gray8/summary.py results.csv
```

All three backends use the graylcms2.icc and lcms2cmyk.icc profiles in this repository, relative colorimetric intent, high-resolution precalculation, black point compensation and a disabled one-pixel cache. A single thread transforms 1,048,576 deterministic pseudorandom pixels in 4,096-pixel calls on four passes per timed sample. Both Rust plans reuse their scratch space.

Time covers only the conversion loop. Profile loading, plan construction (including the Gray8 table), allocation and byte comparisons with C happen outside the timer. Three warm-ups precede twelve measured rounds covering all six execution orders twice. Each timed output must match a whole-buffer C conversion byte for byte.

## Local results

Results are median nanoseconds per pixel on an Apple M6 running macOS 27.2.1 with rustc 1.100.1. The final columns divide baseline median time by the candidate median. These measurements depend on the profiles, sample data and hardware.

| Transform | C 2.20 | Rust 0.1.2 | This PR | vs Rust | vs C |
|---|---:|---:|---:|---:|---:|
| Gray8 → CMYK16 | 3.12 | 4.11 | 0.19 | 21.13× | 16.03× |
| Gray16 → CMYK16 | 2.79 | 3.06 | 3.03 | 1.01× | 0.92× |
