//! Shared fixture and provenance helpers for native consumer conformance.

#[cfg(unix)]
pub mod harness;
mod staging;

pub use staging::stage_fixture;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
