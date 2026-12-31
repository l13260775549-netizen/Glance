//! Login agent plist generation and legacy bundle migration.
use super::*;
// The launchd label and bundle identifier remain stable across the rename.
const LOGIN_FILE: &str = "Library/LaunchAgents/local.island.codex-progress.plist";
fn login_plist(exe: &std::path::Path) -> String {
    let path = exe
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>Label</key><string>local.island.codex-progress</string>
<key>RunAtLoad</key><true/><key>ProgramArguments</key><array><string>{path}</string><string>--login</string></array></dict></plist>"#
    )
}
pub(super) fn write_login_item(
    home: &std::path::Path,
    exe: &std::path::Path,
    mode: Launch,
) -> io::Result<()> {
    let dest = home.join(LOGIN_FILE);
    if mode == Launch::Manual {
        match std::fs::remove_file(dest) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            v => v,
        }
    } else {
        config::atomic(&dest, login_plist(exe).as_bytes())
    }
}

pub fn migrate_login(mode: Launch) -> io::Result<()> {
    migrate_login_at(&config::user_dir(), &std::env::current_exe()?, mode)
}

fn migrate_login_at(home: &std::path::Path, exe: &std::path::Path, mode: Launch) -> io::Result<()> {
    if mode == Launch::Manual || !exe.ends_with("Glance.app/Contents/MacOS/Glance") {
        return Ok(());
    }
    let Some(parent) = exe.ancestors().nth(4) else {
        return Ok(());
    };
    let old = parent.join("Codex Island.app/Contents/MacOS/codex-island");
    // A missing or customized job, or a job from another installation, is
    // never a reason to create or replace one.
    let dest = home.join(LOGIN_FILE);
    if dest.is_symlink() {
        return Ok(());
    }
    let data = match std::fs::read(&dest) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        data => data?,
    };
    if data == login_plist(&old).as_bytes() {
        write_login_item(home, exe, mode)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_login_follows_only_the_matching_renamed_bundle() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let parent = home.join("A & B");
        let old = parent.join("Codex Island.app/Contents/MacOS/codex-island");
        let new = parent.join("Glance.app/Contents/MacOS/Glance");
        let file = home.join(LOGIN_FILE);
        migrate_login_at(home, &new, Launch::Follow).unwrap();
        assert!(!file.exists());
        write_login_item(home, &old, Launch::Follow).unwrap();
        let before = std::fs::read(&file).unwrap();
        migrate_login_at(home, &new, Launch::Manual).unwrap();
        migrate_login_at(
            home,
            &home.join("Glance.app/Contents/MacOS/Glance"),
            Launch::Login,
        )
        .unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), before);
        for mode in [Launch::Follow, Launch::Login] {
            write_login_item(home, &old, mode).unwrap();
            migrate_login_at(home, &new, mode).unwrap();
            migrate_login_at(home, &new, mode).unwrap();
            assert_eq!(std::fs::read_to_string(&file).unwrap(), login_plist(&new));
        }
        std::fs::write(&file, "customized").unwrap();
        migrate_login_at(home, &new, Launch::Login).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"customized");
    }
    #[test]
    fn login_agent_round_trip_is_scoped_and_escaped() {
        let dir = tempfile::tempdir().unwrap();
        let item = dir
            .path()
            .join("Library/LaunchAgents/local.island.codex-progress.plist");
        let path = dir.path().join("Glance & Test.app/Contents/MacOS/Glance");
        for mode in [Launch::Login, Launch::Follow] {
            write_login_item(dir.path(), &path, mode).unwrap();
            let contents = std::fs::read_to_string(&item).unwrap();
            assert!(contents.contains("Glance &amp; Test") && contents.contains("--login"));
            assert!(std::process::Command::new("/usr/bin/plutil")
                .arg("-lint")
                .arg(&item)
                .output()
                .unwrap()
                .status
                .success());
        }
        write_login_item(dir.path(), &path, Launch::Manual).unwrap();
        assert!(!item.exists())
    }
}
