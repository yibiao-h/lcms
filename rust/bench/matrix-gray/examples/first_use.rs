//! Measure the first Gray16 expansion separately, using a fresh plan per sample.
use before::api as prior;
use candidate::api as patched;
use lcms2::{Flags, Intent, PixelFormat as F, Profile, Transform};
use std::{hint::black_box, time::Instant};

const PIXELS: usize = 1 << 20;

fn run(name: &str, target: &[u8], format: F) {
    let gray = include_bytes!("../../../graylcms2.icc");
    let flags = Flags::NO_CACHE | Flags::HIGHRES_PRECALC | Flags::BLACKPOINT_COMPENSATION;
    let bits = flags.0;
    let reference = Transform::<u8, u8>::new_flags(
        &Profile::new_icc(gray).unwrap(),
        F::GRAY_16,
        &Profile::new_icc(target).unwrap(),
        format,
        Intent::RelativeColorimetric,
        flags,
    )
    .unwrap();
    // The odd factor cycles through every possible input word.
    let input: Vec<u8> = (0..PIXELS)
        .flat_map(|i| (i as u16).wrapping_mul(33547).to_ne_bytes())
        .collect();
    let stride = format.bytes_per_pixel();
    let mut expected = vec![0; PIXELS * stride];
    reference.transform_pixels(&input, &mut expected);
    let mut output = vec![0; expected.len()];

    macro_rules! measure {
        ($api:ident, $pixels:expr, $batch:expr) => {{
            let plan = $api::Plan::build(
                &$api::Profile::open(gray).unwrap(),
                &$api::Profile::open(target).unwrap(),
                $api::Format::from_u32(F::GRAY_16.0),
                $api::Format::from_u32(format.0),
                $api::Intent::RelativeColorimetric,
                bits,
            )
            .unwrap();
            let mut scratch = plan.scratch();
            let output = &mut output[..$pixels * stride];
            let expected = &expected[..output.len()];
            for (o, v) in output.iter_mut().zip(expected) {
                *o = !v;
            }
            let start = Instant::now();
            for (src, dst) in input[..$pixels * 2]
                .chunks($batch * 2)
                .zip(output.chunks_mut($batch * stride))
            {
                plan.apply(&mut scratch, black_box(src), black_box(dst));
            }
            let elapsed = start.elapsed().as_nanos();
            assert!(output == expected);
            elapsed
        }};
    }
    for (pixels, batch) in [
        (65536, 4096),
        (262144, 4096),
        (266240, 4096),
        (524288, 4096),
        (PIXELS, 4096),
        (262144, 262144),
        (PIXELS, PIXELS),
    ] {
        for round in 0..18 {
            let mut times = [0; 2];
            for index in [round % 2, 1 - round % 2] {
                times[index] = if index == 0 {
                    measure!(prior, pixels, batch)
                } else {
                    measure!(patched, pixels, batch)
                };
            }
            println!("{name},{pixels},{batch},{round},{},{}", times[0], times[1]);
        }
    }
}

fn main() {
    println!("case,pixels,batch,round,previous_ns,new_ns");
    run(
        "Gray16-CMYK16",
        include_bytes!("../../../lcms2cmyk.icc"),
        F::CMYK_16,
    );
    run(
        "Gray16-RGB8",
        &patched::Profile::srgb().save().unwrap(),
        F::RGB_8,
    );
}
