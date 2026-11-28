//! Talvoro HTTP API + MCP server entry point.

// Scaffold: keeps the declared architectural dependency linked until this crate uses it.
use ats_workers as _;

fn main() {
    #[cfg(feature = "enterprise")]
    println!("Starting {}", ats_ee::enterprise_banner());

    #[cfg(not(feature = "enterprise"))]
    println!("Starting {}", ats_core::edition_name());
}
