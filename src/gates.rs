//! Named authorization gates: one check, registered once, reused by any action.
//!
//! A gate is a closure over the update's HTTP request. An action names it with
//! `#[livewire(authorize(gate("name")))]`; an unknown gate refuses the action, so a typo cannot
//! open it.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::http::Request;

use crate::component::ComponentContext;
use crate::error::LivewireError;

/// A gate's check, as a boxed future the registry can keep behind a trait object.
pub type GateFuture = Pin<Box<dyn Future<Output = bool> + Send>>;

/// One registered gate.
#[derive(Clone)]
pub struct Gate(Arc<dyn Fn(Option<Arc<Request>>) -> GateFuture + Send + Sync>);

impl std::fmt::Debug for Gate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Gate")
    }
}

impl Gate {
    /// Registers `check` under this gate.
    #[must_use]
    pub fn new<F, Fut>(check: F) -> Self
    where
        F: Fn(Option<Arc<Request>>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = bool> + Send + 'static,
    {
        Self(Arc::new(move |request| Box::pin(check(request))))
    }

    /// Runs the check against the update's request.
    pub async fn allows(&self, request: Option<Arc<Request>>) -> bool {
        (self.0)(request).await
    }
}

/// Whether the gate `name` allows the current action.
///
/// An unknown gate, or a context without a registry, answers `false`: a missing registration must
/// not open an action.
///
/// # Errors
///
/// Kept for the macro's uniform arm shape; a missing gate is a refusal, not an error.
pub async fn allows(context: &ComponentContext, name: &str) -> Result<bool, LivewireError> {
    let Some(registry) = &context.registry else {
        return Ok(false);
    };

    match registry.gate_check(name) {
        Some(gate) => Ok(gate.allows(context.request.clone()).await),
        None => Ok(false),
    }
}
