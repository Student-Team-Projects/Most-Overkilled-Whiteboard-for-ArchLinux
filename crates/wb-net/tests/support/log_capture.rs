//! Captures both application logs and dependency tracing for rendezvous privacy checks.
// Poisoned fixture locks must fail the test immediately.
#![allow(clippy::unwrap_used)]

use std::sync::{
    Arc, Mutex, Once, OnceLock,
    atomic::{AtomicU64, Ordering},
};
use tracing::{
    Event, Metadata, Subscriber,
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};

use super::config::INITIAL_TRACE_SPAN;

static LOGGER: CaptureLogger = CaptureLogger;
static LOGGER_INIT: Once = Once::new();
static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static TRACES: OnceLock<TraceCapture> = OnceLock::new();

struct CaptureLogger;

impl log::Log for CaptureLogger {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        LOGS.lock().unwrap().push(record.args().to_string());
    }

    fn flush(&self) {}
}

pub fn capture_logs() {
    LOGGER_INIT.call_once(|| {
        assert!(
            log::set_logger(&LOGGER).is_ok(),
            "test logger could not be installed"
        );
        log::set_max_level(log::LevelFilter::Trace);
    });
    LOGS.lock().unwrap().clear();
}

pub fn logs() -> String {
    LOGS.lock().unwrap().join("\n")
}

#[derive(Clone)]
pub struct TraceCapture {
    records: Arc<Mutex<Vec<String>>>,
    next_span: Arc<AtomicU64>,
}

impl TraceCapture {
    pub fn install() -> Self {
        TRACES
            .get_or_init(|| {
                let capture = Self {
                    records: Arc::default(),
                    next_span: Arc::new(AtomicU64::new(INITIAL_TRACE_SPAN)),
                };
                tracing::subscriber::set_global_default(capture.clone()).unwrap();
                capture
            })
            .clone()
    }

    pub fn text(&self) -> String {
        self.records.lock().unwrap().join("\n")
    }
}

struct Fields(String);

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write;
        write!(self.0, " {field}={value:?}").unwrap();
    }
}

impl Subscriber for TraceCapture {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, attrs: &Attributes<'_>) -> Id {
        let mut fields = Fields(attrs.metadata().target().to_owned());
        attrs.record(&mut fields);
        self.records.lock().unwrap().push(fields.0);
        Id::from_u64(self.next_span.fetch_add(1, Ordering::Relaxed))
    }

    fn record(&self, _: &Id, values: &Record<'_>) {
        let mut fields = Fields(String::new());
        values.record(&mut fields);
        self.records.lock().unwrap().push(fields.0);
    }

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut fields = Fields(event.metadata().target().to_owned());
        event.record(&mut fields);
        self.records.lock().unwrap().push(fields.0);
    }

    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}
