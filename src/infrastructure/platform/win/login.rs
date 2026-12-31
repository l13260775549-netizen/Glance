//! Registry login item and migration of the legacy executable name.
use super::*;
pub(super) const STARTKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP: &str = "Glance";
const LEGACY_APP: &str = "CodexIsland";
fn login_command(exe: &std::path::Path) -> String {
    format!("\"{}\" --login", exe.display())
}

fn read_login_value(subkey: &str, name: &str) -> io::Result<Option<String>> {
    let mut data = vec![0u16; 32768];
    let mut n = (data.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut n,
        )
    };
    match rc {
        ERROR_FILE_NOT_FOUND => Ok(None),
        ERROR_SUCCESS => {
            let text = &data[..n as usize / 2];
            Ok(Some(String::from_utf16_lossy(
                text.strip_suffix(&[0]).unwrap_or(text),
            )))
        }
        _ => Err(io::Error::from_raw_os_error(rc as i32)),
    }
}

fn legacy_login_matches(subkey: &str, exe: &std::path::Path) -> io::Result<bool> {
    let Some(old) = read_login_value(subkey, LEGACY_APP)? else {
        return Ok(false);
    };
    if old.eq_ignore_ascii_case(&login_command(&exe.with_file_name("CodexIsland.exe"))) {
        return Ok(true);
    }
    // The ZIP's top-level folder was renamed as well as its executable.
    Ok(exe.ends_with(r"Glance\Glance.exe")
        && exe.ancestors().nth(2).is_some_and(|base| {
            old.eq_ignore_ascii_case(&login_command(&base.join(r"Codex Island\CodexIsland.exe")))
        }))
}

pub fn migrate_login(mode: Launch) -> io::Result<()> {
    migrate_login_at(STARTKEY, &std::env::current_exe()?, mode)
}
fn migrate_login_at(subkey: &str, exe: &std::path::Path, mode: Launch) -> io::Result<()> {
    if mode == Launch::Manual || !exe.ends_with("Glance.exe") || !legacy_login_matches(subkey, exe)?
    {
        return Ok(());
    }
    let new = login_command(exe);
    match read_login_value(subkey, APP)? {
        Some(value) if !value.eq_ignore_ascii_case(&new) => return Ok(()),
        None => write_login_value(subkey, APP, Some(&new))?,
        _ => {}
    }
    write_login_value(subkey, LEGACY_APP, None)
}
pub(super) fn set_login_value(subkey: &str, exe: &std::path::Path, mode: Launch) -> io::Result<()> {
    let new = login_command(exe);
    if let Some(existing) = read_login_value(subkey, APP)? {
        if !existing.eq_ignore_ascii_case(&new)
            && !existing
                .to_ascii_lowercase()
                .ends_with("\\glance.exe\" --login")
        {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Glance login name in use",
            ));
        }
    }
    write_login_value(
        subkey,
        APP,
        (mode != Launch::Manual).then_some(new.as_str()),
    )?;
    if legacy_login_matches(subkey, exe)? {
        write_login_value(subkey, LEGACY_APP, None)?;
    }
    Ok(())
}
fn write_login_value(subkey: &str, name: &str, command: Option<&str>) -> io::Result<()> {
    unsafe {
        let mut key = null_mut();
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            null(),
            &mut key,
            null_mut(),
        );
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let res = if let Some(command) = command {
            let val = wide(command);
            RegSetValueExW(
                key,
                wide(name).as_ptr(),
                0,
                REG_SZ,
                val.as_ptr() as _,
                (val.len() * 2) as u32,
            )
        } else {
            RegDeleteValueW(key, wide(name).as_ptr())
        };
        RegCloseKey(key);
        if res == ERROR_SUCCESS || command.is_none() && res == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(res as i32))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_only_our_existing_windows_login_command() {
        let key = format!(
            r"Software\Glance-Rename-Test-{}-{}",
            std::process::id(),
            crate::features::progress::now()
        );
        assert_ne!(key, STARTKEY);
        let exe = std::path::Path::new(r"C:\Apps\Glance\Glance.exe");
        let old = r#""C:\Apps\Codex Island\CodexIsland.exe" --login"#;
        let different = r#""C:\Other\Different.exe" --start"#;
        let get = |name| read_login_value(&key, name).unwrap();
        migrate_login_at(&key, exe, Launch::Login).unwrap();
        assert_eq!(get(APP), None);
        write_login_value(&key, LEGACY_APP, Some(old)).unwrap();
        migrate_login_at(&key, exe, Launch::Manual).unwrap();
        assert_eq!(get(APP), None);
        write_login_value(&key, APP, Some(different)).unwrap();
        migrate_login_at(&key, exe, Launch::Follow).unwrap();
        assert_eq!(get(APP).as_deref(), Some(different));
        assert_eq!(get(LEGACY_APP).as_deref(), Some(old));
        assert!(set_login_value(&key, exe, Launch::Manual).is_err());
        write_login_value(&key, APP, None).unwrap();
        for legacy in [old, r#""C:\Apps\Glance\CodexIsland.exe" --login"#] {
            write_login_value(&key, LEGACY_APP, Some(legacy)).unwrap();
            migrate_login_at(&key, exe, Launch::Follow).unwrap();
            migrate_login_at(&key, exe, Launch::Login).unwrap();
            assert_eq!(get(APP), Some(login_command(exe)));
            assert_eq!(get(LEGACY_APP), None);
            set_login_value(&key, exe, Launch::Manual).unwrap();
        }
        write_login_value(&key, LEGACY_APP, Some(different)).unwrap();
        migrate_login_at(&key, exe, Launch::Follow).unwrap();
        assert_eq!(get(APP), None);
        assert_eq!(get(LEGACY_APP).as_deref(), Some(different));
        assert_eq!(
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(&key).as_ptr()) },
            ERROR_SUCCESS
        );
    }
    // Exercise the same writer as the tray, using a private test key that has
    // no startup behavior. Never touch the user's real Run key during tests.
    #[test]
    fn login_values_are_quoted_unicode_and_reversible() {
        let key = format!(
            r"Software\Glance-Test-{}-{}",
            std::process::id(),
            crate::features::progress::now()
        );
        let exe = std::path::Path::new(r"C:\程序 文件\Glance\Glance.exe");
        let query = || {
            let mut buff = [0u16; 512];
            let mut n = std::mem::size_of_val(&buff) as u32;
            let rc = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    wide(&key).as_ptr(),
                    wide(APP).as_ptr(),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    buff.as_mut_ptr().cast(),
                    &mut n,
                )
            };
            match rc {
                ERROR_FILE_NOT_FOUND => None,
                ERROR_SUCCESS => Some(String::from_utf16(&buff[..n as usize / 2 - 1]).unwrap()),
                _ => panic!("registry error {rc}"),
            }
        };
        assert_ne!(key, STARTKEY);
        assert_eq!(query(), None);
        for mode in [Launch::Login, Launch::Follow] {
            set_login_value(&key, exe, mode).unwrap();
            assert_eq!(query(), Some(format!("\"{}\" --login", exe.display())));
        }
        set_login_value(&key, exe, Launch::Manual).unwrap();
        set_login_value(&key, exe, Launch::Manual).unwrap();
        assert_eq!(query(), None);
        assert_eq!(
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(key).as_ptr()) },
            ERROR_SUCCESS
        );
    }
}
