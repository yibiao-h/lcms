//! Optional macOS load filter. The transform loop itself has no instrumentation.
use std::{sync::OnceLock, time::Instant};

fn thread_ns() -> u64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: t points to a writable timespec for the duration of the call.
    assert_eq!(
        unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) },
        0
    );
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

#[allow(deprecated)]
fn ticks() -> [u32; 4] {
    static HOST: OnceLock<u32> = OnceLock::new();
    // SAFETY: obtain one process-local host port and keep it until exit.
    let host = *HOST.get_or_init(|| unsafe { libc::mach_host_self() });
    let mut ticks = [0u32; 4];
    let mut count = ticks.len() as u32;
    // SAFETY: HOST_CPU_LOAD_INFO returns four integer counters. The count
    // parameter supplies the capacity in integers and receives the item count.
    let status = unsafe {
        libc::host_statistics(
            host,
            libc::HOST_CPU_LOAD_INFO,
            ticks.as_mut_ptr().cast(),
            &mut count,
        )
    };
    assert_eq!((status, count), (0, 4));
    ticks
}

pub struct Sample {
    ticks: [u32; 4],
    start: Instant,
    cpu: u64,
    share: f64,
}

impl Sample {
    pub fn start() -> Self {
        Self {
            ticks: ticks(),
            start: Instant::now(),
            cpu: 0,
            share: 1.0,
        }
    }
    pub fn measure(&mut self, f: impl FnOnce() -> f64) -> f64 {
        let cpu = thread_ns();
        let ns_per_pixel = f();
        let cpu = thread_ns() - cpu;
        self.cpu += cpu;
        self.share = self
            .share
            .min(cpu as f64 / (ns_per_pixel * (super::PIXELS * super::LOOPS) as f64));
        ns_per_pixel
    }
    pub fn accept(&self, cores: usize) -> bool {
        let end = ticks();
        let elapsed = self.start.elapsed().as_secs_f64();
        let delta: [u32; 4] = std::array::from_fn(|i| end[i].wrapping_sub(self.ticks[i]));
        let total = delta.iter().sum::<u32>();
        if total == 0 || self.share < 0.98 {
            return false;
        }
        let busy = 1.0 - f64::from(delta[libc::CPU_STATE_IDLE as usize]) / f64::from(total);
        let measured = (self.cpu as f64 * 1e-9) / elapsed / cores as f64;
        busy - measured <= 0.20
    }
}
