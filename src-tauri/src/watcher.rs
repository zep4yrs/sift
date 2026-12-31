//! One non-recursive, cancellable ReadDirectoryChangesW per enabled root.
//! Raw notifications only authorize observation. The engine independently checks identities.
use crate::{guard, model::*};
use std::{
    fs::OpenOptions,
    io,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
        Arc,
    },
    thread,
};
use windows_sys::Win32::{
    Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
    Storage::FileSystem::*,
    System::{
        Threading::{CreateEventW, WaitForSingleObject},
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
    },
};
#[derive(Debug, Clone)]
pub enum Event {
    New(PathBuf),
    Change(PathBuf),
    Gone(PathBuf),
    Pair(PathBuf, PathBuf),
    Lost(String),
}
pub struct Watch {
    quit: Arc<AtomicBool>,
    rx: Receiver<Event>,
    deferred: Vec<Event>,
    overflow: Arc<AtomicBool>,
    workers: Vec<thread::JoinHandle<()>>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.quit.store(true, Ordering::Release);
        for h in self.workers.drain(..) {
            let _ = h.join();
        }
    }
}
impl Watch {
    pub fn start(a: &Active) -> Self {
        let (tx, rx) = mpsc::sync_channel(8192);
        let quit = Arc::new(AtomicBool::new(false));
        let overflow = Arc::new(AtomicBool::new(false));
        let mut workers = vec![];
        for root in &a.config.sources {
            let root = root.clone();
            if let Err(e) = guard::verify_root(a, &root) {
                let _ = tx.try_send(Event::Lost(e.to_string()));
                continue;
            }
            let tx = tx.clone();
            let quit = quit.clone();
            let overflow = overflow.clone();
            let (init, recv) = mpsc::sync_channel(1);
            workers.push(thread::spawn(move || {
                if let Err(e) = watch(&root, &quit, &tx, &overflow, init) {
                    let _ = tx.try_send(Event::Lost(format!("未能监听「{}」· {e}", label(&root))));
                }
            }));
            let _ = recv.recv_timeout(std::time::Duration::from_secs(1));
        }
        Self {
            quit,
            rx,
            deferred: vec![],
            overflow,
            workers,
        }
    }
    /// Preserve events that arrived while a reader was working. A late source
    /// tree, executable companion or extraction burst vetoes unattended moves.
    pub fn risky_changes(&mut self, source: &Path) -> bool {
        self.deferred.extend(
            self.rx
                .try_iter()
                .take(8192usize.saturating_sub(self.deferred.len())),
        );
        if self.overflow.load(Ordering::Acquire) || self.deferred.len() >= 8192 {
            return true;
        }
        let mut added = 0;
        for event in &self.deferred {
            let p = match event {
                Event::Lost(_) => return true,
                Event::New(p) | Event::Pair(_, p) => p,
                _ => continue,
            };
            if p.parent() != Some(source) || guard::is_temp(&label(p)) {
                continue;
            }
            added += 1;
            if added >= 6
                || guard::dangerous_file(p)
                || std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
            {
                return true;
            }
        }
        false
    }
    #[cfg(test)]
    pub fn inject(&mut self, e: Event) {
        self.deferred.push(e);
    }
    pub fn events(&mut self) -> Vec<Event> {
        let mut e = std::mem::take(&mut self.deferred);
        e.extend(self.rx.try_iter().take(8192usize.saturating_sub(e.len())));
        if self.overflow.swap(false, Ordering::AcqRel) {
            e.push(Event::Lost("短时变化过多，未确认的项目保持原位".into()));
        }
        e
    }
}
fn watch(
    root: &Path,
    quit: &AtomicBool,
    tx: &SyncSender<Event>,
    overflow: &AtomicBool,
    init: SyncSender<()>,
) -> io::Result<()> {
    let folder = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED | FILE_FLAG_OPEN_REPARSE_POINT,
        )
        .open(root)?;
    let raw = folder.as_raw_handle();
    let eh = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if eh.is_null() {
        return Err(io::Error::last_os_error());
    }
    let _event = unsafe { OwnedHandle::from_raw_handle(eh) };
    let mut buf = vec![0u32; 16 * 1024];
    let mut init = Some(init);
    while !quit.load(Ordering::Acquire) {
        let mut ov = OVERLAPPED {
            hEvent: eh,
            ..Default::default()
        };
        let mut count = 0u32;
        let flags = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_SIZE
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let ok = unsafe {
            ReadDirectoryChangesW(
                raw,
                buf.as_mut_ptr().cast(),
                (buf.len() * 4) as u32,
                0,
                flags,
                std::ptr::null_mut(),
                &mut ov,
                None,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if let Some(ready) = init.take() {
            let _ = ready.send(());
        }
        loop {
            let status = unsafe { WaitForSingleObject(eh, 400) };
            if quit.load(Ordering::Acquire) || !matches!(status, WAIT_OBJECT_0 | WAIT_TIMEOUT) {
                // Await cancellation before the buffer, event and OVERLAPPED can be dropped.
                unsafe {
                    CancelIoEx(raw, &ov);
                    GetOverlappedResult(raw, &ov, &mut count, 1);
                }
                return if quit.load(Ordering::Acquire) {
                    Ok(())
                } else {
                    Err(io::Error::last_os_error())
                };
            }
            if status == WAIT_OBJECT_0 {
                break;
            }
        }
        if unsafe { GetOverlappedResult(raw, &ov, &mut count, 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if count == 0 || count as usize > buf.len() * 4 {
            overflow.store(true, Ordering::Release);
            continue;
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), count as usize) };
        let mut pos = 0;
        let mut old = None;
        while pos + 12 <= bytes.len() {
            let field =
                |o: usize| u32::from_le_bytes(bytes[pos + o..pos + o + 4].try_into().unwrap());
            let next = field(0) as usize;
            let action = field(4);
            let size = field(8) as usize;
            if !size.is_multiple_of(2) || pos + 12 + size > bytes.len() {
                overflow.store(true, Ordering::Release);
                break;
            }
            let name = String::from_utf16(
                &bytes[pos + 12..pos + 12 + size]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(u16::from_le_bytes)
                    .collect::<Vec<_>>(),
            );
            if let Ok(n) = name {
                if !n.contains(['\\', '/']) && n != "." && n != ".." {
                    let p = root.join(n);
                    let event = match action {
                        FILE_ACTION_ADDED => Some(Event::New(p)),
                        FILE_ACTION_REMOVED => Some(Event::Gone(p)),
                        FILE_ACTION_MODIFIED => Some(Event::Change(p)),
                        FILE_ACTION_RENAMED_OLD_NAME => {
                            old = Some(p);
                            None
                        }
                        FILE_ACTION_RENAMED_NEW_NAME => Some(if let Some(prev) = old.take() {
                            Event::Pair(prev, p)
                        } else {
                            Event::New(p)
                        }),
                        _ => None,
                    };
                    if let Some(e) = event {
                        match tx.try_send(e) {
                            Err(TrySendError::Full(_)) => overflow.store(true, Ordering::Release),
                            Err(TrySendError::Disconnected(_)) => return Ok(()),
                            _ => {}
                        }
                    }
                }
            }
            if next == 0 || next < 12 {
                break;
            }
            pos += next;
        }
    }
    Ok(())
}
