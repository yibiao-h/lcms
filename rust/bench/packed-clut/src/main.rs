//! A single-threaded transform-only comparison. Use the same byte buffers,
//! profile files, intent and flags for all three engines.
#[cfg(target_os = "macos")]
mod load;
extern crate candidate as lcms;
#[allow(dead_code)]
#[path = "../../../crates/lcms/tests/support/throughput_profiles.rs"]
mod throughput_profiles;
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
    let mut next = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed
    };
    let input: Vec<u8> = match fi {
        F::Lab_DBL | F::XYZ_DBL => {
            let mut unit = || f64::from(next()) / f64::from(u32::MAX);
            let mut buf = Vec::with_capacity(PIXELS * fi.bytes_per_pixel());
            for _ in 0..PIXELS {
                let values = if fi == F::Lab_DBL {
                    [
                        100.0 * unit(),
                        255.0 * unit() - 128.0,
                        255.0 * unit() - 128.0,
                    ]
                } else {
                    [0.9642 * unit(), unit(), 0.8249 * unit()]
                };
                buf.extend(values.into_iter().flat_map(f64::to_ne_bytes));
            }
            buf
        }
        _ => (0..PIXELS * fi.bytes_per_pixel())
            .map(|_| (next() >> 24) as u8)
            .collect(),
    };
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
    #[cfg(target_os = "macos")]
    let filter = std::env::var_os("LCMS_BENCH_IDLE")
        .map(|_| std::thread::available_parallelism().unwrap().get());
    for round in 0..15 {
        let mut attempts = 0;
        let ns = loop {
            attempts += 1;
            #[cfg(target_os = "macos")]
            let mut sample = filter.map(|_| load::Sample::start());
            let mut ns = [0.; 3];
            for index in orders[round % orders.len()] {
                for (out, &reference) in result.iter_mut().zip(&expected) {
                    *out = !reference;
                }
                if fo == F::RGBA_8 {
                    // COPY_ALPHA is off, so the fourth byte retains its initial value.
                    for pixel in result.as_chunks_mut::<4>().0 {
                        pixel[3] = 0;
                    }
                }
                let mut measure = || match index {
                    0 => time(&input, &mut result, |i, o| c.transform_pixels(i, o)),
                    1 => time(&input, &mut result, |i, o| original.apply(&mut a, i, o)),
                    2 => time(&input, &mut result, |i, o| candidate.apply(&mut b, i, o)),
                    _ => unreachable!(),
                };
                #[cfg(target_os = "macos")]
                {
                    ns[index] = match &mut sample {
                        Some(s) => s.measure(measure),
                        None => measure(),
                    };
                }
                #[cfg(not(target_os = "macos"))]
                {
                    ns[index] = measure();
                }
                if let Some(pos) = result.iter().zip(&expected).position(|(o, r)| o != r) {
                    panic!(
                        "{name} backend {index} at byte {pos}: {} vs {}",
                        result[pos], expected[pos]
                    );
                }
            }
            #[cfg(target_os = "macos")]
            if let (Some(cores), Some(s)) = (filter, sample)
                && round >= 3
                && !s.accept(cores)
            {
                assert!(attempts < 600, "sustained host load during {name}");
                std::thread::sleep(std::time::Duration::from_millis(250));
                continue;
            }
            break ns;
        };
        if round >= 3 {
            println!(
                "{name},{},{:.6},{:.6},{:.6},{attempts}",
                round - 2,
                ns[0],
                ns[1],
                ns[2]
            );
        }
    }
}

fn main() {
    println!("case,round,c_ns_per_pixel,stock_ns_per_pixel,patched_ns_per_pixel,attempts");
    let gray = include_bytes!("../../../graylcms2.icc");
    let screen = Profile::new_srgb().icc().unwrap();
    // Use the same synthetic three-channel LUT and directions as the parity test.
    let clut = throughput_profiles::synthetic_rgb_icc();
    let mut cmy_in = clut.clone();
    cmy_in[12..16].copy_from_slice(b"prtr");
    cmy_in[16..20].copy_from_slice(b"CMY ");
    let mut cmy_out = cmy_in.clone();
    cmy_out[132..136].copy_from_slice(b"B2A0");
    run("RGB8-CMYK16", RGB, CMYK, F::RGB_8, F::CMYK_16);
    run("RGBA8-CMYK16", RGB, CMYK, F::RGBA_8, F::CMYK_16);
    run("CMYK8-CMYK16", CMYK, CMYK, F::CMYK_8, F::CMYK_16);
    run("RGB16-CMYK16", RGB, CMYK, F::RGB_16, F::CMYK_16);
    run("CMYK16-CMYK16", CMYK, CMYK, F::CMYK_16, F::CMYK_16);
    run("CMYK16-RGB8", CMYK, RGB, F::CMYK_16, F::RGB_8);
    run("CMYK8-RGB8", CMYK, RGB, F::CMYK_8, F::RGB_8);
    run("Gray8-CMYK16", gray, CMYK, F::GRAY_8, F::CMYK_16);
    run("Gray16-CMYK16", gray, CMYK, F::GRAY_16, F::CMYK_16);
    run("RGB8-CMY16", RGB, &cmy_out, F::RGB_8, F::CMY_16);
    run("RGBA8-CMY16", RGB, &cmy_out, F::RGBA_8, F::CMY_16);
    run("RGB16-CMY16", RGB, &cmy_out, F::RGB_16, F::CMY_16);
    run("CMYK8-CMY16", CMYK, &cmy_out, F::CMYK_8, F::CMY_16);
    run("CMYK16-CMY16", CMYK, &cmy_out, F::CMYK_16, F::CMY_16);
    run("Gray8-CMY16", gray, &cmy_out, F::GRAY_8, F::CMY_16);
    run("Gray16-CMY16", gray, &cmy_out, F::GRAY_16, F::CMY_16);
    run("CMY16-RGB8", &cmy_in, &screen, F::CMY_16, F::RGB_8);
    run("RGB16-RGB8", &clut, &screen, F::RGB_16, F::RGB_8);
    run("RGB16-RGBA8", &clut, &screen, F::RGB_16, F::RGBA_8);
    run("Gray8-RGB8", gray, &screen, F::GRAY_8, F::RGB_8);
    run("Gray16-RGB8", gray, &screen, F::GRAY_16, F::RGB_8);
    run("Gray16-RGBA8", gray, &screen, F::GRAY_16, F::RGBA_8);
    run("Gray16-RGB16", gray, &screen, F::GRAY_16, F::RGB_16);
    run("CMYK16-Gray16", CMYK, gray, F::CMYK_16, F::GRAY_16);
    let lab = Profile::new_lab4_context(lcms2::GlobalContext::new(), lcms2::CIExyY::d50())
        .unwrap()
        .icc()
        .unwrap();
    let xyz = Profile::new_xyz().icc().unwrap();
    run("Lab64-CMYK16", &lab, CMYK, F::Lab_DBL, F::CMYK_16);
    run("XYZ64-CMYK16", &xyz, CMYK, F::XYZ_DBL, F::CMYK_16);
    run("Lab64-CMY16", &lab, &cmy_out, F::Lab_DBL, F::CMY_16);
    run("XYZ64-CMY16", &xyz, &cmy_out, F::XYZ_DBL, F::CMY_16);
    run("Lab64-RGB16", &lab, &screen, F::Lab_DBL, F::RGB_16);
    run("XYZ64-RGB16", &xyz, &screen, F::XYZ_DBL, F::RGB_16);
    run("Lab64-Gray16", &lab, gray, F::Lab_DBL, F::GRAY_16);
    run("XYZ64-Gray16", &xyz, gray, F::XYZ_DBL, F::GRAY_16);
}
