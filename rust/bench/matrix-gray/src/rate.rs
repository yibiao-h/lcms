//! Optional guard for changes in CPU speed on heterogeneous hosts.
//! The independent probe never consumes transform data or a measured time.
use std::{hint::black_box, time::Instant};

#[inline(never)]
fn probe() -> u64 {
    let mut a = black_box(0xf14a_332f_4987_a501_u64);
    let start = Instant::now();
    for _ in 0..524288 {
        a ^= a.rotate_left(19);
        a = a.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    black_box(a);
    start.elapsed().as_nanos() as u64
}

pub struct Guard {
    fastest: u64,
}

impl Guard {
    pub fn new() -> Self {
        Self {
            fastest: (0..24).map(|_| probe()).min().unwrap(),
        }
    }

    pub fn ratio(&mut self) -> u64 {
        let elapsed = probe();
        self.fastest = self.fastest.min(elapsed);
        elapsed * 1000 / self.fastest.max(1)
    }
}
