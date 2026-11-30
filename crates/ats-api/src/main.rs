//! The Community Edition binary. The commands are in [`ats_api::cli`].

use std::process::ExitCode;

use ats_core::extensions::Extensions;

fn main() -> ExitCode {
    ats_api::cli::main(Extensions::community())
}
