//! A single-threaded transform-only comparison. Use the same byte buffers,
//! profile files, intent and flags for all three engines.
use candidate::api as patched;
use lcms2::{Flags, Intent, PixelFormat as F, Profile, Transform};
use released::api as stock;
use std::{hint::black_box, time::Instant};

const RGB: &[u8] = include_bytes!("../../../sRGBlcms2.icc");
const CMYK: &[u8] = include_bytes!("../../../lcms2cmyk.icc");
const PIXELS: usize = 1 << 20;
const CHUNK: usize = 4096;
const LOOPS: usize = 4;

#[inline(never)]
fn time(input: &[u8], output: &mut [u8], mut convert: impl FnMut(&[u8], &mut [u8])) -> f64 {
    let src_len = input.len() / PIXELS * CHUNK;
    let dst_len = output.len() / PIXELS * CHUNK;
    let start = Instant::now();
    for _ in 0..LOOPS {
        for (src, dst) in input.chunks(src_len).zip(output.chunks_mut(dst_len)) {
            convert(black_box(src), black_box(dst));
        }
        black_box(&*output);
    }
    start.elapsed().as_secs_f64() * 1e9 / (PIXELS * LOOPS) as f64
}

fn run(name: &str, from: &[u8], to: &[u8], fi: F, fo: F) {
    let mut seed = 0x61c8_020au32;
    let input: Vec<u8> = (0..PIXELS * fi.bytes_per_pixel())
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        })
        .collect();
    let mut expected = vec![0; PIXELS * fo.bytes_per_pixel()];
    let mut result = vec![0; expected.len()];
    let flags = Flags::NO_CACHE | Flags::HIGHRES_PRECALC | Flags::BLACKPOINT_COMPENSATION;
    let bits = flags.0;
    let c = Transform::<u8, u8>::new_flags(
        &Profile::new_icc(from).unwrap(),
        fi,
        &Profile::new_icc(to).unwrap(),
        fo,
        Intent::RelativeColorimetric,
        flags,
    )
    .unwrap();
    c.transform_pixels(&input, &mut expected);
    macro_rules! build {
        ($api:ident) => {{
            $api::Plan::with_options(
                &$api::Profile::open(from).unwrap(),
                &$api::Profile::open(to).unwrap(),
                $api::Format::from_u32(fi.0),
                $api::Format::from_u32(fo.0),
                &$api::PlanOptions::new()
                    .intent($api::Intent::RelativeColorimetric)
                    .flags(bits),
            )
            .unwrap()
        }};
    }
    let original = build!(stock);
    let candidate = build!(patched);
    let mut a = original.scratch();
    let mut b = candidate.scratch();
    // Rotate through all permutations, with three discarded warmup rounds.
    let orders = [
        [0, 1, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
        [1, 0, 2],
        [0, 2, 1],
    ];
    for round in 0..15 {
        let mut ns = [0.; 3];
        for index in orders[round % orders.len()] {
            for (out, &reference) in result.iter_mut().zip(&expected) {
                *out = !reference;
            }
            ns[index] = match index {
                0 => time(&input, &mut result, |i, o| c.transform_pixels(i, o)),
                1 => time(&input, &mut result, |i, o| original.apply(&mut a, i, o)),
                2 => time(&input, &mut result, |i, o| candidate.apply(&mut b, i, o)),
                _ => unreachable!(),
            };
            if let Some(pos) = result.iter().zip(&expected).position(|(o, r)| o != r) {
                panic!(
                    "{name} backend {index} at byte {pos}: {} vs {}",
                    result[pos], expected[pos]
                );
            }
        }
        if round >= 3 {
            println!(
                "{name},{},{:.6},{:.6},{:.6}",
                round - 2,
                ns[0],
                ns[1],
                ns[2]
            );
        }
    }
}

fn main() {
    println!("case,round,c_ns_per_pixel,stock_ns_per_pixel,patched_ns_per_pixel");
    run("RGB8-CMYK16", RGB, CMYK, F::RGB_8, F::CMYK_16);
    run("RGBA8-CMYK16", RGB, CMYK, F::RGBA_8, F::CMYK_16);
    run("CMYK8-CMYK16", CMYK, CMYK, F::CMYK_8, F::CMYK_16);
    run("RGB16-CMYK16", RGB, CMYK, F::RGB_16, F::CMYK_16);
    run("CMYK16-CMYK16", CMYK, CMYK, F::CMYK_16, F::CMYK_16);
    run("CMYK16-RGB8", CMYK, RGB, F::CMYK_16, F::RGB_8);
    run("CMYK8-RGB8", CMYK, RGB, F::CMYK_8, F::RGB_8);
}
