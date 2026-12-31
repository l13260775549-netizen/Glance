//! FSEvents can merge repeated writes to an already open WAL. kqueue observes
//! NOTE_WRITE on the file itself without opening it for reading or taking a lock.
use libc::{
    kevent, EVFILT_USER, EVFILT_VNODE, EV_ADD, EV_CLEAR, EV_ENABLE, NOTE_ATTRIB, NOTE_DELETE,
    NOTE_RENAME, NOTE_REVOKE, NOTE_TRIGGER, NOTE_WRITE,
};
use std::sync::Arc;
use std::{
    collections::HashMap,
    ffi::CString,
    io,
    os::unix::{
        ffi::OsStrExt,
        io::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    },
    path::{Path, PathBuf},
    ptr,
    sync::mpsc::SyncSender,
    thread,
};

fn change(kq: RawFd, ident: usize, filter: i16, fflags: u32) -> io::Result<()> {
    let e = kevent {
        ident,
        filter,
        flags: EV_ADD | EV_ENABLE | EV_CLEAR,
        fflags,
        data: 0,
        udata: ptr::null_mut(),
    };
    if unsafe { kevent(kq, &e, 1, ptr::null_mut(), 0, ptr::null()) } < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn track(kq: RawFd, path: &Path) -> io::Result<OwnedFd> {
    let name = CString::new(path.as_os_str().as_bytes())?;
    let fd = unsafe { libc::open(name.as_ptr(), libc::O_EVTONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    change(
        kq,
        fd.as_raw_fd() as usize,
        EVFILT_VNODE,
        NOTE_WRITE | NOTE_DELETE | NOTE_RENAME | NOTE_REVOKE | NOTE_ATTRIB,
    )?;
    Ok(fd)
}
fn attach(root: &Path, kq: RawFd, files: &mut HashMap<PathBuf, OwnedFd>) {
    let Ok(entries) = root.read_dir() else { return };
    for f in entries.flatten() {
        let n = f.file_name();
        let Some(n) = n.to_str() else { continue };
        if (n.starts_with("state_") || n.starts_with("thread_history_"))
            && (n.ends_with(".sqlite") || n.ends_with(".sqlite-wal"))
        {
            if let std::collections::hash_map::Entry::Vacant(entry) = files.entry(f.path()) {
                if let Ok(fd) = track(kq, entry.key()) {
                    entry.insert(fd);
                }
            }
        }
    }
}
pub struct Pulse {
    q: Arc<OwnedFd>,
    join: Option<thread::JoinHandle<()>>,
}
impl Pulse {
    pub fn start(root: &Path, kick: SyncSender<()>) -> io::Result<Self> {
        let fd = unsafe { libc::kqueue() };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let q = Arc::new(unsafe { OwnedFd::from_raw_fd(fd) });
        change(fd, 1, EVFILT_USER, 0)?;
        let dir = track(fd, root)?;
        let mut files = HashMap::new();
        attach(root, fd, &mut files);
        let keep = q.clone();
        let root = root.to_owned();
        let join = thread::Builder::new()
            .name("progress-wal".into())
            .spawn(move || {
                let fd = keep.as_raw_fd();
                let mut events: [kevent; 12] = unsafe { std::mem::zeroed() };
                loop {
                    let n = unsafe {
                        kevent(
                            fd,
                            ptr::null(),
                            0,
                            events.as_mut_ptr(),
                            events.len() as i32,
                            ptr::null(),
                        )
                    };
                    if n < 0 {
                        if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                            continue;
                        }
                        break;
                    }
                    let mut reload = false;
                    for e in &events[..n as usize] {
                        if e.filter == EVFILT_USER {
                            return;
                        }
                        let id = e.ident as i32;
                        if id == dir.as_raw_fd() {
                            reload = true
                        }
                        if e.fflags & (NOTE_DELETE | NOTE_RENAME | NOTE_REVOKE) != 0 {
                            files.retain(|_, v| v.as_raw_fd() != id);
                            reload = true;
                        }
                    }
                    if reload {
                        attach(&root, fd, &mut files)
                    }
                    let _ = kick.try_send(());
                }
            })?;
        Ok(Self {
            q,
            join: Some(join),
        })
    }
}
impl Drop for Pulse {
    fn drop(&mut self) {
        if change(self.q.as_raw_fd(), 1, EVFILT_USER, NOTE_TRIGGER).is_ok() {
            if let Some(t) = self.join.take() {
                let _ = t.join();
            }
        }
    }
}
