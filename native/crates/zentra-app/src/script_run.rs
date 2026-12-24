//! The thread that runs script indicators. Compiled scripts stay on it (a V8 isolate cannot
//! move), one run at a time; of the waiting runs of one instance only the newest is kept.

use std::sync::{Arc, Mutex, mpsc};

use zentra_algo::script::{ComparisonBars, Inputs, PreparedBars, RunOptions, ScriptError, ScriptResult, run_prepared};
use zentra_core::Ohlcv;
use zentra_script::JsScript;

use super::cell::ChartKey;

/// Compiled scripts kept: each holds an isolate.
const CACHE: usize = 8;

pub struct Job {
    pub key: ChartKey,
    pub instance: String,
    pub run: u64,
    pub source: Arc<str>,
    pub bars: Vec<Ohlcv>,
    pub inputs: Inputs,
    pub comparisons: ComparisonBars,
    /// Only read the title, pane and inputs: no bars, and a runtime error keeps what was declared.
    pub prepare: bool,
}

pub struct Done {
    pub key: ChartKey,
    pub instance: String,
    pub run: u64,
    pub prepare: bool,
    pub result: Result<ScriptResult, ScriptError>,
}

pub struct Runner {
    jobs: mpsc::Sender<Job>,
    done: Arc<Mutex<Vec<Done>>>,
}

impl Runner {
    pub fn start() -> Self {
        let (jobs, incoming) = mpsc::channel::<Job>();
        let done = Arc::new(Mutex::new(Vec::new()));
        let inbox = done.clone();
        // A failed spawn drops the receiver: `submit` then says so.
        let _ = std::thread::Builder::new().name("zentra-scripts".into()).spawn(move || work(incoming, &inbox));
        Runner { jobs, done }
    }

    /// False when the thread is gone.
    pub fn submit(&self, job: Job) -> bool {
        self.jobs.send(job).is_ok()
    }

    pub fn take_done(&self) -> Vec<Done> {
        self.done.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default()
    }
}

fn work(incoming: mpsc::Receiver<Job>, inbox: &Mutex<Vec<Done>>) {
    let mut cache: Vec<(Arc<str>, JsScript)> = Vec::new();
    let mut queue: Vec<Job> = Vec::new();
    loop {
        if queue.is_empty() {
            let Ok(next) = incoming.recv() else { return };
            queue.push(next);
        }
        for next in incoming.try_iter() {
            queue.retain(|q| q.key != next.key || q.instance != next.instance);
            queue.push(next);
        }
        let job = queue.remove(0);
        let result = run(&mut cache, &job);
        if let Ok(mut d) = inbox.lock() {
            d.push(Done { key: job.key, instance: job.instance, run: job.run, prepare: job.prepare, result });
        }
    }
}

fn run(cache: &mut Vec<(Arc<str>, JsScript)>, job: &Job) -> Result<ScriptResult, ScriptError> {
    let script = match cache.iter().position(|c| c.0 == job.source) {
        Some(at) => cache.remove(at).1,
        None => JsScript::compile(&job.source)?,
    };
    let data = PreparedBars::new(job.bars.clone(), &job.comparisons);
    let out = run_prepared(&script, &data, &job.inputs, RunOptions { tolerant: job.prepare, headless: job.prepare });
    if cache.len() >= CACHE {
        cache.remove(0);
    }
    cache.push((job.source.clone(), script));
    out
}
