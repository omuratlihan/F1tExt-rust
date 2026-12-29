//! Measurements cover this process only. There is no presentation or
//! window event loop in the synthetic renderer.
use std::{io, time::Instant};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
};

pub(super) const FRAMES: u32 = 120;

struct Sample {
    cpu: u64,
    working: usize,
    peak: usize,
}

fn ticks(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

fn sample() -> io::Result<Sample> {
    let mut times = [FILETIME::default(); 4];
    let mut memory = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: the pseudo-handle is for the current process and is never
    // closed. All outputs are distinct, writable and live through each call.
    let [created, exited, kernel, user] = &mut times;
    unsafe {
        let process = GetCurrentProcess();
        if GetProcessTimes(process, created, exited, kernel, user) == 0
            || K32GetProcessMemoryInfo(process, &mut memory, memory.cb) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(Sample {
        cpu: ticks(*kernel) + ticks(*user),
        working: memory.WorkingSetSize,
        peak: memory.PeakWorkingSetSize,
    })
}

pub(super) fn measure(
    started: Instant,
    mut frame: impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    let ready = started.elapsed();
    let before = sample().map_err(|e| e.to_string())?;
    let redraw = Instant::now();
    for _ in 0..FRAMES {
        frame()?;
    }
    let elapsed = redraw.elapsed();
    let after = sample().map_err(|e| e.to_string())?;
    let cpu = after
        .cpu
        .checked_sub(before.cpu)
        .ok_or("Process times went backwards")?;
    // Include neither readback nor output-file creation in the submission loop.
    println!(
        "Synthetic samples ready_us={} startup_cpu_us={} submissions={FRAMES} submit_us={} redraw_cpu_us={} working_before={} working_after={} peak={}",
        ready.as_micros(),
        before.cpu / 10,
        elapsed.as_micros(),
        cpu / 10,
        before.working,
        after.working,
        after.peak
    );
    Ok(())
}

#[test]
fn process_clock_uses_the_high_word_and_working_set_belongs_to_this_process() {
    assert_eq!(
        ticks(FILETIME {
            dwHighDateTime: 3,
            dwLowDateTime: 9
        }),
        (3 << 32) + 9
    );
    let value = sample().unwrap();
    assert!(value.working > 0 && value.peak >= value.working);
}
