//! Zentra's JavaScript indicator language inside V8. The script API is the app's own runtime,
//! bundled into `js/runtime.generated.js`; this crate runs it and hands the results to
//! [`zentra_algo::script::ScriptRun`].
//!
//! Each [`JsScript`] owns one isolate, which stays on the thread that made it. Its built-ins and
//! global object are frozen and every run gets fresh arrays, so no run sees what another left.

#![deny(unsafe_code)]

mod engine;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use zentra_algo::script::{Compile, Script, ScriptError, ScriptRun};

use engine::Vm;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// How long one run may take.
    pub time: Duration,
    /// Bytes of JavaScript heap, and separately of array buffers.
    pub memory: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { time: Duration::from_secs(5), memory: 512 << 20 }
    }
}

/// A compiled script.
pub struct JsScript {
    source: String,
    limits: Limits,
    /// `None` after a run was stopped: the next run builds a new isolate.
    vm: RefCell<Option<Vm>>,
}

impl JsScript {
    /// Compiles `source` without running it.
    pub fn compile(source: &str) -> Result<Self, ScriptError> {
        Self::with_limits(source, Limits::default())
    }

    pub fn with_limits(source: &str, limits: Limits) -> Result<Self, ScriptError> {
        let vm = Vm::new(source, limits)?;
        Ok(Self { source: source.into(), limits, vm: RefCell::new(Some(vm)) })
    }
}

impl Script for JsScript {
    fn run(&self, cx: &mut ScriptRun) -> Result<(), ScriptError> {
        let mut slot = self.vm.borrow_mut();
        let mut vm = match slot.take() {
            Some(vm) => vm,
            None => Vm::new(&self.source, self.limits)?,
        };
        let out = vm.run(cx);
        if !vm.stopped() {
            *slot = Some(vm);
        }
        out
    }
}

/// What `zentra-algo` calls to compile the script on each thread that runs it.
pub fn compiler(source: impl Into<Arc<str>>) -> Compile {
    let source = source.into();
    Arc::new(move || Ok(Box::new(JsScript::compile(&source)?) as Box<dyn Script>))
}
