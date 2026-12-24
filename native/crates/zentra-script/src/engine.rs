//! Everything that touches V8.

use std::alloc::{Layout, alloc_zeroed, dealloc};
use std::cell::Cell;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Once};

use serde::Deserialize;
use serde_json::Value;
use zentra_algo::script::{BoxOptions, InputOptions, InputType, LabelOptions, PlotOptions, ScriptError, ScriptRun, TargetOptions};
use zentra_algo::ta::Series;
use zentra_core::Ohlcv;

use crate::Limits;

const RUNTIME: &str = include_str!("../js/runtime.generated.js");
const ORIGIN: &str = "zentra-runtime.js";

/// Array buffers live outside the JavaScript heap, so they are counted here.
struct Buffers {
    used: AtomicUsize,
    max: usize,
    refused: AtomicBool,
}

fn layout(len: usize) -> Option<Layout> {
    Layout::from_size_align(len.max(1), 16).ok()
}

/// V8's array buffer allocator, capped at `Buffers::max`.
#[allow(unsafe_code)] // The `v8` crate takes an allocator only as a table of C functions.
mod allocator {
    use super::*;

    unsafe extern "C" fn allocate(b: &Buffers, len: usize) -> *mut c_void {
        let fits = b.used.fetch_add(len, Ordering::Relaxed).checked_add(len).is_some_and(|total| total <= b.max);
        // SAFETY: the layout has a size above zero.
        let data = match layout(len).filter(|_| fits) {
            Some(l) => unsafe { alloc_zeroed(l) },
            None => std::ptr::null_mut(),
        };
        if data.is_null() {
            b.used.fetch_sub(len, Ordering::Relaxed);
            b.refused.store(true, Ordering::Relaxed);
        }
        data.cast()
    }
    unsafe extern "C" fn free(b: &Buffers, data: *mut c_void, len: usize) {
        if let Some(l) = layout(len).filter(|_| !data.is_null()) {
            b.used.fetch_sub(len, Ordering::Relaxed);
            // SAFETY: V8 returns what `allocate` gave it, with the same length.
            unsafe { dealloc(data.cast(), l) }
        }
    }
    unsafe extern "C" fn release(b: *const Buffers) {
        // SAFETY: the pointer came from `Arc::into_raw` below and V8 drops it once.
        drop(unsafe { Arc::from_raw(b) });
    }
    static VTABLE: v8::RustAllocatorVtable<Buffers> = v8::RustAllocatorVtable { allocate, allocate_uninitialized: allocate, free, drop: release, max_allocation_size: None };

    pub(super) fn capped(buffers: Arc<Buffers>) -> v8::UniqueRef<v8::Allocator> {
        // SAFETY: the table matches the handle's type, and the handle lives until `release`.
        unsafe { v8::new_rust_allocator(Arc::into_raw(buffers), &VTABLE) }
    }
}

/// What the heap callback needs.
struct Heap {
    handle: v8::IsolateHandle,
    full: AtomicBool,
}

/// V8 ends the process when the heap is exhausted: stop the script first and give V8 room to do it.
#[allow(unsafe_code)] // A C callback with a data pointer.
unsafe extern "C" fn near_heap_limit(data: *mut c_void, current: usize, _initial: usize) -> usize {
    // SAFETY: `data` is the `Heap` that `Vm` keeps alive longer than its isolate.
    let heap = unsafe { &*data.cast::<Heap>() };
    heap.full.store(true, Ordering::Relaxed);
    heap.handle.terminate_execution();
    current + (1 << 30)
}

/// The run that native callbacks answer for; null between runs.
struct Current(Cell<*mut ScriptRun<'static>>);

/// Calls `f` with the running `ScriptRun`, or returns `None` outside a run.
#[allow(unsafe_code)]
fn with_current<T>(scope: &mut v8::PinScope, f: impl FnOnce(&mut ScriptRun) -> T) -> Option<T> {
    let current = scope.get_slot::<Rc<Current>>()?.clone();
    // SAFETY: the pointer is set from a `&mut ScriptRun` only while `Vm::run` waits for the script
    // on this thread, and `run` does not touch that borrow meanwhile.
    let cx = unsafe { current.0.get().as_mut() }?;
    Some(f(cx))
}

fn throw(scope: &mut v8::PinScope, message: &str) {
    if let Some(message) = v8::String::new(scope, message) {
        let error = v8::Exception::error(scope, message);
        scope.throw_exception(error);
    }
}

fn input(cx: &mut ScriptRun, json: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let text = |k: &str| v[k].as_str().map(str::to_string);
    let options = InputOptions {
        title: text("title"),
        kind: match v["type"].as_str() {
            Some("color") => Some(InputType::Color),
            Some("symbol") => Some(InputType::Symbol),
            _ => None,
        },
        min: v["min"].as_f64(),
        max: v["max"].as_f64(),
        step: v["step"].as_f64(),
        options: v["options"].as_array().map(|a| a.iter().filter_map(|o| o.as_str().map(str::to_string)).collect()),
        group: text("group"),
        tooltip: text("tooltip"),
    };
    let value = cx.input(v["key"].as_str().unwrap_or(""), v["defval"].clone(), options).map_err(|e| e.message)?;
    Ok(value.to_string())
}

fn input_callback(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue) {
    let json = args.get(0).to_rust_string_lossy(scope);
    match with_current(scope, |cx| input(cx, &json)) {
        Some(Ok(value)) => {
            if let Some(value) = v8::String::new(scope, &value) {
                rv.set(value.into());
            }
        }
        Some(Err(message)) => throw(scope, &message),
        None => throw(scope, "input() was called after the run ended"),
    }
}

fn symbol_bars_callback(scope: &mut v8::PinScope, args: v8::FunctionCallbackArguments, mut rv: v8::ReturnValue) {
    let key = args.get(0).to_rust_string_lossy(scope);
    // Nothing returned means no bars: the runtime words that error.
    let Some(Ok(found)) = with_current(scope, |cx| cx.symbol_bars(&key)) else { return };
    let Some(symbol) = v8::String::new(scope, &found.symbol) else { return };
    let mut items: Vec<v8::Local<v8::Value>> = vec![symbol.into()];
    for series in [&found.open, &found.high, &found.low, &found.close] {
        let Some(array) = floats(scope, series.len(), series.iter().map(|v| v.unwrap_or(f64::NAN))) else { return };
        items.push(array.into());
    }
    rv.set(v8::Array::new_with_elements(scope, &items).into());
}

fn floats<'s>(scope: &mut v8::PinScope<'s, '_>, len: usize, values: impl Iterator<Item = f64>) -> Option<v8::Local<'s, v8::Float64Array>> {
    let bytes: Vec<u8> = values.flat_map(f64::to_ne_bytes).collect();
    let buffer = v8::ArrayBuffer::with_backing_store(scope, &v8::ArrayBuffer::new_backing_store_from_vec(bytes).make_shared());
    v8::Float64Array::new(scope, buffer, 0, len)
}

fn read_floats(value: v8::Local<v8::Value>) -> Option<impl Iterator<Item = Option<f64>>> {
    let array = v8::Local::<v8::Float64Array>::try_from(value).ok()?;
    let mut bytes = vec![0u8; array.byte_length()];
    array.copy_contents(&mut bytes);
    Some((0..bytes.len() / 8).map(move |i| {
        let v = f64::from_ne_bytes(bytes[i * 8..i * 8 + 8].try_into().unwrap_or_default());
        (!v.is_nan()).then_some(v)
    }))
}

#[derive(Deserialize)]
struct Failure {
    message: String,
    line: Option<u32>,
}

impl From<Failure> for ScriptError {
    fn from(f: Failure) -> Self {
        Self { message: f.message, line: f.line }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    title: String,
    overlay: bool,
    precision: Option<f64>,
    strategy: Option<Strategy>,
    plots: Vec<Plot>,
    boxes: Vec<Zone>,
    labels: Vec<Tag>,
    target: Option<Target>,
    error: Option<Failure>,
}

#[derive(Deserialize)]
struct Strategy {
    volume: Option<f64>,
}

#[derive(Deserialize)]
struct Target {
    sized: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plot {
    title: String,
    color: Option<String>,
    width: Option<f64>,
    kind: String,
    line_style: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Zone {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    color: String,
    border: Option<String>,
    text: Option<String>,
    text_color: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tag {
    bar: f64,
    price: f64,
    text: String,
    color: Option<String>,
    text_color: Option<String>,
    style: String,
    size: String,
}

struct Api {
    compile: v8::Global<v8::Function>,
    prepare: v8::Global<v8::Function>,
    run: v8::Global<v8::Function>,
    /// The bundle's exports, for tests of the runtime's own functions.
    #[cfg(test)]
    exports: v8::Global<v8::Value>,
}

/// One isolate holding one compiled script. Fields drop in order: handles, then the isolate, then
/// what the isolate points at.
pub(crate) struct Vm {
    context: v8::Global<v8::Context>,
    api: Api,
    isolate: v8::OwnedIsolate,
    heap: Box<Heap>,
    buffers: Arc<Buffers>,
    current: Rc<Current>,
    /// The bars the script's realm holds.
    loaded: Option<Vec<Ohlcv>>,
    limits: Limits,
    timed_out: bool,
}

impl Drop for Vm {
    fn drop(&mut self) {
        // `OwnedIsolate` must be the entered one when it drops.
        #[allow(unsafe_code)]
        // SAFETY: no other isolate is entered on this thread while a `Vm` is being dropped.
        unsafe {
            self.isolate.enter()
        };
    }
}

fn start_v8() {
    static START: Once = Once::new();
    START.call_once(|| {
        // Unprotected: isolates are made on threads that are not children of this one.
        v8::V8::initialize_platform(v8::new_unprotected_default_platform(0, false).make_shared());
        // A run over many bars makes megabytes of short-lived arrays: without a larger young
        // generation, collections take most of the difference from a desktop JavaScript runtime.
        v8::V8::set_flags_from_string("--min-semi-space-size=32 --max-semi-space-size=32");
        v8::V8::initialize();
    });
}

/// Runs `f`, stopping the isolate's script when it takes longer than the limit.
fn timed<T>(handle: v8::IsolateHandle, limit: std::time::Duration, f: impl FnOnce() -> T) -> (T, bool) {
    let (done, waiting) = channel::<()>();
    std::thread::scope(|s| {
        let watchdog = s.spawn(move || {
            let late = waiting.recv_timeout(limit) == Err(RecvTimeoutError::Timeout);
            if late {
                handle.terminate_execution();
            }
            late
        });
        let out = f();
        drop(done);
        (out, watchdog.join().unwrap_or(true))
    })
}

fn function(scope: &mut v8::PinScope, object: v8::Local<v8::Object>, name: &str) -> Option<v8::Global<v8::Function>> {
    let key = v8::String::new(scope, name)?;
    let value = object.get(scope, key.into())?;
    let function = v8::Local::<v8::Function>::try_from(value).ok()?;
    Some(v8::Global::new(scope, function))
}

fn compile_js<'s>(scope: &mut v8::PinScope<'s, '_>, code: &str, origin: &str) -> Option<v8::Local<'s, v8::Script>> {
    let code = v8::String::new(scope, code)?;
    let name = v8::String::new(scope, origin)?;
    let origin = v8::ScriptOrigin::new(scope, name.into(), 0, 0, false, 0, None, false, false, false, None);
    v8::Script::compile(scope, code, Some(&origin))
}

/// Hardens the realm, returns the engine's three calls and the bundle's exports.
fn boot(scope: &mut v8::PinScope) -> Option<Api> {
    // A function of its own keeps the bundle's `var` out of the global object.
    let factory = format!("(function (native) {{ {RUNTIME}\nreturn [zentraHost.init(native), zentraHost]; }})");
    let factory = compile_js(scope, &factory, ORIGIN)?.run(scope)?;
    let factory = v8::Local::<v8::Function>::try_from(factory).ok()?;
    let native = v8::Object::new(scope);
    for (name, callback) in [("input", v8::Function::new(scope, input_callback)?), ("symbolBars", v8::Function::new(scope, symbol_bars_callback)?)] {
        let key = v8::String::new(scope, name)?;
        native.set(scope, key.into(), callback.into())?;
    }
    let receiver = v8::undefined(scope).into();
    let made = factory.call(scope, receiver, &[native.into()])?;
    let made = v8::Local::<v8::Array>::try_from(made).ok()?;
    let api = v8::Local::<v8::Object>::try_from(made.get_index(scope, 0)?).ok()?;
    #[cfg(test)]
    let exports = {
        let exports = made.get_index(scope, 1)?;
        v8::Global::new(scope, exports)
    };
    Some(Api {
        compile: function(scope, api, "compile")?,
        prepare: function(scope, api, "prepare")?,
        run: function(scope, api, "run")?,
        #[cfg(test)]
        exports,
    })
}

impl Vm {
    pub(crate) fn new(source: &str, limits: Limits) -> Result<Self, ScriptError> {
        start_v8();
        let buffers = Arc::new(Buffers { used: AtomicUsize::new(0), max: limits.memory, refused: AtomicBool::new(false) });
        let params = v8::CreateParams::default().heap_limits(0, limits.memory).array_buffer_allocator(allocator::capped(buffers.clone()));
        let mut isolate = v8::Isolate::new(params);
        isolate.set_microtasks_policy(v8::MicrotasksPolicy::Explicit);
        let current = Rc::new(Current(Cell::new(std::ptr::null_mut())));
        isolate.set_slot(current.clone());
        let heap = Box::new(Heap { handle: isolate.thread_safe_handle(), full: AtomicBool::new(false) });
        isolate.add_near_heap_limit_callback(near_heap_limit, std::ptr::from_ref(&*heap).cast_mut().cast());

        let booted = {
            v8::scope!(let scope, &mut isolate);
            let context = v8::Context::new(scope, Default::default());
            let scope = &mut v8::ContextScope::new(scope, context);
            boot(scope).map(|api| (v8::Global::new(scope, context), api))
        };
        let Some((context, api)) = booted else { return Err("the script engine did not start".into()) };
        // Left entered, a second isolate on this thread could not be dropped before this one.
        #[allow(unsafe_code)]
        // SAFETY: entered by `Isolate::new` above, with no scope open any more.
        unsafe {
            isolate.exit()
        };
        let mut vm = Self { context, api, isolate, heap, buffers, current, loaded: None, limits, timed_out: false };
        vm.compile(source)?;
        Ok(vm)
    }

    /// True when a limit stopped the script: the isolate is not used again.
    pub(crate) fn stopped(&self) -> bool {
        self.timed_out || self.heap.full.load(Ordering::Relaxed)
    }

    /// Enters the isolate, runs `f` under the time limit, and words the limit that was hit.
    fn enter<T>(&mut self, f: impl FnOnce(&mut v8::PinScope, &Api) -> Result<T, ScriptError>) -> Result<T, ScriptError> {
        self.buffers.refused.store(false, Ordering::Relaxed);
        let handle = self.isolate.thread_safe_handle();
        #[allow(unsafe_code)]
        // SAFETY: paired with the `exit` below; `f` cannot reach another isolate.
        unsafe {
            self.isolate.enter()
        };
        let (out, late) = {
            v8::scope!(let scope, &mut self.isolate);
            let context = v8::Local::new(scope, &self.context);
            let scope = &mut v8::ContextScope::new(scope, context);
            let api = &self.api;
            timed(handle, self.limits.time, || {
                let out = f(scope, api);
                // What the script queued runs now, within its limits, not inside a later run.
                scope.perform_microtask_checkpoint();
                out
            })
        };
        #[allow(unsafe_code)]
        // SAFETY: entered above.
        unsafe {
            self.isolate.exit()
        };
        self.timed_out |= late;
        let full = self.heap.full.load(Ordering::Relaxed) || (out.is_err() && self.buffers.refused.load(Ordering::Relaxed));
        if full {
            return Err(format!("The script used more than {} MB of memory and was stopped.", self.limits.memory >> 20).into());
        }
        if late {
            return Err(format!("The script ran longer than {} s and was stopped. Look for an endless loop.", self.limits.time.as_secs_f64()).into());
        }
        out
    }

    fn compile(&mut self, source: &str) -> Result<(), ScriptError> {
        self.enter(|scope, api| {
            let text = v8::String::new(scope, source).ok_or("the script is too long")?;
            let compile = v8::Local::new(scope, &api.compile);
            let receiver = v8::undefined(scope).into();
            let failed = compile.call(scope, receiver, &[text.into()]).ok_or("the script could not be compiled")?;
            if failed.is_null() {
                return Ok(());
            }
            let failed = failed.to_rust_string_lossy(scope);
            let mut error: ScriptError = serde_json::from_str::<Failure>(&failed).map_err(|e| e.to_string())?.into();
            // `new Function` does not say where a syntax error is; compiling the same body does.
            // Compiling runs nothing.
            if error.line.is_none() {
                v8::tc_scope!(let scope, scope);
                if compile_js(scope, &format!("(function () {{\"use strict\";{source}\n}})"), "script.js").is_none() {
                    let line = scope.message().and_then(|m| m.get_line_number(scope));
                    error.line = line.and_then(|l| u32::try_from(l).ok());
                }
            }
            Err(error)
        })
    }

    pub(crate) fn run(&mut self, cx: &mut ScriptRun) -> Result<(), ScriptError> {
        let data = cx.data;
        let fresh = self.loaded.as_ref() != Some(&data.bars);
        // `headless` is private to `ScriptRun`. A box with a bad number is refused only when boxes
        // are recorded, and records nothing either way.
        let headless = cx.draw_box(0.0, 0.0, f64::NAN, 0.0, BoxOptions::default()).is_ok();
        self.current.0.set(std::ptr::from_mut(cx).cast());
        let current = self.current.clone();
        let out = self.enter(|scope, api| {
            let receiver: v8::Local<v8::Value> = v8::undefined(scope).into();
            if fresh {
                let n = data.bars.len();
                let columns: [Vec<f64>; 6] = [
                    data.time.iter().map(|&t| t as f64).collect(),
                    data.open.clone(),
                    data.high.clone(),
                    data.low.clone(),
                    data.close.clone(),
                    data.volume.clone(),
                ];
                let mut args: Vec<v8::Local<v8::Value>> = Vec::with_capacity(6);
                for column in columns {
                    args.push(floats(scope, n, column.into_iter()).ok_or("too many bars")?.into());
                }
                let prepare = v8::Local::new(scope, &api.prepare);
                prepare.call(scope, receiver, &args).ok_or("the bars could not be loaded")?;
            }
            let run = v8::Local::new(scope, &api.run);
            let headless = v8::Boolean::new(scope, headless).into();
            v8::tc_scope!(let scope, scope);
            let Some(out) = run.call(scope, receiver, &[headless]) else {
                let message = scope.exception().map(|e| e.to_rust_string_lossy(scope));
                return Err(message.unwrap_or_else(|| "the script was stopped".into()).into());
            };
            // The script's microtasks must not reach the run: its results are copied below.
            current.0.set(std::ptr::null_mut());
            let out = v8::Local::<v8::Array>::try_from(out).map_err(|_| "the script gave no result")?;
            let mut items = Vec::with_capacity(out.length() as usize);
            for i in 0..out.length() {
                items.push(out.get_index(scope, i).ok_or("the script gave no result")?);
            }
            let meta = items.first().ok_or("the script gave no result")?.to_rust_string_lossy(scope);
            let meta: Meta = serde_json::from_str(&meta).map_err(|e| e.to_string())?;
            let mut columns = Vec::with_capacity(items.len() - 1);
            for &item in &items[1..] {
                columns.push(read_floats(item).ok_or("the script gave no result")?.collect::<Series>());
            }
            Ok((meta, columns))
        });
        self.current.0.set(std::ptr::null_mut());
        let (meta, columns) = match out {
            Ok(out) => out,
            Err(e) => {
                self.loaded = None;
                return Err(e);
            }
        };
        if fresh {
            self.loaded = Some(data.bars.clone());
        }
        record(cx, meta, columns)
    }

    /// Calls `code`, a function of the bundle's exports, and returns its result as JSON.
    #[cfg(test)]
    pub(crate) fn probe(&mut self, code: &str) -> Result<String, ScriptError> {
        self.enter(|scope, api| {
            v8::tc_scope!(let scope, scope);
            let out = compile_js(scope, code, "probe.js").and_then(|s| s.run(scope)).and_then(|f| {
                let f = v8::Local::<v8::Function>::try_from(f).ok()?;
                let receiver = v8::undefined(scope).into();
                let exports = v8::Local::new(scope, &api.exports);
                f.call(scope, receiver, &[exports])
            });
            let out = out.and_then(|mut v| {
                if let Ok(promise) = v8::Local::<v8::Promise>::try_from(v) {
                    scope.perform_microtask_checkpoint();
                    if promise.state() != v8::PromiseState::Fulfilled {
                        return None;
                    }
                    v = promise.result(scope);
                }
                v8::json::stringify(scope, v).map(|s| s.to_rust_string_lossy(scope))
            });
            out.ok_or_else(|| scope.exception().map(|e| e.to_rust_string_lossy(scope)).unwrap_or_default().into())
        })
    }
}

/// Hands what the script declared to the run.
fn record(cx: &mut ScriptRun, meta: Meta, columns: Vec<Series>) -> Result<(), ScriptError> {
    let mut columns = columns.into_iter();
    cx.indicator(&meta.title, Some(meta.overlay), meta.precision);
    if let Some(s) = meta.strategy {
        cx.strategy(&meta.title, Some(meta.overlay), s.volume);
    }
    for p in meta.plots {
        let values = columns.next().unwrap_or_default();
        cx.plot(&values, &p.title, PlotOptions { color: p.color, width: p.width, style: Some(p.kind), line_style: Some(p.line_style) });
    }
    for b in meta.boxes {
        cx.draw_box(b.left, b.right, b.top, b.bottom, BoxOptions { color: Some(b.color), border: b.border, text: b.text, text_color: b.text_color })?;
    }
    for l in meta.labels {
        cx.label(l.bar, l.price, &l.text, LabelOptions { color: l.color, text_color: l.text_color, style: Some(l.style), size: Some(l.size) })?;
    }
    if let Some(t) = meta.target {
        let mut next = || columns.next().unwrap_or_default();
        let (signal, volume, sl, tp) = (next(), next(), next(), next());
        cx.target(&signal, TargetOptions { volume: t.sized.then_some(volume), sl: Some(sl), tp: Some(tp) })?;
    }
    meta.error.map_or(Ok(()), |e| Err(e.into()))
}
