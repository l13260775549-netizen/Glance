//! Project-scoped, opt-in configuration. Never edit the client's home settings.
use super::Client;
use serde_json::{json, Value};
use std::{
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

const NAME: &str = "glance-progress";

fn invalid(msg: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidInput, msg)
}

fn command(client: Client, exe: &Path) -> io::Result<String> {
    let path = exe
        .to_str()
        .filter(|s| exe.is_absolute() && !s.chars().any(char::is_control))
        .ok_or_else(|| invalid("Expected an absolute, printable Glance path"))?;
    // Grok expands environment variables before passing commands to a shell.
    if path.contains('$') {
        return Err(invalid("Move Glance to a path without variable references"));
    }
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

pub(super) fn snippet(client: Client, exe: &Path) -> io::Result<Value> {
    let handler = json!({"type":"command","command":command(client, exe)?,"timeout":3});
    let group = json!({"hooks":[handler]});
    Ok(match client {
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
    })
}

fn conflict() -> io::Error {
    io::Error::new(
        ErrorKind::AlreadyExists,
        "Existing hook differs from Glance's configuration. Review it before changing it.",
    )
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
        Client::GrokDesktop => {
            if root.get("version").and_then(Value::as_u64) != Some(1) {
                return Err(invalid("Expected Agents Window hooks version 1"));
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
                    h["command"]
                        .as_str()
                        .is_some_and(|c| c.ends_with(" --hook grok-desktop"))
                }) {
                    return Err(conflict());
                } else if install {
                    list.push(handler.clone());
                }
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
        || crate::config::user_dir()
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
        if data == ours {
            if !install {
                fs::remove_file(&path)?;
            }
            return Ok(path);
        }
        let previous = data.clone();
        merge(client, &mut data, &ours, install)?;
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
            assert!(json.contains(&format!(" --hook {}", client.slug())));
            assert!(!json.contains("claude"));
            apply(true);
            assert_eq!(fs::read(&file).unwrap(), data);
            apply(false);
            assert!(!file.exists());
        }
    }

    #[test]
    fn unrelated_handlers_survive_installation_and_removal() {
        for (client, original) in [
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
