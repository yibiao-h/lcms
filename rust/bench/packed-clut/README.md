# Packed CLUT comparison

This harness compares the checked-out lcms implementation with the crates.io release 0.1.2 and the static C Little CMS 2.20 shipped by lcms2-sys 4.2.0. It lives on a separate branch so that the library patch has no benchmark dependencies.

Run these commands from the repository root with a Rust toolchain and C compiler installed.

```sh
cargo run --release --locked --manifest-path rust/bench/packed-clut/Cargo.toml > results.csv
python3 rust/bench/packed-clut/summary.py results.csv
```

The input consists of 1,048,576 deterministic pseudorandom pixels per format. All engines use the same sRGBlcms2.icc and lcms2cmyk.icc files from this repository, relative colorimetric intent, black point compensation, high-resolution precalculation and no one-pixel cache. The CMYK to CMYK rows use the same CMYK profile at both ends. The C reference uses its regular built-in transforms.

One thread runs four passes per sample in 4,096-pixel calls. Rust plans reuse their scratch space. The clock covers the transform loop only. Profile parsing, plan construction, allocations, warm-up samples and output checks are excluded. Every invocation of the timed loop is followed by a byte-for-byte comparison against a whole-buffer C reference. All six execution orders occur twice after three warm-ups.

## Local results

Apple M6, macOS 27.2.1, rustc 1.100.1, release build. Values are median nanoseconds per pixel across twelve samples. The last two columns divide the corresponding baseline median by the patched median. These figures are specific to these profiles and this hardware.

| Transform | C 2.20 | Rust 0.1.2 | This PR | vs Rust | vs C |
|---|---:|---:|---:|---:|---:|
| RGB8 → CMYK16 | 16.24 | 16.44 | 1.83 | 9.00× | 8.89× |
| RGBA8 → CMYK16 | 17.13 | 16.62 | 1.84 | 9.02× | 9.30× |
| CMYK8 → CMYK16 | 20.83 | 24.19 | 3.04 | 7.96× | 6.86× |
| RGB16 → CMYK16 | 15.37 | 15.71 | 2.34 | 6.72× | 6.58× |
| CMYK16 → CMYK16 | 20.61 | 22.71 | 4.99 | 4.55× | 4.13× |
| CMYK16 → RGB8 | 20.73 | 20.58 | 4.49 | 4.59× | 4.62× |
| CMYK8 → RGB8 | 21.14 | 21.70 | 2.94 | 7.39× | 7.19× |
