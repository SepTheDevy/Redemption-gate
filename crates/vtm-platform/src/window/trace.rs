//! Optional neutral log of what the platform layer delivered to the engine.
//!
//! One record per delivered item (window event, key / character / mouse event, clock read, clipboard access). A record
//! is `<seq>\t<subsystem>\t<op>\t<text>`; `<text>` is space-separated `name=value` fields. Nothing in a record depends on
//! memory addresses. Values that legitimately differ between runs (real clock readings) are written as
//! `timing:<name>=<value>` fields, so a comparer can drop them. The log is meant to feed the later dump streams.

use std::fmt;
use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

/// The platform subsystem a record comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Subsystem {
    Window,
    Input,
    Time,
    Clip,
}

impl Subsystem {
    pub const fn as_str(self) -> &'static str {
        match self {
            Subsystem::Window => "window",
            Subsystem::Input => "input",
            Subsystem::Time => "time",
            Subsystem::Clip => "clip",
        }
    }
}

impl fmt::Display for Subsystem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One trace record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceRecord {
    /// 1, 2, ... in delivery order, across all subsystems sharing the same [`Trace`].
    pub seq: u64,
    pub sub: Subsystem,
    pub op: &'static str,
    pub text: String,
}

impl fmt::Display for TraceRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}\t{}\t{}\t{}", self.seq, self.sub, self.op, self.text)
    }
}

/// Where trace records go.
pub trait TraceSink: Send {
    fn record(&mut self, rec: &TraceRecord);
}

/// Writes each record as one line and flushes it (the process may end abruptly).
pub struct LineSink<W: Write + Send>(pub W);

impl<W: Write + Send> TraceSink for LineSink<W> {
    fn record(&mut self, rec: &TraceRecord) {
        // A trace that cannot be written must not disturb the engine.
        let _ = writeln!(self.0, "{rec}").and_then(|()| self.0.flush());
    }
}

/// Keeps the records in memory (tests, in-process comparison).
#[derive(Clone, Default)]
pub struct MemorySink(Arc<Mutex<Vec<TraceRecord>>>);

impl MemorySink {
    pub fn new() -> Self {
        Self::default()
    }

    /// The records so far, as lines.
    pub fn lines(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    /// The records so far.
    pub fn records(&self) -> Vec<TraceRecord> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl TraceSink for MemorySink {
    fn record(&mut self, rec: &TraceRecord) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(rec.clone());
    }
}

struct Shared {
    seq: u64,
    sink: Box<dyn TraceSink>,
}

/// A cheap, cloneable trace handle; the platform objects each hold one. Off by default.
#[derive(Clone, Default)]
pub struct Trace(Option<Arc<Mutex<Shared>>>);

impl Trace {
    /// No tracing.
    pub fn off() -> Self {
        Trace(None)
    }

    /// Trace into `sink`. Clones of the returned handle share the sink and the sequence numbering.
    pub fn new(sink: impl TraceSink + 'static) -> Self {
        Trace(Some(Arc::new(Mutex::new(Shared {
            seq: 0,
            sink: Box::new(sink),
        }))))
    }

    pub fn is_on(&self) -> bool {
        self.0.is_some()
    }

    /// Record one item. `text` is only evaluated when tracing is on.
    pub fn emit(&self, sub: Subsystem, op: &'static str, text: impl FnOnce() -> String) {
        if let Some(shared) = &self.0 {
            let text = text();
            let mut s = shared.lock().unwrap_or_else(PoisonError::into_inner);
            s.seq += 1;
            let rec = TraceRecord {
                seq: s.seq,
                sub,
                op,
                text,
            };
            s.sink.record(&rec);
        }
    }
}

impl fmt::Debug for Trace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.is_on() {
            "Trace(on)"
        } else {
            "Trace(off)"
        })
    }
}
