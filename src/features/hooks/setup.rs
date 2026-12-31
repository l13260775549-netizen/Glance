//! Project-scoped, opt-in configuration. Never edit the client's home settings.
use super::Client;
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

const NAME: &str = "glance-progress";
const WAIT_FOR_GUI: &str = " | Write-Output";

fn powershell_hook(client: Client) -> bool {
    cfg!(windows) && matches!(client, Client::Grok | Client::GrokDesktop)
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, msg)
}

fn printable(exe: &Path) -> io::Result<&str> {
    let path = exe
        .to_str()
        .filter(|s| exe.is_absolute() && !s.chars().any(char::is_control))
        .ok_or_else(|| invalid("Expected an absolute, printable Glance path"))?;
    // Grok expands environment variables before passing commands to a shell.
    if path.contains('$') {
        return Err(invalid("Move Glance to a path without variable references"));
    }
    Ok(path)
}

fn command(client: Client, exe: &Path) -> io::Result<String> {
    let path = printable(exe)?;
    let invocation = if !cfg!(windows) {
        format!("'{}'", path.replace('\'', "'\\''"))
    } else if client == Client::Antigravity {
        // A leading quote may be stripped by cmd /c. CALL keeps the quoted
        // executable argument intact, but must not receive expansion syntax.
        if path.contains(['"', '%', '!', '^']) {
            return Err(invalid("Unsupported cmd.exe metacharacter in Glance path"));
        }
        format!("call \"{path}\"")
    } else {
        // Grok's default Windows shell is PowerShell, including Agents Window.
        if path.contains(['\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}']) {
            return Err(invalid("Unsupported PowerShell quote in Glance path"));
        }
        format!("& '{}'", path.replace('\'', "''"))
    };
    Ok(format!("{invocation} --hook {}", client.slug()))
}

// Kimi Code only supports user-level TOML. Print an opt-in snippet instead
// of writing a global file, which may contain provider credentials.
pub(super) fn kimi_toml(exe: &Path) -> io::Result<String> {
    // Kimi uses Git Bash on Windows. TOML and JSON share these escapes.
    let path = printable(exe)?;
    let path = if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_owned()
    };
    let cmd = serde_json::to_string(&format!("'{}' --hook kimi", path.replace('\'', "'\\''")))?;
    let mut out = String::new();
    for event in [
        "TurnStarted",
        "PreToolUse",
        "PostToolUse",
        "PostToolUseFailure",
        "PermissionRequest",
        "PermissionResult",
        "Stop",
        "SessionEnd",
    ] {
        out.push_str(&format!(
            "[[hooks]]\nevent = \"{event}\"\ncommand = {cmd}\ntimeout = 3\n\n"
        ));
    }
    Ok(out)
}

pub(super) fn snippet(client: Client, exe: &Path) -> io::Result<Value> {
    if client == Client::Kimi {
        return Err(invalid("Kimi uses user-level TOML only. Review --hooks-config kimi and manage ~/.kimi-code/config.toml manually."));
    }
    if client == Client::Qwen {
        // Qwen exec mode passes a separate argument list without a shell.
        let path = printable(exe)?;
        let group = json!({"hooks":[{"name":NAME,"type":"command","command":path,
            "args":["--hook","qwen"],"timeout":3}]});
        return Ok(json!({"hooks":{
            "UserPromptSubmit":[group],"PreToolUse":[group],"PostToolUse":[group],
            "PostToolUseFailure":[group],"Stop":[group],"StopFailure":[group],"SessionEnd":[group]
        }}));
    }
    let mut cmd = command(client, exe)?;
    if powershell_hook(client) {
        // A GUI executable can outlive its PowerShell launcher. Keep the
        // parent alive for the origin check and forward the same JSON reply.
        cmd.push_str(WAIT_FOR_GUI);
    }
    Ok(command_rules(client, &cmd))
}

fn command_rules(client: Client, cmd: &str) -> Value {
    let handler = json!({"type":"command","command":cmd,"timeout":3});
    let group = json!({"hooks":[handler]});
    match client {
        Client::Antigravity => {
            let tools = json!({"matcher":"*", "hooks":[handler]});
            json!({(NAME): {
                "SessionStart":[handler], "PreInvocation":[handler], "PostInvocation":[handler],
                "PreToolUse":[tools], "PostToolUse":[tools], "Stop":[handler]
            }})
        }
        Client::Grok => json!({"hooks":{
            "UserPromptSubmit":[group], "PreToolUse":[group], "PostToolUse":[group],
            "PostToolUseFailure":[group], "Stop":[group], "StopFailure":[group],
            "StopCancelled":[group], "SessionEnd":[group],
            "Notification":[{"matcher":"^permission_prompt$", "hooks":[handler]}]
        }}),
        // preToolUse on this surface requires a permission decision. Observe
        // completed tools without ever approving or denying them.
        Client::GrokDesktop => json!({"version":1, "hooks":{
            "beforeSubmitPrompt":[handler], "postToolUse":[handler],
            "postToolUseFailure":[handler], "stop":[handler], "sessionEnd":[handler]
        }}),
        Client::Kimi | Client::Qwen => unreachable!(),
    }
}

fn conflict() -> io::Error {
    io::Error::new(
        ErrorKind::AlreadyExists,
        "Existing hook differs from Glance's configuration. Review it before changing it.",
    )
}

// Upgrade only exact handlers generated for this executable, and only
// during an explicit project install/remove. Leave custom handlers alone.
fn upgrade_powershell(
    client: Client,
    exe: &Path,
    data: &mut Value,
    ours: &Value,
) -> io::Result<()> {
    if !powershell_hook(client) {
        return Ok(());
    }
    let legacy = command_rules(client, &command(client, exe)?);
    for (name, entries) in ours["hooks"].as_object().unwrap() {
        let old = &legacy["hooks"][name][0];
        let Some(list) = data
            .get_mut("hooks")
            .and_then(|hooks| hooks.get_mut(name))
            .and_then(Value::as_array_mut)
        else {
            continue;
        };
        if let Some(i) = list.iter().position(|h| h == old) {
            if list
                .iter()
                .filter(|h| *h == old || **h == entries[0])
                .count()
                != 1
            {
                return Err(conflict());
            }
            list[i] = entries[0].clone();
        }
    }
    Ok(())
}

fn merge(client: Client, config: &mut Value, ours: &Value, install: bool) -> io::Result<()> {
    let root = config
        .as_object_mut()
        .ok_or_else(|| invalid("Expected a JSON object"))?;
    match client {
        Client::Antigravity => match root.get(NAME) {
            Some(entry) if entry != &ours[NAME] => return Err(conflict()),
            None if install => {
                root.insert(NAME.into(), ours[NAME].clone());
            }
            Some(_) if !install => {
                root.remove(NAME);
            }
            _ => {}
        },
        // Grok loads every *.json here. Never edit another file's hook list.
        Client::Grok => return Err(conflict()),
        Client::Kimi => return Err(conflict()),
        Client::GrokDesktop | Client::Qwen => {
            if client == Client::GrokDesktop
                && root.get("version").and_then(Value::as_u64) != Some(1)
            {
                return Err(invalid("Expected Agents Window hooks version 1"));
            }
            if client == Client::Qwen && !root.contains_key("hooks") {
                if !install {
                    return Ok(());
                }
                root.insert("hooks".into(), json!({}));
            }
            let hooks = root
                .get_mut("hooks")
                .and_then(Value::as_object_mut)
                .ok_or_else(|| invalid("Expected a hooks object"))?;
            for (name, entries) in ours["hooks"].as_object().unwrap() {
                if !install && !hooks.contains_key(name) {
                    continue;
                }
                let list = hooks
                    .entry(name)
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .ok_or_else(|| invalid("Expected a hook array"))?;
                let handler = &entries[0];
                if let Some(i) = list.iter().position(|h| h == handler) {
                    if !install {
                        list.remove(i);
                        if list.is_empty() {
                            hooks.remove(name);
                        }
                    }
                } else if list.iter().any(|h| {
                    if client == Client::Qwen {
                        return h["hooks"].as_array().is_some_and(|handlers| {
                            handlers.iter().any(|v| {
                                v["name"] == NAME || v["args"] == json!(["--hook", "qwen"])
                            })
                        });
                    }
                    h["command"].as_str().is_some_and(|c| {
                        c.strip_suffix(WAIT_FOR_GUI)
                            .unwrap_or(c)
                            .ends_with(" --hook grok-desktop")
                    })
                }) {
                    return Err(conflict());
                } else if install {
                    list.push(handler.clone());
                }
            }
            if client == Client::Qwen && !install && hooks.is_empty() {
                root.remove("hooks");
            }
        }
    }
    Ok(())
}

// On Windows directory junctions and other reparse points also redirect writes.
fn check(path: &Path, directory: bool) -> io::Result<bool> {
    let meta = match path.symlink_metadata() {
        Ok(meta) => meta,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(invalid("Refusing a reparse point in the hooks path"));
        }
    }
    if (directory && !meta.is_dir()) || (!directory && !meta.is_file()) {
        return Err(invalid("Unexpected file type or link in the hooks path"));
    }
    Ok(true)
}

pub(super) fn configure(
    client: Client,
    exe: &Path,
    workspace: &Path,
    install: bool,
) -> io::Result<PathBuf> {
    let ours = snippet(client, exe)?;
    check(workspace, true)?;
    let mut dir = workspace.canonicalize()?;
    if dir.parent().is_none()
        || crate::infrastructure::storage::user_dir()
            .canonicalize()
            .is_ok_and(|home| dir == home)
    {
        return Err(invalid(
            "Choose a project directory, not a drive or home directory",
        ));
    }
    let (subdirs, file): (&[&str], _) = match client {
        Client::Antigravity => (&[".agents"], "hooks.json"),
        Client::Grok => (&[".grok", "hooks"], "glance.json"),
        Client::GrokDesktop => (&[".cursor"], "hooks.json"),
        Client::Qwen => (&[".qwen"], "settings.json"),
        Client::Kimi => return Err(invalid("Kimi only supports user-level TOML")),
    };
    for subdir in subdirs {
        dir.push(subdir);
        if !check(&dir, true)? && install {
            fs::create_dir(&dir)?;
        }
    }
    let path = dir.join(file);
    let existing = check(&path, false)?;
    let mut data = ours.clone();
    let mut original = Vec::new();
    if existing {
        original = fs::read(&path)?;
        let raw = original.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&original);
        data = serde_json::from_slice(raw)
            .map_err(|_| invalid("Expected valid JSON in hook configuration"))?;
        let previous = data.clone();
        upgrade_powershell(client, exe, &mut data, &ours)?;
        if data == ours {
            if !install {
                fs::remove_file(&path)?;
                return Ok(path);
            }
        } else {
            merge(client, &mut data, &ours, install)?;
        }
        if data == previous {
            return Ok(path);
        }
    } else if !install {
        return Ok(path);
    }
    let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
    serde_json::to_writer_pretty(&mut tmp, &data)?;
    tmp.write_all(b"\n")?;
    tmp.flush()?;
    if existing {
        if !check(&path, false)? || fs::read(&path)? != original {
            return Err(conflict());
        }
        tmp.persist(&path)?;
    } else {
        tmp.persist_noclobber(&path)?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\用户\O'Brien 工具\Glance.exe")
        } else {
            PathBuf::from("/用户/O'Brien 工具/Glance")
        }
    }

    #[test]
    fn native_project_hooks_are_idempotent_and_reversible() {
        for (client, target) in [
            (Client::Antigravity, ".agents/hooks.json"),
            (Client::Grok, ".grok/hooks/glance.json"),
            (Client::GrokDesktop, ".cursor/hooks.json"),
            (Client::Qwen, ".qwen/settings.json"),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let apply = |install| configure(client, &exe(), tmp.path(), install).unwrap();
            let file = tmp.path().join(target);
            apply(false);
            assert!(!file.parent().unwrap().exists());
            apply(true);
            let data = fs::read(&file).unwrap();
            let snippet = snippet(client, &exe()).unwrap();
            assert_eq!(serde_json::from_slice::<Value>(&data).unwrap(), snippet);
            let json = snippet.to_string();
            if client == Client::Qwen {
                let handler = &snippet["hooks"]["Stop"][0]["hooks"][0];
                assert_eq!(handler["args"], json!(["--hook", "qwen"]));
                assert_eq!(handler["command"], json!(exe()));
            } else {
                assert!(json.contains(&format!(" --hook {}", client.slug())));
            }
            assert!(!json.contains("claude"));
            apply(true);
            assert_eq!(fs::read(&file).unwrap(), data);
            apply(false);
            assert!(!file.exists());
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_grok_waits_and_preserves_legacy_project_rules() {
        for client in [Client::Grok, Client::GrokDesktop] {
            let tmp = tempfile::tempdir().unwrap();
            let apply = |install| configure(client, &exe(), tmp.path(), install).unwrap();
            let path = apply(true);
            let current = fs::read_to_string(&path).unwrap();
            assert!(current.contains(WAIT_FOR_GUI));
            let old = current.replace(WAIT_FOR_GUI, "");
            fs::write(&path, &old).unwrap();
            apply(true);
            assert_eq!(fs::read_to_string(&path).unwrap(), current);
            fs::write(&path, &old).unwrap();
            apply(false);
            assert!(!path.exists());
            if client == Client::GrokDesktop {
                let mut mixed: Value = serde_json::from_str(&old).unwrap();
                let other = json!({"command":"run-test"});
                mixed["hooks"]["stop"]
                    .as_array_mut()
                    .unwrap()
                    .insert(0, other.clone());
                fs::write(&path, mixed.to_string()).unwrap();
                apply(true);
                apply(true);
                let upgraded: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                let rules = upgraded["hooks"]["stop"].as_array().unwrap();
                assert_eq!(rules.len(), 2);
                assert_eq!(rules[0], other);
                assert!(rules[1]["command"]
                    .as_str()
                    .unwrap()
                    .ends_with(WAIT_FOR_GUI));
                apply(false);
                let leftover: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                assert_eq!(leftover, json!({"version":1,"hooks":{"stop":[other]}}));
            }
        }
    }

    #[test]
    fn unrelated_handlers_survive_installation_and_removal() {
        for (client, original) in [
            (Client::Qwen, json!({"other":"run-test"})),
            (
                Client::Qwen,
                json!({"hooks":{"PostToolUse":[{"hooks":[{"command":"run-test"}]}]}}),
            ),
            (
                Client::Antigravity,
                json!({"my-hook":{"Stop":[{"command":"run-test"}]}}),
            ),
            (
                Client::GrokDesktop,
                json!({"version":1,"hooks":{"stop":[{"command":"run-test"}]},"extra":42}),
            ),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let apply = |install| configure(client, &exe(), tmp.path(), install).unwrap();
            let path = apply(true);
            fs::write(&path, original.to_string()).unwrap();
            apply(true);
            apply(true);
            assert!(fs::read_to_string(&path).unwrap().contains("run-test"));
            apply(false);
            assert_eq!(
                serde_json::from_slice::<Value>(&fs::read(path).unwrap()).unwrap(),
                original
            );
        }
    }

    #[test]
    fn invalid_or_conflicting_configuration_is_never_replaced() {
        for (client, original) in [
            (
                Client::Antigravity,
                r#"{"glance-progress":{"enabled":false}}"#,
            ),
            (Client::Grok, r#"{"hooks":{}}"#),
            (Client::GrokDesktop, r#"{"version":1,"hooks":{"stop":42}}"#),
            (Client::GrokDesktop, "{broken"),
            (
                Client::Qwen,
                r#"{"hooks":{"Stop":[{"hooks":[{"name":"glance-progress","command":"different"}]}]}}"#,
            ),
            (Client::Qwen, r#"{"hooks":"malformed"}"#),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let apply = |install| configure(client, &exe(), tmp.path(), install);
            let file = apply(true).unwrap();
            fs::write(&file, original).unwrap();
            assert!(apply(true).is_err());
            assert!(apply(false).is_err());
            assert_eq!(fs::read_to_string(file).unwrap(), original);
        }
    }

    #[test]
    fn kimi_only_prints_toml() {
        let t = kimi_toml(&exe()).unwrap();
        assert_eq!(t.matches("[[hooks]]").count(), 8);
        assert_eq!(t.matches("--hook kimi").count(), 8);
        assert!(t.contains("event = \"TurnStarted\""));
        assert!(t.contains("event = \"PermissionRequest\""));
        let dir = tempfile::tempdir().unwrap();
        for install in [true, false] {
            assert!(configure(Client::Kimi, &exe(), dir.path(), install).is_err());
        }
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }

    #[test]
    fn validate_native_shapes_and_shell_quoting() {
        let ag = snippet(Client::Antigravity, &exe()).unwrap();
        assert_eq!(ag[NAME]["PreToolUse"][0]["matcher"], "*");
        assert!(ag[NAME]["PreInvocation"][0]["command"].is_string());
        let cli = snippet(Client::Grok, &exe()).unwrap();
        assert!(cli["hooks"]["StopCancelled"][0]["hooks"][0]["command"].is_string());
        let desktop = snippet(Client::GrokDesktop, &exe()).unwrap();
        assert_eq!(desktop["version"], 1);
        assert!(desktop["hooks"].get("preToolUse").is_none());
        let cmd = desktop["hooks"]["stop"][0]["command"].as_str().unwrap();
        assert!(cmd.contains(if cfg!(windows) {
            "O''Brien"
        } else {
            "O'\\''Brien"
        }));
        assert!(snippet(Client::Grok, Path::new("relative")).is_err());
        assert!(snippet(Client::Grok, &exe().with_file_name("$HOME")).is_err());
        assert!(snippet(Client::Antigravity, &exe().with_file_name("line\nbreak")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn do_not_follow_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(target.path(), tmp.path().join(".grok")).unwrap();
        assert!(configure(Client::Grok, &exe(), tmp.path(), true).is_err());
        assert!(!target.path().join("hooks").exists());
    }
}
