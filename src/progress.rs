use std::cell::RefCell;
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct Snapshot {
    pub phase: String,
    pub total: u64,
    pub done: u64,
    pub files: usize,
    pub finished: usize,
    pub file: String,
    pub file_total: u64,
    pub file_done: u64,
    pub started: Instant,
}

impl Snapshot {
    pub fn fraction(&self) -> Option<f32> {
        if self.total > 0 {
            Some((self.done as f64 / self.total as f64).min(1.0) as f32)
        } else if self.files > 0 {
            Some((self.finished as f32 / self.files as f32).min(1.0))
        } else {
            None
        }
    }

    pub fn remaining(&self) -> Option<Duration> {
        let elapsed = self.started.elapsed().as_secs_f64();
        if self.done == 0 || self.total == 0 || elapsed < 0.5 {
            return None;
        }
        let seconds = self.total.saturating_sub(self.done) as f64 * elapsed / self.done as f64;
        Duration::try_from_secs_f64(seconds).ok()
    }
}

pub struct Control {
    pub cancel: rars::ReadCancellation,
    state: Mutex<Snapshot>,
}

impl Control {
    pub fn new(phase: &str, total: u64, files: usize) -> Arc<Self> {
        Arc::new(Self {
            cancel: rars::ReadCancellation::new(),
            state: Mutex::new(Snapshot {
                phase: phase.into(),
                total,
                done: 0,
                files,
                finished: 0,
                file: String::new(),
                file_total: 0,
                file_done: 0,
                started: Instant::now(),
            }),
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        self.state.lock().expect("progress lock poisoned").clone()
    }

    pub fn check(&self) -> io::Result<()> {
        if self.cancel.is_cancelled() {
            Err(io::Error::other("Cancelled by user"))
        } else {
            Ok(())
        }
    }

    fn advance(&self, name: &str, size: u64, done: u64, delta: u64) {
        let mut s = self.state.lock().expect("progress lock poisoned");
        s.file = name.into();
        s.file_total = size;
        s.file_done = done;
        s.done = s.done.saturating_add(delta);
    }
}

impl rars::WriteProgress for Control {
    fn report(&self, event: rars::WriteProgressEvent<'_>) {
        use rars::{WriteOperation, WriteProgressEvent};
        let mut s = self.state.lock().expect("progress lock poisoned");
        match event {
            WriteProgressEvent::OperationStarted {
                operation,
                total_bytes,
                total_entries,
                ..
            } => {
                s.phase = match operation {
                    WriteOperation::Compression => "Compressing files",
                    WriteOperation::Emission => "Writing archive",
                    _ => "Preparing archive",
                }
                .into();
                s.total = total_bytes.unwrap_or(0);
                s.files = total_entries.unwrap_or(0);
                s.done = 0;
                s.finished = 0;
                s.file.clear();
                s.file_total = 0;
                s.file_done = 0;
                s.started = Instant::now();
            }
            WriteProgressEvent::EntryStarted {
                name, input_bytes, ..
            } => {
                s.file = String::from_utf8_lossy(name).into_owned();
                s.file_total = input_bytes;
                s.file_done = 0;
            }
            WriteProgressEvent::EntryFinished {
                name, input_bytes, ..
            } => {
                s.file = String::from_utf8_lossy(name).into_owned();
                s.file_total = input_bytes;
                s.file_done = input_bytes;
                s.finished += 1;
            }
            WriteProgressEvent::Advanced {
                completed_bytes,
                total_bytes,
                ..
            } => {
                s.done = completed_bytes;
                s.total = total_bytes;
            }
            WriteProgressEvent::BytesWritten { completed_bytes } => {
                s.done = completed_bytes;
            }
            _ => {}
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<Control>>> = const { RefCell::new(None) };
}

pub fn current() -> Option<Arc<Control>> {
    CURRENT.with(|c| c.borrow().clone())
}

pub fn run<T>(control: Arc<Control>, work: impl FnOnce() -> T) -> T {
    struct Reset(Option<Arc<Control>>);
    impl Drop for Reset {
        fn drop(&mut self) {
            CURRENT.with(|c| *c.borrow_mut() = self.0.take());
        }
    }
    let _reset = Reset(CURRENT.with(|c| c.replace(Some(control))));
    work()
}

pub fn check() -> io::Result<()> {
    current().map_or(Ok(()), |c| c.check())
}

pub fn phase(name: &str, total: u64, files: usize) {
    if let Some(c) = current() {
        *c.state.lock().expect("progress lock poisoned") = Snapshot {
            phase: name.into(),
            total,
            files,
            done: 0,
            finished: 0,
            file: String::new(),
            file_total: 0,
            file_done: 0,
            started: Instant::now(),
        };
    }
}

pub struct TrackedWriter<W> {
    inner: W,
    control: Option<Arc<Control>>,
    name: String,
    size: u64,
    done: u64,
    finished: bool,
}

impl<W: Write> TrackedWriter<W> {
    pub fn new(inner: W, name: &str, size: u64) -> Self {
        let control = current();
        if let Some(c) = &control {
            c.advance(name, size, 0, 0);
        }
        Self {
            inner,
            control,
            name: name.into(),
            size,
            done: 0,
            finished: false,
        }
    }
}

impl<W: Write> Write for TrackedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Some(c) = &self.control {
            c.check()?;
        }
        let n = self.inner.write(&buf[..buf.len().min(64 * 1024)])?;
        self.done += n as u64;
        if let Some(c) = &self.control {
            c.advance(&self.name, self.size, self.done, n as u64);
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Some(c) = &self.control {
            c.check()?;
        }
        self.inner.flush()?;
        if !self.finished {
            if let Some(c) = &self.control {
                c.state.lock().expect("progress lock poisoned").finished += 1;
            }
            self.finished = true;
        }
        Ok(())
    }
}

pub fn copy(
    name: &str,
    size: u64,
    reader: &mut (impl Read + ?Sized),
    writer: impl Write,
) -> io::Result<u64> {
    let mut writer = TrackedWriter::new(writer, name, size);
    let copied = copy_untracked(reader, &mut writer)?;
    writer.flush()?;
    Ok(copied)
}

pub fn copy_untracked(
    reader: &mut (impl Read + ?Sized),
    writer: &mut (impl Write + ?Sized),
) -> io::Result<u64> {
    let mut buf = [0; 64 * 1024];
    let mut count = 0;
    loop {
        check()?;
        let n = reader.read(&mut buf)?;
        if n == 0 {
            return Ok(count);
        }
        writer.write_all(&buf[..n])?;
        count += n as u64;
    }
}

pub fn start_file(name: &str, size: u64) {
    if let Some(c) = current() {
        c.advance(name, size, 0, 0);
    }
}

pub fn finish_file() {
    if let Some(c) = current() {
        c.state.lock().expect("progress lock poisoned").finished += 1;
    }
}

pub struct CancellableReader<R>(pub R);

impl<R: Read> Read for CancellableReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        check()?;
        self.0.read(buf)
    }
}

pub struct FileReader<R>(pub R);

impl<R: Read> Read for FileReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        check()?;
        let n = self.0.read(buf)?;
        if let Some(c) = current() {
            let mut s = c.state.lock().expect("progress lock poisoned");
            let delta = (n as u64).min(s.file_total.saturating_sub(s.file_done));
            s.file_done += delta;
            s.done = s.done.saturating_add(delta);
        }
        Ok(n)
    }
}

pub struct CancellableWriter<W>(pub W);

impl<W: Write> Write for CancellableWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        check()?;
        self.0.write(&buf[..buf.len().min(64 * 1024)])
    }
    fn flush(&mut self) -> io::Result<()> {
        check()?;
        self.0.flush()
    }
}

impl<W: io::Seek> io::Seek for CancellableWriter<W> {
    fn seek(&mut self, pos: io::SeekFrom) -> io::Result<u64> {
        check()?;
        self.0.seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_counts_each_file_and_each_byte_once() {
        let c = Control::new("Extracting", 8, 2);
        run(c.clone(), || {
            copy("first", 3, &mut &b"abc"[..], io::sink()).unwrap();
            let mut w = TrackedWriter::new(io::sink(), "second", 5);
            w.write_all(b"de").unwrap();
            let s = c.snapshot();
            assert_eq!(
                (s.done, s.finished, s.file_done, s.file_total),
                (5, 1, 2, 5)
            );
            assert_eq!(s.fraction(), Some(0.625));
            w.write_all(b"fgh").unwrap();
            w.flush().unwrap();
            w.flush().unwrap();
        });
        let s = c.snapshot();
        assert_eq!((s.done, s.finished), (8, 2));
        assert_eq!(s.fraction(), Some(1.0));
    }

    #[test]
    fn cancel_stops_writes_before_they_reach_the_destination() {
        let c = Control::new("Extracting", 6, 1);
        let mut output = Vec::new();
        run(c.clone(), || {
            let mut w = TrackedWriter::new(&mut output, "file", 6);
            w.write_all(b"abc").unwrap();
            c.cancel.cancel();
            assert!(
                w.write_all(b"def")
                    .unwrap_err()
                    .to_string()
                    .contains("Cancelled")
            );
        });
        assert_eq!(output, b"abc");
        assert_eq!(c.snapshot().finished, 0);
    }

    #[test]
    fn cancellation_during_copy_stops_before_reading_the_remaining_data() {
        struct CancelOnRead {
            control: Arc<Control>,
            reads: usize,
        }
        impl Read for CancelOnRead {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.reads += 1;
                if self.reads == 2 {
                    self.control.cancel.cancel();
                }
                buf.fill(42);
                Ok(buf.len())
            }
        }
        let c = Control::new("Extracting", 1_000_000, 1);
        let mut reader = CancelOnRead {
            control: c.clone(),
            reads: 0,
        };
        let mut output = Vec::new();
        assert!(
            run(c.clone(), || copy(
                "movie.mp4",
                1_000_000,
                &mut reader,
                &mut output
            ))
            .is_err()
        );
        assert_eq!(reader.reads, 2);
        assert_eq!(output.len(), 64 * 1024);
        assert_eq!(c.snapshot().done, 64 * 1024);
        assert_eq!(c.snapshot().finished, 0);
    }

    #[test]
    fn eta_handles_unknown_zero_and_completed_totals() {
        let c = Control::new("Extracting", 0, 0);
        assert_eq!(c.snapshot().fraction(), None);
        assert_eq!(c.snapshot().remaining(), None);
        {
            let mut s = c.state.lock().unwrap();
            s.total = 100;
            s.done = 25;
            s.started = Instant::now() - Duration::from_secs(2);
        }
        let eta = c.snapshot().remaining().unwrap().as_secs_f64();
        assert!((5.9..6.5).contains(&eta));
        c.state.lock().unwrap().done = 100;
        assert_eq!(c.snapshot().remaining(), Some(Duration::ZERO));
    }
}
