//! The iOS watchdog: pings the main queue once a second from its own thread,
//! and when an answer takes longer than the threshold, suspends the main thread
//! just long enough to copy its return addresses.

use std::ffi::{CStr, c_int, c_void};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dispatch2::DispatchQueue;
use tauri::{Emitter, Manager};

use super::{HangWatch, Samples, Step};
use crate::diagnostics::Diagnostics;

const PING_INTERVAL: Duration = Duration::from_secs(1);
const WAIT_SLICE: Duration = Duration::from_millis(500);
const MAX_FRAMES: usize = 48;
/// Tells the frontend a report is waiting in `take_main_thread_hangs`.
pub const HANG_EVENT: &str = "native-main-thread-hang";

/// Where the main thread lives, read on the main thread at setup.
#[derive(Clone, Copy)]
struct MainThread {
    port: libc::mach_port_t,
    stack_low: u64,
    stack_high: u64,
}

/// Start the watchdog. Call on the main thread.
pub fn start_watchdog<R: tauri::Runtime>(app: tauri::AppHandle<R>) {
    // SAFETY: plain queries about the calling thread.
    let main = unsafe {
        if libc::pthread_main_np() != 1 {
            tracing::warn!("Hang watchdog not started: setup is off the main thread");
            return;
        }
        let thread = libc::pthread_self();
        let high = libc::pthread_get_stackaddr_np(thread) as u64;
        let size = libc::pthread_get_stacksize_np(thread) as u64;
        MainThread {
            // Valid for the thread's lifetime, which is the app's.
            port: libc::pthread_mach_thread_np(thread),
            stack_low: high.saturating_sub(size),
            stack_high: high,
        }
    };
    let spawned = std::thread::Builder::new()
        .name("main-thread-watchdog".into())
        .spawn(move || watch(app, main));
    if let Err(error) = spawned {
        tracing::warn!(%error, "Hang watchdog not started");
    }
}

fn watch<R: tauri::Runtime>(app: tauri::AppHandle<R>, main: MainThread) {
    // One ping is outstanding at a time, so any answer is the current one's.
    let (answers, answered) = mpsc::channel::<()>();
    loop {
        std::thread::sleep(PING_INTERVAL);
        let answer = answers.clone();
        DispatchQueue::main().exec_async(move || {
            let _ = answer.send(());
        });
        let mut hang = HangWatch::default();
        let mut samples = Samples::default();
        loop {
            let waiting = Instant::now();
            let reply = answered.recv_timeout(WAIT_SLICE);
            let step = hang.waited(waiting.elapsed(), WAIT_SLICE);
            match reply {
                Ok(_) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            if step == Step::Sample {
                samples.push(sample(main));
            }
        }
        let Some(duration) = hang.hang() else {
            continue;
        };
        // Wall-clock time runs on through device sleep and `duration` does not,
        // so count back from now.
        let started_at_ms = epoch_ms(SystemTime::now()).saturating_sub(duration.as_millis() as u64);
        let report = samples.into_hang(started_at_ms, duration, describe_stack);
        tracing::warn!(
            duration_ms = report.duration_ms,
            stack = %report.stack.join(" | "),
            "Main thread hang"
        );
        if let Some(state) = app.try_state::<Diagnostics>()
            && let Ok(mut hangs) = state.hangs.lock()
        {
            hangs.push(report);
        }
        let _ = app.emit(HANG_EVENT, ());
    }
}

fn epoch_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Raw return addresses only: symbol lookup takes the loader's lock, which the
/// stuck main thread may hold, so it waits until the main thread answers.
fn sample(main: MainThread) -> Vec<u64> {
    let mut addresses = [0u64; MAX_FRAMES];
    // SAFETY: see `capture`.
    let count = unsafe { capture(main, &mut addresses) };
    addresses[..count].to_vec()
}

fn describe_stack(addresses: Vec<u64>) -> Vec<String> {
    addresses.into_iter().map(describe).collect()
}

#[cfg(target_arch = "aarch64")]
#[repr(C)]
#[derive(Default)]
struct ArmThreadState64 {
    x: [u64; 29],
    fp: u64,
    lr: u64,
    sp: u64,
    pc: u64,
    cpsr: u32,
    flags: u32,
}

#[cfg(target_arch = "aarch64")]
const ARM_THREAD_STATE64: c_int = 6;

unsafe extern "C" {
    fn thread_suspend(thread: libc::mach_port_t) -> libc::kern_return_t;
    fn thread_resume(thread: libc::mach_port_t) -> libc::kern_return_t;
    fn thread_get_state(
        thread: libc::mach_port_t,
        flavor: c_int,
        state: *mut u32,
        count: *mut u32,
    ) -> libc::kern_return_t;
}

/// Past this many bytes from an exported symbol, the frame is not in it.
const MAX_SYMBOL_DISTANCE: u64 = 0x1_0000;

/// Return addresses carry pointer-authentication bits in arm64e system code.
const ADDRESS_MASK: u64 = 0x0000_000f_ffff_ffff;

/// Copy the main thread's return addresses by walking its frame-pointer chain.
///
/// # Safety
///
/// While the main thread is suspended this neither allocates nor takes a lock,
/// since the main thread may hold the allocator's or the loader's. Every read
/// is bounds-checked to the main thread's own stack, which stays mapped.
#[cfg(target_arch = "aarch64")]
unsafe fn capture(main: MainThread, out: &mut [u64; MAX_FRAMES]) -> usize {
    if unsafe { thread_suspend(main.port) } != 0 {
        return 0;
    }
    let mut state = ArmThreadState64::default();
    let mut words = (size_of::<ArmThreadState64>() / size_of::<u32>()) as u32;
    let mut count = 0;
    let read = unsafe {
        thread_get_state(
            main.port,
            ARM_THREAD_STATE64,
            (&raw mut state).cast(),
            &raw mut words,
        )
    };
    if read == 0 {
        push(out, &mut count, state.pc);
        // A leaf function has not saved its return address yet.
        push(out, &mut count, state.lr);
        // Frame pointers are not signed, only return addresses.
        let mut frame = state.fp;
        while count < MAX_FRAMES
            && frame.is_multiple_of(8)
            && frame >= main.stack_low
            // Never `frame + 16`: an unmasked frame pointer may be near u64::MAX.
            && frame <= main.stack_high.saturating_sub(16)
        {
            // SAFETY: bounds-checked to the suspended thread's stack above.
            let (caller, returns_to) = unsafe {
                (
                    std::ptr::read_volatile(frame as *const u64),
                    std::ptr::read_volatile((frame + 8) as *const u64),
                )
            };
            if returns_to == 0 {
                break;
            }
            push(out, &mut count, returns_to);
            if caller <= frame {
                break;
            }
            frame = caller;
        }
    }
    unsafe { thread_resume(main.port) };
    count
}

/// Append one return address, without pointer-authentication bits or repeats.
#[cfg(target_arch = "aarch64")]
fn push(out: &mut [u64; MAX_FRAMES], count: &mut usize, address: u64) {
    let address = address & ADDRESS_MASK;
    if address != 0 && *count < MAX_FRAMES && (*count == 0 || out[*count - 1] != address) {
        out[*count] = address;
        *count += 1;
    }
}

/// The x86_64 simulator still reports hangs, without a stack.
#[cfg(not(target_arch = "aarch64"))]
unsafe fn capture(_main: MainThread, _out: &mut [u64; MAX_FRAMES]) -> usize {
    0
}

/// `image+0xoffset`, then the nearest exported symbol when there is one. The
/// offset symbolicates against the build's dSYM or the OS version's symbols.
fn describe(address: u64) -> String {
    let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };
    // SAFETY: dladdr only reads loader tables; the main thread runs again.
    if unsafe { libc::dladdr(address as *const c_void, &mut info) } == 0 || info.dli_fname.is_null()
    {
        return format!("?+0x{address:x}");
    }
    // SAFETY: dladdr returns NUL-terminated strings owned by the loader.
    let path = unsafe { CStr::from_ptr(info.dli_fname) }.to_string_lossy();
    let image = path.rsplit('/').next().unwrap_or_default();
    let offset = address.saturating_sub(info.dli_fbase as usize as u64);
    if info.dli_sname.is_null() {
        return format!("{image}+0x{offset:x}");
    }
    // SAFETY: as above.
    let symbol = unsafe { CStr::from_ptr(info.dli_sname) }.to_string_lossy();
    // A stripped executable's nearest export is its header: no information.
    if symbol == "_mh_execute_header" {
        return format!("{image}+0x{offset:x}");
    }
    let into = address.saturating_sub(info.dli_saddr as usize as u64);
    // That far past an export, the export is only the nearest one, not the
    // function (the app's own stripped code): leave it out.
    if into > MAX_SYMBOL_DISTANCE {
        return format!("{image}+0x{offset:x}");
    }
    let symbol: String = symbol.chars().take(160).collect();
    format!("{image}+0x{offset:x} {symbol}+{into}")
}
