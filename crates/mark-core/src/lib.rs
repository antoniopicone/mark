//! Shared core library for Mark across macOS, iOS, and iPadOS.

pub mod markdown;
pub mod pq_lock;

#[cfg(feature = "uniffi")]
pub mod ffi;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();
