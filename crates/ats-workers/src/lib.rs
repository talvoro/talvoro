//! Durable PostgreSQL background workers for Talvoro.

// Scaffold: keeps the declared architectural dependency linked until this crate uses it.
use ats_core as _;

pub fn worker_ready() -> bool {
    true
}
