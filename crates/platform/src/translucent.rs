//! The settings of TranslucentTB, read again whenever they are written. Nothing is written there.
use crate::Post;
use smooth_core::translucent::Settings;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::core::HSTRING;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};

/// The file of the one from the Store, or the one in `TRANSLUCENTTB_SETTINGS`.
fn file() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("TRANSLUCENTTB_SETTINGS") {
        return Some(p.into());
    }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Packages\28017CharlesMilette.TranslucentTB_v826wp6bftszj\RoamingState\settings.json"))
}
fn read(path: &Path) -> Option<Settings> {
    Settings::parse(&std::fs::read_to_string(path).ok()?)
}

/// Reports the settings now and after every change; sleeps in between. Never reports anything where
/// TranslucentTB has not been used.
pub fn watch(post: Post<Settings>) {
    crate::util::thread("translucenttb", move || {
        let Some(path) = file() else { return };
        let Some(dir) = path.parent().filter(|d| d.is_dir()) else { return };
        let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
        // Listen first, so that nothing falls between reading and listening.
        let h = unsafe { FindFirstChangeNotificationW(&HSTRING::from(dir.as_os_str()), false, what) };
        let mut last = None;
        loop {
            // What cannot be read is being written, or was broken by hand: the last good one stays.
            if let Some(s) = read(&path).filter(|s| last != Some(*s)) {
                last = Some(s);
                post(s);
            }
            let Ok(h) = h else { return };
            unsafe {
                if WaitForSingleObject(h, INFINITE) != WAIT_OBJECT_0 {
                    let _ = FindCloseChangeNotification(h);
                    return;
                }
                // It is written next to the old one and swapped in, which is more than one change.
                std::thread::sleep(Duration::from_millis(100));
                if FindNextChangeNotification(h).is_err() {
                    let _ = FindCloseChangeNotification(h);
                    return;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_file_is_reported_and_a_broken_one_is_not() {
        let dir = std::env::temp_dir().join(format!("smooth-translucent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let write = |t: &str| {
            let new = dir.join("settings.tmp");
            std::fs::write(&new, t).unwrap();
            std::fs::rename(&new, &path).unwrap();
        };
        let blur = r#"{"desktop_appearance": {"accent": "blur"}}"#;
        write("{}");
        std::env::set_var("TRANSLUCENTTB_SETTINGS", &path);
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        watch(std::sync::Arc::new(move |s| {
            let _ = tx.lock().unwrap().send(s);
        }));
        let next = || rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(Some(next()), Settings::parse("{}"));
        std::fs::write(&path, "{\"desktop_app").unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());
        write(blur);
        assert_eq!(Some(next()), Settings::parse(blur));
        // Written in place, as an editor does.
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(Some(next()), Settings::parse("{}"));
    }
}
