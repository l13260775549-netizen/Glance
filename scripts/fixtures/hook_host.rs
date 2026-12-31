//! Local integration fixture. The harness compiles one short-lived binary for
//! an isolated project. No command, interpreter or executable path can be
//! supplied at run time. The child inherits the test's stdin/stdout pipes.
use std::{env, process::Command};

#[cfg(windows)]
fn shell(line: &str) -> Command {
    use std::os::windows::process::CommandExt;
    if line.starts_with('\'') {
        let mut cmd = Command::new(env!("TEST_GIT_SHELL"));
        cmd.args(["-c", line]);
        cmd
    } else if line.starts_with("& '") {
        let mut cmd = Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", line]);
        cmd
    } else {
        let mut cmd = Command::new("cmd.exe");
        cmd.args(["/d", "/c"]).raw_arg(line);
        cmd
    }
}

#[cfg(not(windows))]
fn shell(line: &str) -> Command {
    let mut cmd = Command::new("/bin/sh");
    cmd.args(["-c", line]);
    cmd
}

fn main() {
    assert_eq!(
        env::current_dir().unwrap(),
        std::path::Path::new(env!("TEST_PROJECT"))
    );
    assert_eq!(env::var("ISLAND_CONFIG_DIR").unwrap(), env!("TEST_PROFILE"));
    let mut child = match env::args().nth(1).as_deref() {
        Some("antigravity") => shell(env!("TEST_ANTIGRAVITY")),
        Some("grok") => shell(env!("TEST_GROK")),
        Some("grok-desktop") => shell(env!("TEST_GROK_DESKTOP")),
        Some("kimi") => shell(env!("TEST_KIMI")),
        Some("qwen") => {
            let mut command = Command::new(env!("TEST_QWEN"));
            command.args(["--hook", "qwen"]);
            command
        }
        _ => panic!("Unrecognized fixture"),
    };
    // Keep this simulated host alive for the full duration of the hook.
    assert!(child.status().unwrap().success());
}
