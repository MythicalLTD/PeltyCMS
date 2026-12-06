//! Shared terminal styling for the Pelty CLI (dialoguer/console look).
use console::{style, Emoji, Style};

pub fn brand() -> Style {
    Style::new().bold().green()
}

pub fn heading() -> Style {
    Style::new().bold().cyan()
}

pub fn muted() -> Style {
    Style::new().dim()
}

pub fn ok() -> Style {
    Style::new().green()
}

pub fn err() -> Style {
    Style::new().red().bold()
}

pub fn warn() -> Style {
    Style::new().yellow()
}

pub fn cmd() -> Style {
    Style::new().bold().white()
}

/// Top banner printed before root help.
pub fn print_banner(bin: &str, version: &str) {
    let mark = Emoji("◆ ", "* ");
    println!(
        "{} {} {}",
        brand().apply_to(mark),
        brand().apply_to(format!("PeltyCMS {bin}")),
        muted().apply_to(format!("v{version}"))
    );
    println!(
        "{}",
        muted().apply_to("One CLI for the server, users, imports and addon tooling.")
    );
    println!();
}

pub fn print_section(title: &str) {
    println!("{}", heading().apply_to(title));
}

pub fn print_cmd(usage: &str, summary: &str) {
    println!(
        "  {}  {}",
        cmd().apply_to(format!("{usage:<52}")),
        muted().apply_to(summary)
    );
}

pub fn success(msg: &str) {
    println!("{} {}", ok().apply_to("✔"), msg);
}

pub fn failure(msg: &str) {
    // Color decision must follow stderr (not stdout) so redirected logs stay clean.
    let style = err().for_stderr();
    eprintln!("{} {}", style.apply_to("✘"), style.apply_to(msg));
}

pub fn tip(msg: &str) {
    println!("{} {}", muted().apply_to("·"), muted().apply_to(msg));
}

pub fn label(key: &str, value: &str) {
    println!(
        "  {} {}",
        muted().apply_to(format!("{key:<14}")),
        style(value).bold()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_are_constructible() {
        let _ = (brand(), heading(), muted(), ok(), err(), warn(), cmd());
        // Smoke: formatting must not panic even without a TTY.
        print_banner("pelty", "0.0.0");
        print_section("Server");
        print_cmd("serve", "run the HTTP server");
        success("ok");
        tip("tip");
        label("email", "a@b.co");
        failure("boom");
    }

    #[test]
    fn failure_uses_stderr_style() {
        // for_stderr() is constructible; call must not panic.
        let _ = err().for_stderr().apply_to("x").to_string();
        failure("redirect-safe");
    }
}
