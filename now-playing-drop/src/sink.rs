use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};

/// Describes whether an output file has content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Presence {
    /// Write this content when it differs from the current content.
    Present(String),
    /// Remove the output file if it exists.
    Absent,
}

/// Writes content to one file and skips unchanged writes.
#[derive(Debug)]
pub struct OutputFile {
    path: PathBuf,
    last: Option<String>,
    whole_second_steps: bool,
    last_whole_second: Option<u64>,
}

impl OutputFile {
    /// Creates an output sink for `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            last: None,
            whole_second_steps: false,
            last_whole_second: None,
        }
    }

    /// Creates an output sink that gives each changed write a new whole second.
    pub fn with_whole_second_steps(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            last: None,
            whole_second_steps: true,
            last_whole_second: None,
        }
    }

    /// Applies the requested file presence.
    ///
    /// # Errors
    ///
    /// Returns an error when a write, rename, or removal fails.
    pub fn set(&mut self, presence: Presence) -> Result<()> {
        match presence {
            Presence::Present(content) if self.last.as_deref() != Some(&content) => {
                let written_second = write_atomic_inner(
                    &self.path,
                    content.as_bytes(),
                    self.whole_second_steps
                        .then_some(&mut self.last_whole_second),
                )?;
                if let Some(second) = written_second {
                    self.last_whole_second = Some(second);
                }
                self.last = Some(content);
                Ok(())
            }
            Presence::Present(_) => Ok(()),
            Presence::Absent => {
                remove_file_if_exists(&self.path)?;
                self.last = None;
                Ok(())
            }
        }
    }
}

/// Writes `bytes` to a temporary file in the same directory, then renames it
/// to `path` (AGENTS.md §6). After a failed rename, the temporary file is removed.
///
/// # Errors
///
/// Returns an error when the file name is not UTF-8, or when the write or the
/// rename fails.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic_inner(path, bytes, None).map(|_| ())
}

fn write_atomic_inner(
    path: &Path,
    bytes: &[u8],
    last_whole_second: Option<&mut Option<u64>>,
) -> Result<Option<u64>> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| anyhow!("output path has no UTF-8 file name: {}", path.display()))?;
    let mut temporary = tempfile::Builder::new()
        .prefix(&format!(".{name}."))
        .suffix(".tmp")
        .tempfile_in(parent)
        .with_context(|| format!("create temporary output for {}", path.display()))?;
    let temp_path = temporary.path().to_path_buf();
    temporary
        .write_all(bytes)
        .with_context(|| format!("write temporary output {}", temp_path.display()))?;
    let written_second = if let Some(last_second) = last_whole_second {
        let modified = temporary
            .as_file()
            .metadata()
            .with_context(|| format!("read temporary output time {}", temp_path.display()))?
            .modified()
            .with_context(|| format!("read temporary output time {}", temp_path.display()))?;
        let clock_second = modified
            .duration_since(UNIX_EPOCH)
            .context("temporary output time is before the Unix epoch")?
            .as_secs();
        let second = match *last_second {
            Some(previous) if clock_second <= previous => {
                let next = previous + 1;
                temporary
                    .as_file()
                    .set_modified(UNIX_EPOCH + Duration::from_secs(next))
                    .with_context(|| {
                        format!("set temporary output time {}", temp_path.display())
                    })?;
                next
            }
            _ => clock_second,
        };
        Some(second)
    } else {
        None
    };
    temporary
        .persist(path)
        .map_err(|error| error.error)
        .with_context(|| {
            format!(
                "rename temporary output {} to {}",
                temp_path.display(),
                path.display()
            )
        })?;
    Ok(written_second)
}

/// Removes `path` and treats a missing file as success.
///
/// # Errors
///
/// Returns an error when the file cannot be removed.
pub fn remove_file_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("remove {}", path.display())),
    }
}

/// Writes `path` with no text, unless it already holds no text.
///
/// A shutdown guard uses this function. The guard holds only a path. It has
/// no live `OutputFile` cache. This function reads the file first. AGENTS.md
/// §6 forbids a rewrite when the content does not change. A missing file, or
/// any file this function cannot read, counts as not empty. This function
/// then writes it.
///
/// # Errors
///
/// Returns an error when the atomic write fails.
pub fn ensure_empty_file(path: &Path) -> Result<()> {
    let already_empty = fs::read(path)
        .map(|bytes| bytes.is_empty())
        .unwrap_or(false);
    if already_empty {
        return Ok(());
    }
    OutputFile::new(path).set(Presence::Present(String::new()))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::SystemTime;

    use anyhow::Result;
    use tempfile::TempDir;

    use super::*;

    #[cfg(unix)]
    #[test]
    fn atomic_write_does_not_follow_old_temporary_symlink() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("metadata.txt");
        let victim = temp.path().join("victim.txt");
        fs::write(&victim, "original")?;
        let old_temp = temp
            .path()
            .join(format!(".metadata.txt.{}.tmp", std::process::id()));
        std::os::unix::fs::symlink(&victim, &old_temp)?;

        write_atomic(&path, b"new content")?;

        assert_eq!(fs::read(&victim)?, b"original");
        assert_eq!(fs::read(&path)?, b"new content");
        assert!(old_temp.is_symlink());
        Ok(())
    }

    #[test]
    fn atomic_write_success_leaves_no_temporary_file() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("metadata.txt");
        fs::write(&path, "old content")?;

        write_atomic(&path, b"new content")?;

        assert_eq!(fs::read(&path)?, b"new content");
        let entries = fs::read_dir(temp.path())?.collect::<std::io::Result<Vec<_>>>()?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path(), path);
        Ok(())
    }

    #[test]
    fn atomic_write_failed_persist_leaves_no_temporary_file() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("metadata.txt");
        fs::create_dir(&path)?;
        fs::write(path.join("keep"), "original")?;

        let error = write_atomic(&path, b"new content").unwrap_err();

        assert!(error.to_string().contains("rename temporary output"));
        assert_eq!(fs::read(path.join("keep"))?, b"original");
        let entries = fs::read_dir(temp.path())?.collect::<std::io::Result<Vec<_>>>()?;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path(), path);
        Ok(())
    }

    #[test]
    fn sink_writes_removes_and_ignores_redundant_content() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("metadata.txt");
        let mut output = OutputFile::new(&path);

        output.set(Presence::Present("one".to_string()))?;
        assert_eq!(fs::read_to_string(&path)?, "one");
        let first_mtime = modified(&path)?;

        output.set(Presence::Present("one".to_string()))?;
        assert_eq!(modified(&path)?, first_mtime);

        output.set(Presence::Absent)?;
        assert!(!path.exists());
        output.set(Presence::Absent)?;
        Ok(())
    }

    fn modified(path: &Path) -> Result<SystemTime> {
        Ok(fs::metadata(path)?.modified()?)
    }

    #[test]
    fn sink_writes_empty_content_atomically_and_skips_redundant_write() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("now-playing.txt");
        let mut output = OutputFile::new(&path);

        output.set(Presence::Present(String::new()))?;
        assert!(path.exists());
        assert_eq!(fs::read_to_string(&path)?, "");
        let first_mtime = modified(&path)?;

        output.set(Presence::Present(String::new()))?;
        assert_eq!(modified(&path)?, first_mtime);
        Ok(())
    }

    #[test]
    fn ensure_empty_file_writes_when_content_present() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("now-playing.txt");
        fs::write(&path, "stale title")?;

        ensure_empty_file(&path)?;

        assert!(path.exists());
        assert_eq!(fs::read_to_string(&path)?, "");
        Ok(())
    }

    #[test]
    fn ensure_empty_file_skips_rewrite_when_already_empty() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("now-playing.txt");
        fs::write(&path, "")?;
        let first_mtime = modified(&path)?;

        ensure_empty_file(&path)?;

        assert_eq!(modified(&path)?, first_mtime);
        Ok(())
    }

    #[test]
    fn ensure_empty_file_creates_missing_file() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("now-playing.txt");
        assert!(!path.exists());

        ensure_empty_file(&path)?;

        assert!(path.exists());
        assert_eq!(fs::read_to_string(&path)?, "");
        Ok(())
    }

    #[test]
    fn whole_second_steps_advance_for_each_changed_write() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("now-playing.txt");
        let mut output = OutputFile::with_whole_second_steps(&path);
        let mut seconds = Vec::new();

        for content in ["one", "two", "three"] {
            output.set(Presence::Present(content.to_owned()))?;
            seconds.push(modified(&path)?.duration_since(UNIX_EPOCH)?.as_secs());
        }

        assert!(
            seconds[0] < seconds[1] && seconds[1] < seconds[2],
            "ADR 0008 §The Song File For `butt` requires each changed write to get a new whole second"
        );
        Ok(())
    }

    #[test]
    fn whole_second_steps_skip_unchanged_content() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("now-playing.txt");
        let mut output = OutputFile::with_whole_second_steps(&path);
        output.set(Presence::Present("same".to_owned()))?;
        let first_mtime = modified(&path)?;

        output.set(Presence::Present("same".to_owned()))?;

        assert_eq!(
            modified(&path)?,
            first_mtime,
            "ADR 0008 §The Song File For `butt` requires an unchanged write to keep its modification time"
        );
        Ok(())
    }

    #[test]
    fn ordinary_output_keeps_the_clock_time() -> Result<()> {
        let temp = TempDir::new()?;
        let path = temp.path().join("metadata.txt");
        let mut output = OutputFile::new(&path);
        let before = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_secs();

        output.set(Presence::Present("content".to_owned()))?;

        let after = std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_secs();
        let actual = modified(&path)?.duration_since(UNIX_EPOCH)?.as_secs();
        assert!(
            actual >= before && actual <= after,
            "ADR 0008 §The Song File For `butt` requires the whole-second option to leave ordinary output unchanged"
        );
        Ok(())
    }
}
