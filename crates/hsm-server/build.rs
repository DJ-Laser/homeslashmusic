use clap::CommandFactory as _;
use clap_complete::{generate_to, shells::Bash};
use std::env;
use std::io::Error;

mod src {
    #![allow(unused, reason = "build.rs imports types used only by main crate")]
    mod cli;

    pub use cli::Cli;
}

fn main() -> Result<(), Error> {
    // Priotitize `HSM_COMPLETION_OUT_DIR` for completion when building the nix package
    let Some(outdir) = env::var_os("HSM_COMPLETION_OUT_DIR").or(env::var_os("OUT_DIR")) else {
        return Ok(());
    };

    let mut cmd = src::Cli::command();
    let path = generate_to(Bash, &mut cmd, "hsm-server", outdir)?;

    println!(
        "cargo:warning=completion file is generated: {}",
        path.display()
    );

    Ok(())
}
