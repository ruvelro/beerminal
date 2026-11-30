//! Background threads that move bytes between the PTY and the emulator.

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

use alacritty_terminal::sync::FairMutex;
use beerminal_core::ports::{EventSink, SessionEvent};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fs::{fcntl_getfl, fcntl_setfl, OFlags};

use crate::emulator::Emulator;

const READ_BUFFER_SIZE: usize = 64 * 1024;

/// Makes reads and writes on the PTY block, as the threads below expect.
pub(crate) fn make_blocking(file: &File) -> std::io::Result<()> {
    let flags = fcntl_getfl(file)?;
    fcntl_setfl(file, flags.difference(OFlags::NONBLOCK))?;
    Ok(())
}

/// Reads the PTY until it closes, feeding the emulator and notifying `sink`.
pub(crate) fn run_reader(mut pty: File, emulator: Arc<FairMutex<Emulator>>, sink: EventSink) {
    let mut buffer = vec![0u8; READ_BUFFER_SIZE];
    loop {
        let deadline = emulator.lock().sync_deadline();
        if let Some(deadline) = deadline {
            if !readable_before(&pty, deadline) {
                // The program held the screen too long: show what there is.
                emulator.lock().stop_sync();
                sink(SessionEvent::ContentChanged);
                continue;
            }
        }
        match pty.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                emulator.lock().process(&buffer[..read]);
                sink(SessionEvent::ContentChanged);
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            // macOS reports the end of a PTY as an I/O error.
            Err(_) => break,
        }
    }
    sink(SessionEvent::Exited);
}

/// Writes queued input to the PTY until the queue or the PTY closes.
pub(crate) fn run_writer(mut pty: File, input: Receiver<Vec<u8>>) {
    for bytes in input {
        if pty.write_all(&bytes).is_err() {
            break;
        }
    }
}

/// Waits until `pty` has data or `deadline` passes. Returns whether there is data.
fn readable_before(pty: &File, deadline: Instant) -> bool {
    let remaining = deadline.saturating_duration_since(Instant::now());
    let timeout = Timespec {
        tv_sec: i64::try_from(remaining.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: remaining.subsec_nanos().into(),
    };
    let mut fds = [PollFd::new(pty, PollFlags::IN)];
    // On error, fall through to the read, which will report it properly.
    poll(&mut fds, Some(&timeout)).map_or(true, |ready| ready > 0)
}
