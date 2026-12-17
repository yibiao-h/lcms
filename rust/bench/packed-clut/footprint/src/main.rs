//! A minimal consumer that selects formats at run time and transforms one row.
use lcms::api::{Format, Intent, Plan, Profile, flags};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut profile = || Profile::open(&std::fs::read(args.next().unwrap()).unwrap()).unwrap();
    let src = profile();
    let dst = profile();
    let mut format = || Format::from_u32(u32::from_str_radix(&args.next().unwrap(), 16).unwrap());
    let fi = format();
    let fo = format();
    let plan = Plan::build(
        &src,
        &dst,
        fi,
        fo,
        Intent::RelativeColorimetric,
        flags::NO_CACHE | flags::HIGH_RES_PRECALC | flags::BLACK_POINT_COMPENSATION,
    )
    .unwrap();
    let input: Vec<u8> = (0..4096 * fi.pixel_size())
        .map(|i| (i * 73 + i / 7) as u8)
        .collect();
    let mut output = vec![0; 4096 * fo.pixel_size()];
    plan.apply(&mut plan.scratch(), &input, &mut output);
    std::io::Write::write_all(&mut std::io::stdout(), &output).unwrap();
}
