#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    // For testing: `--delay-ms <n>` overrides the start delay for this run.
    let mut args = std::env::args().skip(1);
    let delay = args
        .find(|a| a == "--delay-ms")
        .and_then(|_| args.next())
        .and_then(|n| n.parse().ok());
    if let Err(message) = overgrown_cursor::win::run(delay) {
        eprintln!("overgrown-cursor: {message}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Overgrown Cursor runs on Windows only.");
}
