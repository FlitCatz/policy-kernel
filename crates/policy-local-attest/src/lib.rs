#![forbid(unsafe_code)]

#[cfg(unix)]
mod gate;
#[cfg(unix)]
mod git;
#[cfg(unix)]
mod policy;
#[cfg(unix)]
mod template;
#[cfg(unix)]
pub use gate::{GateAttestation, GateStatement, SigningKey, DEFAULT_SSH_KEYGEN};
#[cfg(unix)]
pub use git::{git, source_inventory};
#[cfg(unix)]
pub use policy::{deserialize_local_bindings, LightSource, LocalBindings, LocalTemplatePolicy};
#[cfg(unix)]
pub use template::{Binding, BindingValues, Contextual, ScopeTemplates, Snapshot, TemplateError};
