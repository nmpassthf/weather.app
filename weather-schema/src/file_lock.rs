//! Cross-platform advisory-compatible file locking for lock files that also store
//! readable metadata (such as `engine.lock`).
//!
//! On Unix, `flock`/`fcntl` locks are advisory so other processes can read lock metadata
//! while the exclusive lock is held.
//!
//! On Windows, `LockFileEx` is a mandatory byte-range lock: locking the whole file
//! (`[0..u64::MAX]`) causes `ReadFile` in `weather-daemon probe` to fail with
//! `ERROR_LOCK_VIOLATION` (os error 33). Locking a single sentinel byte far beyond EOF
//! (`0x4000_0000`, the same pattern SQLite uses on Windows) enforces mutual exclusion
//! while keeping bytes `[0..EOF]` readable by concurrent probes.

use std::{fs::File, io};

/// Acquire an exclusive lock without blocking. Returns `ErrorKind::WouldBlock` if contended.
pub fn try_lock_exclusive(file: &File) -> io::Result<()> {
    platform::try_lock_exclusive(file)
}

/// Acquire a shared lock without blocking. Returns `ErrorKind::WouldBlock` if contended.
pub fn try_lock_shared(file: &File) -> io::Result<()> {
    platform::try_lock_shared(file)
}

/// Acquire an exclusive lock, blocking until available.
pub fn lock_exclusive(file: &File) -> io::Result<()> {
    platform::lock_exclusive(file)
}

/// Acquire a shared lock, blocking until available.
pub fn lock_shared(file: &File) -> io::Result<()> {
    platform::lock_shared(file)
}

/// Release a previously acquired lock on `file`.
pub fn unlock(file: &File) -> io::Result<()> {
    platform::unlock(file)
}

#[cfg(not(windows))]
mod platform {
    use std::{fs::File, io};

    use fs2::FileExt;

    pub fn try_lock_exclusive(file: &File) -> io::Result<()> {
        FileExt::try_lock_exclusive(file)
    }

    pub fn try_lock_shared(file: &File) -> io::Result<()> {
        FileExt::try_lock_shared(file)
    }

    pub fn lock_exclusive(file: &File) -> io::Result<()> {
        FileExt::lock_exclusive(file)
    }

    pub fn lock_shared(file: &File) -> io::Result<()> {
        FileExt::lock_shared(file)
    }

    pub fn unlock(file: &File) -> io::Result<()> {
        FileExt::unlock(file)
    }
}

#[cfg(windows)]
mod platform {
    use std::{fs::File, io, os::windows::io::AsRawHandle};

    use windows_sys::Win32::{
        Foundation::ERROR_LOCK_VIOLATION,
        Storage::FileSystem::{
            LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx, UnlockFileEx,
        },
        System::IO::OVERLAPPED,
    };

    /// 1 GiB sentinel byte offset well beyond lock metadata JSON so `ReadFile` on
    /// `[0..EOF]` never collides with Windows mandatory byte-range locks.
    const SENTINEL_OFFSET: u32 = 0x4000_0000;

    fn sentinel_overlapped() -> OVERLAPPED {
        let mut overlapped = OVERLAPPED::default();
        overlapped.Anonymous.Anonymous.Offset = SENTINEL_OFFSET;
        overlapped.Anonymous.Anonymous.OffsetHigh = 0;
        overlapped
    }

    fn lock_with_flags(file: &File, flags: u32) -> io::Result<()> {
        let mut overlapped = sentinel_overlapped();
        let ok = unsafe { LockFileEx(file.as_raw_handle(), flags, 0, 1, 0, &mut overlapped) };
        if ok != 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() == Some(ERROR_LOCK_VIOLATION as i32) {
            return Err(io::Error::new(io::ErrorKind::WouldBlock, err));
        }
        Err(err)
    }

    pub fn try_lock_exclusive(file: &File) -> io::Result<()> {
        lock_with_flags(file, LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY)
    }

    pub fn try_lock_shared(file: &File) -> io::Result<()> {
        lock_with_flags(file, LOCKFILE_FAIL_IMMEDIATELY)
    }

    pub fn lock_exclusive(file: &File) -> io::Result<()> {
        lock_with_flags(file, LOCKFILE_EXCLUSIVE_LOCK)
    }

    pub fn lock_shared(file: &File) -> io::Result<()> {
        lock_with_flags(file, 0)
    }

    pub fn unlock(file: &File) -> io::Result<()> {
        let mut overlapped = sentinel_overlapped();
        let ok = unsafe { UnlockFileEx(file.as_raw_handle(), 0, 1, 0, &mut overlapped) };
        if ok != 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::OpenOptions,
        io::{Read, Write},
    };

    use super::*;

    #[test]
    fn exclusive_lock_blocks_contenders_while_keeping_metadata_readable() {
        let dir = std::env::temp_dir().join(format!(
            "weather-file-lock-test-{}",
            crate::correlation_id("lock")
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("engine.lock");

        let mut owner = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        try_lock_exclusive(&owner).unwrap();
        owner.write_all(b"{\"pid\":123}\n").unwrap();
        owner.sync_data().unwrap();

        let mut probe = OpenOptions::new().read(true).open(&path).unwrap();
        let mut body = String::new();
        probe.read_to_string(&mut body).unwrap();
        assert_eq!(body, "{\"pid\":123}\n");

        let err = try_lock_shared(&probe).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::WouldBlock);

        unlock(&owner).unwrap();
        try_lock_shared(&probe).unwrap();
        unlock(&probe).unwrap();

        drop(probe);
        drop(owner);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
