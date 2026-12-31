#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]
#[cfg(any(windows, test))]
mod clipboard;
mod config;
mod desktop;
mod diagnostic;
mod draw;
mod estimate;
mod fixture;
mod geometry;
mod hooks;
mod i18n;
#[cfg(target_os = "macos")]
mod kqueue;
mod layout;
mod mcp;
mod model;
mod paint;
mod platform;
mod source;
mod tail;
mod watch;
fn probe() {
    let mut db = source::Reader::new(source::home());
    let mut ledger = model::Ledger::default();
    let start = std::time::Instant::now();
    let at = model::now();
    match db.poll(at, &[], true) {
        Ok(v) => {
            ledger.update(v, at, true);
            let elapsed = start.elapsed().as_micros();
            println!(
                "{}",
                serde_json::json!({"source":db.kind,"read_us":elapsed,"tasks":ledger.tasks().into_iter().map(|t|(t.key,t.percent,t.status,t.work)).collect::<Vec<_>>()})
            )
        }
        Err(err) => {
            eprintln!("read failed: {err}");
            std::process::exit(1)
        }
    }
}
fn launch(mode: desktop::Mode) -> std::io::Result<()> {
    // Integration tests run the shipping hook executable in separate processes.
    // Require an explicit, empty, shared profile before taking the normal lock.
    let integration = matches!(mode, desktop::Mode::Measure(_))
        && std::env::var_os("GLANCE_TEST_PROFILE").is_some();
    if integration {
        let dir = config::profile();
        if !dir.is_absolute()
            || std::env::var_os("ISLAND_CONFIG_DIR").is_none()
            || std::env::var_os("GLANCE_TEST_PROFILE").as_deref() != Some(dir.as_os_str())
            || std::env::var_os("CODEX_HOME").is_none()
            || dir.is_symlink()
            || std::fs::read_dir(&dir)?.next().is_some()
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Expected an isolated, empty test profile",
            ));
        }
    }
    let tmp = if !integration && !matches!(mode, desktop::Mode::Real) {
        Some(tempfile::tempdir()?)
    } else {
        None
    };
    let dir = tmp
        .as_ref()
        .map(|p| p.path().to_owned())
        .unwrap_or_else(config::profile);
    let _lock = match config::lock(&dir) {
        Ok(f) => f,
        Err(e)
            if e.kind() == std::io::ErrorKind::WouldBlock
                || e.raw_os_error() == fs2::lock_contended_error().raw_os_error() =>
        {
            return Ok(())
        }
        Err(e) => return Err(e),
    };
    let system = platform::system_language();
    let host = platform::Host::new(system);
    desktop::run(host, mode, dir, system)
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let option = args.get(1).map(String::as_str);
    if option == Some("--hook") {
        if let Err(e) = hooks::run(&args) {
            eprintln!("Glance: {e}");
            std::process::exit(2);
        }
        return;
    }
    if option == Some("--mcp") {
        if !hooks::origin::codex_mcp() {
            eprintln!("Glance MCP requires a direct Codex client.");
            std::process::exit(2);
        }
        let _ = mcp::serve(std::io::stdin().lock(), std::io::stdout().lock());
        return;
    }
    if hooks::origin::disallowed() {
        eprintln!("Glance does not support Claude Code.");
        std::process::exit(2);
    }
    // Override the UI language only for isolated demos, renders and smoke tests.
    let preview_language = || {
        args.iter().position(|a| a == "--lang").map(|i| {
            args.get(i + 1)
                .and_then(|tag| i18n::Language::from_tag(tag))
                .unwrap_or_else(|| {
                    eprintln!("Expected --lang zh, en, ja or de");
                    std::process::exit(2)
                })
        })
    };
    match option {
        Some("--version" | "-V") => println!("Glance {}", env!("CARGO_PKG_VERSION")),
        Some("--hooks-config" | "--install-hooks" | "--remove-hooks") => {
            if let Err(e) = hooks::configure(&args) {
                eprintln!("Glance: {e}");
                std::process::exit(2)
            }
        }
        Some("--demo-platforms") => launch(desktop::Mode::Platforms(preview_language())).unwrap(),
        Some("--render") => diagnostic::samples(
            std::path::Path::new(&args[2]),
            preview_language().unwrap_or_else(platform::system_language),
        )
        .unwrap(),
        Some("--bench") => diagnostic::bench(
            args.get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or(30)
                .clamp(1, 500),
        ),
        Some("--mcp-config") => print!("{}", mcp::snippet(&std::env::current_exe().unwrap())),
        Some("--native-bench") => diagnostic::native_benchmark(
            platform::Host::new(platform::system_language()),
            args.get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or(32)
                .clamp(1, 250),
        )
        .unwrap(),
        Some("--probe") => probe(),
        Some("--measure") => launch(desktop::Mode::Measure(
            args.get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or(12)
                .clamp(2, 120),
        ))
        .unwrap(),
        Some("--smoke") => launch(desktop::Mode::Smoke(preview_language())).unwrap(),
        Some("--demo") => launch(desktop::Mode::Demo(
            args.get(2)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(6)
                .min(50),
            preview_language(),
        ))
        .unwrap(),
        _ => {
            if let Err(e) = launch(desktop::Mode::Real) {
                eprintln!("Could not start Glance: {e}");
                std::process::exit(1)
            }
        }
    }
}
#[cfg(test)]
mod tests;
