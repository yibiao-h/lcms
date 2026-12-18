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
    // Read the per-CPU counters so that adjacent short samples do not
    // depend on the caching interval of the aggregate statistics.
    let mut info = std::ptr::null_mut();
    let (mut cores, mut count) = (0, 0);
    // SAFETY: all out pointers are valid. The kernel returns count integers
    // in a new mapping belonging to the current task on success.
    let status = unsafe {
        libc::host_processor_info(
            host,
            libc::PROCESSOR_CPU_LOAD_INFO,
            &mut cores,
            &mut info,
            &mut count,
        )
    };
    assert_eq!(status, 0);
    assert!(!info.is_null() && cores > 0 && count == 4 * cores);
    let mut ticks = [0u32; 4];
    // SAFETY: the successful call returned exactly count readable integers.
    // No references to the mapping outlive this loop.
    for core in unsafe { std::slice::from_raw_parts(info, count as usize) }
        .as_chunks::<4>()
        .0
    {
        for (sum, &n) in ticks.iter_mut().zip(core) {
            *sum = sum.wrapping_add(n as u32);
        }
    }
    let bytes = count as usize * std::mem::size_of::<libc::integer_t>();
    // SAFETY: release only the mapping obtained above, exactly once.
    let status = unsafe { libc::vm_deallocate(libc::mach_task_self(), info as usize, bytes) };
    assert_eq!(status, 0);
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
