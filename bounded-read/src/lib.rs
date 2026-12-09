//! Bounded reads of regular files from other processes
//!
//! Unix opens refuse symbolic links and use nonblocking descriptors.
//! Metadata checks use the opened descriptor. Other platforms keep the file type and byte limit checks.
//! Errors use `InvalidInput` for file types and `FileTooLarge` for byte limits.
//! Other I/O errors keep their initial `ErrorKind`. Each error names the path.

use std::fs::{File, Metadata, OpenOptions};
use std::io::{self, Read};
use std::path::Path;

fn at_path(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

/// Opens a regular file for input and returns its descriptor metadata
///
/// # Errors
/// Returns an error if the open or metadata check fails, or the file is not regular.
pub fn open_regular(path: &Path) -> io::Result<(File, Metadata)> {
    let mut options = OpenOptions::new();
    options.read(true);
    open_regular_with_options(path, &options)
}

/// Opens a regular file with the caller's options and returns its descriptor metadata
///
/// Unix safety flags replace the custom flags in `options`.
/// Callers must not select truncation before the type check.
///
/// # Errors
/// Returns an error if the open or metadata check fails, or the file is not regular.
pub fn open_regular_with_options(
    path: &Path,
    options: &OpenOptions,
) -> io::Result<(File, Metadata)> {
    #[cfg(unix)]
    let options = {
        let mut options = options.clone();
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC);
        options
    };
    let file = options.open(path).map_err(|error| at_path(path, error))?;
    let metadata = file.metadata().map_err(|error| at_path(path, error))?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a regular file", path.display()),
        ));
    }
    Ok((file, metadata))
}

/// Reads an opened file with a byte limit
///
/// Use the file from `open_regular` after the owner and mode checks.
/// The read uses at most `limit` bytes plus one byte. An error returns no data.
///
/// # Errors
/// Returns an error if the read fails or the file exceeds `limit`.
pub fn read_opened(file: File, path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| at_path(path, error))?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!("{} exceeds the limit of {limit} bytes", path.display()),
        ));
    }
    Ok(bytes)
}

/// Opens and reads a regular file with a byte limit
///
/// # Errors
/// Returns an error if the open, type check, or bounded read fails.
pub fn read_bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let (file, _) = open_regular(path)?;
    read_opened(file, path, limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_at_limit_returns_all_bytes() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("input");
        std::fs::write(&path, b"1234")?;
        assert_eq!(read_bounded(&path, 4)?, b"1234");
        Ok(())
    }

    #[test]
    fn file_above_limit_returns_size_error() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("input");
        std::fs::write(&path, b"12345")?;
        let error = read_bounded(&path, 4).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
        assert!(error.to_string().contains(&path.display().to_string()));
        assert!(error.to_string().contains("4 bytes"));
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_link_does_not_return_target_bytes() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("target");
        let path = dir.path().join("input");
        std::fs::write(&target, b"secret")?;
        std::os::unix::fs::symlink(target, &path)?;
        assert!(read_bounded(&path, 20).is_err());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn fifo_without_writer_returns_type_error_before_timeout() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("input");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&path)
                .status()?
                .success()
        );
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || send.send(read_bounded(&path, 20)).unwrap());
        let error = receive
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap()
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        Ok(())
    }

    #[test]
    fn directory_returns_error() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(read_bounded(dir.path(), 20).is_err());
        Ok(())
    }
}
