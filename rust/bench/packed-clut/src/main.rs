//! A single-threaded transform-only comparison. Use the same byte buffers,
//! profile files, intent and flags for all four engines.
#[cfg(target_os = "macos")]
mod load;
extern crate candidate as lcms;
#[allow(dead_code)]
#[path = "../../../crates/lcms/tests/support/throughput_profiles.rs"]
mod throughput_profiles;
use before::api as prior;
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

fn distinct_rgb_curves() -> Vec<u8> {
    use lcms::api::{CiexyY, CiexyYTriple, D65, Profile, ToneCurve};

    let primary = |x, y| CiexyY { x, y, Y: 1.0 };
    let primaries = CiexyYTriple {
        Red: primary(0.64, 0.33),
        Green: primary(0.30, 0.60),
        Blue: primary(0.15, 0.06),
    };
    let [r, g, b] = [1.8, 2.2, 2.6].map(|gamma| ToneCurve::gamma(gamma).unwrap());
    Profile::rgb(&D65, &primaries, [&r, &g, &b])
        .unwrap()
        .save()
        .unwrap()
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
    let copy = name.ends_with("+A");
    let flags = if copy {
        flags | Flags::COPY_ALPHA
    } else {
        flags
    };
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
    let previous = build!(prior);
    let candidate = build!(patched);
    let mut stock_scratch = original.scratch();
    let mut previous_scratch = previous.scratch();
    let mut candidate_scratch = candidate.scratch();
    // Each engine appears in each position once per four rounds, and each
    // ordered pair of neighbors appears once. Retry the whole round on load.
    let orders = [[0, 1, 3, 2], [1, 2, 0, 3], [2, 3, 1, 0], [3, 0, 2, 1]];
    let (warmups, rounds) = if std::env::var_os("LCMS_BENCH_SMOKE").is_some() {
        (0, 1)
    } else {
        (3, 12)
    };
    #[cfg(target_os = "macos")]
    let filter = std::env::var_os("LCMS_BENCH_IDLE")
        .map(|_| std::thread::available_parallelism().unwrap().get());
    for round in 0..warmups + rounds {
        let mut attempts = 0;
        let ns = loop {
            attempts += 1;
            #[cfg(target_os = "macos")]
            let mut sample = filter.map(|_| load::Sample::start());
            let mut ns = [0.; 4];
            for index in orders[round % orders.len()] {
                for (out, &reference) in result.iter_mut().zip(&expected) {
                    *out = !reference;
                }
                if !copy
                    && [
                        F::RGBA_8,
                        F::RGBA_16,
                        F::BGRA_8,
                        F::BGRA_16,
                        F::ARGB_8,
                        F::ARGB_16,
                        F::ABGR_8,
                        F::ABGR_16,
                    ]
                    .contains(&fo)
                {
                    // COPY_ALPHA is off, so the extra channel retains its initial value.
                    let size = fo.bytes_per_pixel();
                    let b = size / 4;
                    let offset = if [F::ARGB_8, F::ARGB_16, F::ABGR_8, F::ABGR_16].contains(&fo) {
                        0
                    } else {
                        3 * b
                    };
                    for pixel in result.chunks_exact_mut(size) {
                        pixel[offset..offset + b].fill(0);
                    }
                }
                let mut measure = || match index {
                    0 => time(&input, &mut result, |i, o| c.transform_pixels(i, o)),
                    1 => time(&input, &mut result, |i, o| {
                        original.apply(&mut stock_scratch, i, o)
                    }),
                    2 => time(&input, &mut result, |i, o| {
                        previous.apply(&mut previous_scratch, i, o)
                    }),
                    3 => time(&input, &mut result, |i, o| {
                        candidate.apply(&mut candidate_scratch, i, o)
                    }),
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
                && round >= warmups
                && !s.accept(cores)
            {
                assert!(attempts < 600, "sustained host load during {name}");
                std::thread::sleep(std::time::Duration::from_millis(250));
                continue;
            }
            break ns;
        };
        if round >= warmups {
            println!(
                "{name},{},{:.6},{:.6},{:.6},{:.6},{attempts}",
                round + 1 - warmups,
                ns[0],
                ns[1],
                ns[2],
                ns[3]
            );
        }
    }
}

fn main() {
    println!(
        "case,round,c_ns_per_pixel,stock_ns_per_pixel,previous_ns_per_pixel,patched_ns_per_pixel,attempts"
    );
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
    run("BGR8-CMYK16", RGB, CMYK, F::BGR_8, F::CMYK_16);
    run("BGRA8-CMYK16", RGB, CMYK, F::BGRA_8, F::CMYK_16);
    run("ARGB8-CMYK16", RGB, CMYK, F::ARGB_8, F::CMYK_16);
    run("ABGR16-CMY16", RGB, &cmy_out, F::ABGR_16, F::CMY_16);
    run("RGB8-RGB16", &clut, &screen, F::RGB_8, F::RGB_16);
    run("RGB8-RGB8", &clut, &screen, F::RGB_8, F::RGB_8);
    run("RGB8-Gray16", &clut, gray, F::RGB_8, F::GRAY_16);
    run("RGBA16-ABGR8", &clut, &screen, F::RGBA_16, F::ABGR_8);
    run("BGRA8-BGRA8", &clut, &screen, F::BGRA_8, F::BGRA_8);
    run("ABGR8-ARGB16", &clut, &screen, F::ABGR_8, F::ARGB_16);
    run("BGR16-BGR16", &clut, &screen, F::BGR_16, F::BGR_16);
    run("CMYK8-BGRA8", CMYK, &screen, F::CMYK_8, F::BGRA_8);
    run("CMYK16-ARGB8", CMYK, &screen, F::CMYK_16, F::ARGB_8);
    run("CMYK8-Gray16", CMYK, gray, F::CMYK_8, F::GRAY_16);
    run("CMYK8-RGB16", CMYK, RGB, F::CMYK_8, F::RGB_16);
    run("CMYK16-CMYK8", CMYK, CMYK, F::CMYK_16, F::CMYK_8);
    run("Gray8-CMYK8", gray, CMYK, F::GRAY_8, F::CMYK_8);
    run("Gray8-RGBA16", gray, &screen, F::GRAY_8, F::RGBA_16);
    run("Gray16-BGRA8", gray, &screen, F::GRAY_16, F::BGRA_8);
    run("Gray16-CMYK8", gray, CMYK, F::GRAY_16, F::CMYK_8);
    let p3 = throughput_profiles::display_p3();
    run("P3ARGB8-BGRA8", &p3, &screen, F::ARGB_8, F::BGRA_8);
    run("P3RGB8-RGBA8", &p3, &screen, F::RGB_8, F::RGBA_8);
    let gamma = distinct_rgb_curves();
    run("P3RGB8-RGB8", &p3, &screen, F::RGB_8, F::RGB_8);
    run("P3RGBA8-RGBA8+A", &p3, &screen, F::RGBA_8, F::RGBA_8);
    run("P3RGBA8-ABGR8+A", &p3, &screen, F::RGBA_8, F::ABGR_8);
    run("P3RGB8-BGR16", &p3, &screen, F::RGB_8, F::BGR_16);
    let p3 = throughput_profiles::display_p3();
    run("P3ARGB8-ABGR16+A", &p3, &screen, F::ARGB_8, F::ABGR_16);
    run("TRCRGB8-RGB8", &screen, &gamma, F::RGB_8, F::RGB_8);
    run("TRCABGR8-RGB16", &screen, &gamma, F::ABGR_8, F::RGB_16);
    run("TRCRGB16-RGB16", &screen, &gamma, F::RGB_16, F::RGB_16);
    run("TRCBGR16-RGBA8", &screen, &gamma, F::BGR_16, F::RGBA_8);
    run("RGBA8-ARGB16+A", &clut, &screen, F::RGBA_8, F::ARGB_16);
    run("ABGR16-BGRA8+A", &clut, &screen, F::ABGR_16, F::BGRA_8);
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
