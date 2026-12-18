//! Common layout subset for a separate no-BPC run with moxcms.
use super::{F, PIXELS};
use moxcms::{ColorProfile, Layout, RenderingIntent, TransformOptions};

pub fn supported(fi: F, fo: F) -> bool {
    matches!(
        (fi, fo),
        (F::GRAY_16, F::RGB_16)
            | (F::RGB_8, F::RGB_8)
            | (F::RGBA_8, F::RGBA_8)
            | (F::RGB_16, F::RGB_16)
            | (F::RGBA_16, F::RGBA_16)
    )
}

fn layout(format: F) -> Layout {
    match format {
        F::GRAY_16 => Layout::Gray,
        F::RGB_8 | F::RGB_16 => Layout::Rgb,
        F::RGBA_8 | F::RGBA_16 => Layout::Rgba,
        _ => unreachable!(),
    }
}

type Convert = Box<dyn Fn(&[u8], &mut [u8])>;

pub fn build(from: &[u8], to: &[u8], fi: F, fo: F) -> Convert {
    let src = ColorProfile::new_from_slice(from).unwrap();
    let dst = ColorProfile::new_from_slice(to).unwrap();
    let options = TransformOptions {
        rendering_intent: RenderingIntent::RelativeColorimetric,
        ..Default::default()
    };
    if matches!(fi, F::RGB_8 | F::RGBA_8) {
        let op = src
            .create_transform_8bit(layout(fi), &dst, layout(fo), options)
            .unwrap();
        Box::new(move |src, dst| op.transform(src, dst).unwrap())
    } else {
        let op = src
            .create_transform_16bit(layout(fi), &dst, layout(fo), options)
            .unwrap();
        Box::new(move |src, dst| {
            op.transform(bytemuck::cast_slice(src), bytemuck::cast_slice_mut(dst))
                .unwrap()
        })
    }
}

pub fn error(actual: &[u8], raw: &[u8], fo: F) -> (f64, u16) {
    let width = fo.bytes_per_pixel();
    if width >= 6 {
        return super::error(actual, raw, width);
    }
    let mut sum = 0_u64;
    let mut max = 0;
    for (a, b) in actual.chunks_exact(width).zip(raw.chunks_exact(width)) {
        for i in 0..3 {
            let delta = a[i].abs_diff(b[i]);
            sum += u64::from(delta);
            max = max.max(delta);
        }
        assert_eq!(&a[3..], &b[3..]);
    }
    (sum as f64 / (3 * PIXELS) as f64, max.into())
}
