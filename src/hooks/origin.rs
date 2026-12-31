//! Local compatibility guard, not authentication against other same-user code.
//! Read executable names only, never parent command lines or credentials.
use super::Client;
use std::env;

fn claude_env() -> bool {
    [
        "CLAUDECODE",
        "CLAUDE_CODE_ENTRYPOINT",
        "CLAUDE_CODE_SESSION_ID",
        "CLAUDE_CODE_SSE_PORT",
    ]
    .iter()
    .any(|k| env::var_os(k).is_some())
}

fn blocked(names: &[String]) -> bool {
    names.iter().any(|n| {
        matches!(
            n.as_str(),
            "claude" | "claude code" | "claude-code" | "claude_code" | "claude-code-router"
        ) || n.starts_with("claude-code-")
            || n.starts_with("claude helper")
    })
}

fn client_host(client: Client, names: &[String]) -> bool {
    if blocked(names) {
        return false;
    }
    // Only skip the shells used by native command hooks. An unrelated CLI
    // or another agent launched from an IDE is not that IDE's hook runner.
    let Some(host) = names.iter().take(5).find(|n| {
        !matches!(
            n.as_str(),
            "cmd" | "conhost" | "pwsh" | "powershell" | "sh" | "bash" | "zsh" | "dash" | "env"
        )
    }) else {
        return false;
    };
    match client {
        Client::Antigravity => {
            matches!(
                host.as_str(),
                "antigravity"
                    | "antigravity ide"
                    | "antigravity-ide"
                    | "antigravity-cli"
                    | "agy"
                    | "agy-cli"
                    | "antigravity app"
                    | "antigravity-app"
            ) || host.starts_with("antigravity helper")
                || host.starts_with("antigravity ide helper")
                || host.starts_with("language_server_windows_")
                || host.starts_with("language_server_macos_")
        }
        Client::Grok => matches!(
            host.as_str(),
            "grok"
                | "grok-build"
                | "grok-cli"
                | "grok-tui"
                | "grok-agent"
                | "grok_build"
                | "grok-macos-aarch64"
                | "grok-macos-x86_64"
                | "xai-grok-pager"
        ),
        Client::Kimi => matches!(host.as_str(), "kimi" | "kimi-code" | "kimi-code-cli"),
        Client::Qwen => {
            names.first() == Some(host) && matches!(host.as_str(), "qwen" | "qwen-code" | "node")
        }
        Client::GrokDesktop => {
            matches!(
                host.as_str(),
                "grok"
                    | "grok build"
                    | "grok-build"
                    | "grok desktop"
                    | "grok build agents"
                    | "grok-build-agents"
            ) || host.starts_with("grok build helper")
                || host.starts_with("grok helper")
                || cursor_host(host)
        }
    }
}
fn cursor_host(name: &str) -> bool {
    matches!(name, "cursor" | "cursor helper") || name.starts_with("cursor helper (")
}

// Qwen's command executor exports all three compatibility aliases. Node
// alone (including scripts inherited from IDE terminals) is never sufficient.
fn qwen_project(
    project: Option<std::ffi::OsString>,
    gemini: Option<std::ffi::OsString>,
    legacy: Option<std::ffi::OsString>,
) -> bool {
    project
        .as_deref()
        .is_some_and(|p| std::path::Path::new(p).is_absolute())
        && project == gemini
        && project == legacy
}
fn executable(s: &str) -> String {
    let name = s
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_owned()
}

pub(super) fn allows(client: Client, event: &super::Event) -> bool {
    let names = parents();
    if claude_env() || !client_host(client, &names) {
        return false;
    }
    if client != Client::Grok && env::var_os("GROK_HOOK_EVENT").is_some() {
        return false;
    }
    match client {
        Client::Grok => {
            env::var("GROK_SESSION_ID").is_ok_and(|v| v == event.session)
                && env::var_os("GROK_HOOK_EVENT").is_some()
        }
        Client::Qwen => qwen_project(
            env::var_os("QWEN_PROJECT_DIR"),
            env::var_os("GEMINI_PROJECT_DIR"),
            env::var_os("CLAUDE_PROJECT_DIR"),
        ),
        Client::GrokDesktop if names.iter().take(5).any(|n| cursor_host(n)) => {
            ["CURSOR_VERSION", "CURSOR_PROJECT_DIR"]
                .iter()
                .all(|k| env::var_os(k).is_some_and(|v| !v.is_empty()))
        }
        Client::GrokDesktop | Client::Antigravity | Client::Kimi => true,
    }
}
pub(crate) fn codex_mcp() -> bool {
    let names = parents();
    !claude_env()
        && !blocked(&names)
        && names.first().is_some_and(|n| {
            matches!(
                n.as_str(),
                "codex" | "codex-app-server" | "codex app server" | "codex-cli"
            )
        })
}
pub(crate) fn disallowed() -> bool {
    claude_env() || blocked(&parents())
}

#[cfg(windows)]
fn parents() -> Vec<String> {
    use std::{
        collections::HashMap,
        mem::{size_of, zeroed},
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::*,
    };
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return vec![];
        }
        let mut p: PROCESSENTRY32W = zeroed();
        p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = Process32FirstW(snapshot, &mut p);
        let mut map = HashMap::new();
        while found != 0 {
            map.insert(p.th32ProcessID, (p.th32ParentProcessID, p.szExeFile));
            found = Process32NextW(snapshot, &mut p);
        }
        CloseHandle(snapshot);
        let mut id = std::process::id();
        let mut chain = vec![];
        for _ in 0..12 {
            let Some((parent, _)) = map.remove(&id) else {
                break;
            };
            let Some((_, s)) = map.get(&parent) else {
                break;
            };
            let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
            chain.push(executable(&String::from_utf16_lossy(&s[..end])));
            id = parent;
        }
        chain
    }
}
#[cfg(target_os = "macos")]
fn parents() -> Vec<String> {
    use std::process::Command;
    let mut id = unsafe { libc::getppid() };
    let mut chain = vec![];
    for _ in 0..12 {
        if id <= 1 {
            break;
        }
        let Ok(out) = Command::new("/bin/ps")
            .args(["-ww", "-p", &id.to_string(), "-o", "ppid=,comm="])
            .output()
        else {
            break;
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let Some((ppid, name)) = text.trim().split_once(char::is_whitespace) else {
            break;
        };
        chain.push(executable(name.trim()));
        id = ppid.parse().unwrap_or(0);
    }
    chain
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn allow_only_expected_hook_parents() {
        let cmd = |xs: &[&str]| xs.iter().map(|s| executable(s)).collect::<Vec<_>>();
        assert!(client_host(
            Client::Antigravity,
            &cmd(&["cmd.exe", "Antigravity IDE.exe"])
        ));
        assert!(client_host(Client::Grok, &cmd(&["/bin/sh", "grok"])));
        assert!(client_host(
            Client::Grok,
            &cmd(&["bash", "/home/me/.grok/downloads/grok-macos-aarch64"])
        ));
        assert!(client_host(
            Client::GrokDesktop,
            &cmd(&["powershell", "Cursor.exe"])
        ));
        assert!(client_host(Client::Kimi, &cmd(&["bash", "kimi.exe"])));
        assert!(!client_host(Client::Kimi, &cmd(&["bash", "node"])));
        assert!(client_host(Client::Qwen, &cmd(&["qwen.exe"])));
        assert!(!client_host(Client::Qwen, &cmd(&["sh", "node"])));
        assert!(!client_host(Client::Qwen, &cmd(&["node", "claude-code"])));
        let p = Some(std::env::current_dir().unwrap().into_os_string());
        assert!(!qwen_project(p.clone(), p.clone(), None));
        assert!(qwen_project(p.clone(), p.clone(), p));
        assert!(!qwen_project(None, None, None));
        assert!(client_host(
            Client::GrokDesktop,
            &cmd(&["PowerShell.exe", "Grok Build.exe"])
        ));
        for c in [Client::Antigravity, Client::Grok, Client::GrokDesktop] {
            for chain in [
                cmd(&[]),
                cmd(&["cmd.exe"]),
                cmd(&["Claude.exe"]),
                cmd(&["sh", "claude-code", "Antigravity"]),
                cmd(&["grok", "Claude Code"]),
                cmd(&["python", "grok"]),
                cmd(&["node", "Antigravity IDE"]),
            ] {
                assert!(!client_host(c, &chain));
            }
        }
    }
}
