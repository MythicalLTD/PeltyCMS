//! `pelty` binary entry (same as `pelty-server`).
fn main() -> std::process::ExitCode {
    pelty_server::run_cli()
}
