//! A single-threaded transform-only comparison. Use the same byte buffers,
//! profile files, intent and flags for all four engines.
#[cfg(feature = "compare-mox")]
mod compare;
#[cfg(target_os = "macos")]
mod load;
mod rate;
extern crate candidate as lcms;
#[allow(dead_code)]
#[path = "../../../crates/lcms/tests/support/throughput_profiles.rs"]
mod throughput_profiles;
use before::api as prior;
use candidate::api as patched;
use lcms2::{Flags, Intent, PixelFormat as F, Profile, Transform};
use released::api as stock;
use std::{hint::black_box, time::Instant};

const CMYK: &[u8] = include_bytes!("../../../lcms2cmyk.icc");
const PIXELS: usize = 1 << 20;
const CHUNK: usize = 4096;
// Longer samples reduce the effect of coarse host counters on fast kernels.
const LOOPS: usize = if cfg!(feature = "long-samples") {
    16
} else {
    4
};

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

fn error(actual: &[u8], reference: &[u8], stride: usize) -> (f64, u16) {
    let mut sum = 0_u64;
    let mut max = 0_u16;
    for (ours, oracle) in actual
        .chunks_exact(stride)
        .zip(reference.chunks_exact(stride))
    {
        for i in [0, 2, 4] {
            let word = |px: &[u8]| u16::from_ne_bytes([px[i], px[i + 1]]);
            let e = word(ours).abs_diff(word(oracle));
            sum += u64::from(e);
            max = max.max(e);
        }
        assert_eq!(&ours[6..], &oracle[6..]);
    }
    (sum as f64 / (PIXELS * 3) as f64, max)
}

fn run(name: &str, from: &[u8], to: &[u8], fi: F, fo: F) {
    #[cfg(feature = "compare-mox")]
    if !compare::supported(fi, fo) {
        return;
    }
    let mut seed = 0x61c8_020au32;
    let mut next = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed
    };

    let input: Vec<u8> = (0..PIXELS * fi.bytes_per_pixel())
        .map(|_| (next() >> 24) as u8)
        .collect();
    let direct = matches!(fi, F::RGB_16 | F::RGBA_16) && matches!(fo, F::RGB_16 | F::RGBA_16);
    let mut expected = vec![0; PIXELS * fo.bytes_per_pixel()];
    let mut result = vec![0; expected.len()];
    let flags = Flags::NO_CACHE | Flags::HIGHRES_PRECALC;
    #[cfg(not(feature = "compare-mox"))]
    let flags = flags | Flags::BLACKPOINT_COMPENSATION;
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
    let alternate = direct.then(|| {
        patched::Plan::with_options(
            &patched::Profile::open(from).unwrap(),
            &patched::Profile::open(to).unwrap(),
            patched::Format::from_u32(fi.0),
            patched::Format::from_u32(fo.0),
            &patched::PlanOptions::new()
                .intent(patched::Intent::RelativeColorimetric)
                .flags(bits)
                .direct_rgb16(true),
        )
        .unwrap()
    });
    let mut alternate_scratch = alternate.as_ref().map(patched::Plan::scratch);
    let extra = if direct { "direct" } else { "released" };
    let mut other = expected.clone();
    let mut accuracy = String::from(",,,");
    let raw = || {
        let mut reference = vec![0; expected.len()];
        let mut raw_flags = Flags::default();
        raw_flags.0 = bits | Flags::NO_OPTIMIZE.0;
        Transform::<u8, u8>::new_flags(
            &Profile::new_icc(from).unwrap(),
            fi,
            &Profile::new_icc(to).unwrap(),
            fo,
            Intent::RelativeColorimetric,
            raw_flags,
        )
        .unwrap()
        .transform_pixels(&input, &mut reference);
        reference
    };
    let reference = (direct || cfg!(feature = "compare-mox")).then(raw);
    if let (Some(plan), Some(scratch)) = (&alternate, &mut alternate_scratch) {
        plan.apply(scratch, &input, &mut other);
        let reference = reference.as_ref().unwrap();
        let (mae, max) = error(&expected, reference, fo.bytes_per_pixel());
        let (direct_mae, direct_max) = error(&other, reference, fo.bytes_per_pixel());
        assert!(
            direct_max <= 1 && direct_mae < 0.05 && direct_mae < mae,
            "{name} {direct_mae} {direct_max}"
        );
        accuracy = format!("{mae:.9},{max},{direct_mae:.9},{direct_max}");
    }

    #[cfg(not(feature = "compare-mox"))]
    let control = |i: &[u8], o: &mut [u8]| c.transform_pixels(i, o);
    #[cfg(not(feature = "compare-mox"))]
    let control_result = &expected;
    #[cfg(feature = "compare-mox")]
    let control = compare::build(from, to, fi, fo);
    #[cfg(feature = "compare-mox")]
    let control_result = {
        let mut out = vec![0; expected.len()];
        control(&input, &mut out);
        let reference = reference.as_ref().unwrap();
        let (mae, max) = compare::error(&expected, reference, fo);
        let (mox_mae, mox_max) = compare::error(&out, reference, fo);
        if !direct {
            accuracy = format!("{mae:.9},{max},,");
        }
        accuracy.push_str(&format!(",{mox_mae:.9},{mox_max}"));
        out
    };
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
    let mut rate = std::env::var_os("LCMS_BENCH_STEADY").map(|_| rate::Guard::new());
    for round in 0..warmups + rounds {
        let mut attempts = 0u32;
        let ns = loop {
            attempts += 1;
            #[cfg(target_os = "macos")]
            let mut sample = filter.map(|_| load::Sample::start());
            let mut ns = [0.; 4];
            let mut stable = true;
            for index in orders[round % orders.len()] {
                let oracle = match index {
                    0 => control_result.as_slice(),
                    1 => &other,
                    _ => &expected,
                };
                for (out, &reference) in result.iter_mut().zip(oracle) {
                    *out = !reference;
                }
                if let Some(rate) = &mut rate {
                    stable &= rate.ratio() <= 1250;
                }
                let mut measure = || match index {
                    0 => time(&input, &mut result, &control),
                    1 if direct => {
                        let plan = alternate.as_ref().unwrap();
                        let scratch = alternate_scratch.as_mut().unwrap();
                        time(&input, &mut result, |i, o| plan.apply(scratch, i, o))
                    }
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
                if let Some(rate) = &mut rate {
                    stable &= rate.ratio() <= 1250;
                }
                if let Some(pos) = result.iter().zip(oracle).position(|(o, r)| o != r) {
                    panic!(
                        "{name} backend {index} at byte {pos}: {} vs {}",
                        result[pos], oracle[pos]
                    );
                }
            }
            #[cfg(target_os = "macos")]
            if let (Some(cores), Some(s)) = (filter, sample) {
                stable &= s.accept(cores);
            }
            if round >= warmups && !stable {
                assert!(attempts < 3000, "sustained host load during {name}");
                if attempts.is_multiple_of(5) {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                continue;
            }
            break ns;
        };
        if round >= warmups {
            println!(
                "{name},{},{:.6},{extra},{:.6},{:.6},{:.6},{attempts},{accuracy}",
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
    let (first, last) = if cfg!(feature = "compare-mox") {
        ("mox_ns", ",mox_mae,mox_max")
    } else {
        ("c_ns", "")
    };
    println!(
        "case,round,{first},other,other_ns,previous_ns,new_ns,attempts,default_mae,default_max,direct_mae,direct_max{last}"
    );
    let gray = include_bytes!("../../../graylcms2.icc");
    let screen = patched::Profile::srgb().save().unwrap();
    let p3 = throughput_profiles::display_p3();
    let adobe = throughput_profiles::adobe_rgb();
    let mut cmy = throughput_profiles::synthetic_rgb_icc();
    cmy[12..16].copy_from_slice(b"prtr");
    cmy[16..20].copy_from_slice(b"CMY ");
    cmy[132..136].copy_from_slice(b"B2A0");
    run("Gray16-CMYK16", gray, CMYK, F::GRAY_16, F::CMYK_16);
    run("Gray16-CMY16", gray, &cmy, F::GRAY_16, F::CMY_16);
    run("Gray16-RGB8", gray, &screen, F::GRAY_16, F::RGB_8);
    run("Gray16-RGB16", gray, &screen, F::GRAY_16, F::RGB_16);
    run("P3-sRGB8", &p3, &screen, F::RGB_8, F::RGB_8);
    run("P3-sRGBA8+A", &p3, &screen, F::RGBA_8, F::RGBA_8);
    run("P3-ARGB8-BGRA8+A", &p3, &screen, F::ARGB_8, F::BGRA_8);
    run("sRGB-P3-8", &screen, &p3, F::RGB_8, F::RGB_8);
    run("Adobe-sRGB8", &adobe, &screen, F::RGB_8, F::RGB_8);
    run("P3-RGB8-sRGB16", &p3, &screen, F::RGB_8, F::RGB_16);
    run("P3-sRGB16", &p3, &screen, F::RGB_16, F::RGB_16);
    run("P3-sRGBA16+A", &p3, &screen, F::RGBA_16, F::RGBA_16);
    run("sRGB-P3-16", &screen, &p3, F::RGB_16, F::RGB_16);
    run("Adobe-sRGB16", &adobe, &screen, F::RGB_16, F::RGB_16);
}
