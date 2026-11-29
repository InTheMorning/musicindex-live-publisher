//! The tag read of a history row.
//!
//! A file that the producer cannot read is a warning at the default log
//! level. Without the warning, a track that the operator hears gets no route
//! and no picture, and the log shows no cause. An example is a file in `/tmp`
//! that the unit cannot read because of `PrivateTmp=`.

use std::path::Path;

use crate::tags::{TrackTags, read_tags, read_tags_with_picture};

/// Reads the tags of `path`, and the embedded picture when `with_picture` is
/// true. A failure writes one warning with the path and the cause, and gives
/// `None`.
pub fn read_row_tags(path: &Path, with_picture: bool) -> Option<(TrackTags, Option<Vec<u8>>)> {
    let read = if with_picture {
        read_tags_with_picture(path)
    } else {
        read_tags(path).map(|tags| (tags, None))
    };
    match read {
        Ok(read) => Some(read),
        Err(error) => {
            tracing::warn!(
                path = %path.display(),
                error = %format!("{error:#}"),
                "cannot read the tags of the track file; the track is not payable and has no picture"
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{Arc, Mutex};

    use tracing_subscriber::fmt::MakeWriter;

    use super::*;

    #[derive(Clone, Default)]
    struct Captured(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Captured {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("log buffer").extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for Captured {
        type Writer = Self;

        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    /// Journeys item 5: on 2026-11-29 the producer could not read files in
    /// `/tmp` and wrote no line at the default log level.
    #[test]
    fn an_unreadable_file_is_a_warning_at_the_default_level() {
        let captured = Captured::default();
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter("info")
            .with_writer(captured.clone())
            .with_ansi(false)
            .finish();
        let path = Path::new("/nonexistent/musicindex/track.mp3");

        tracing::subscriber::with_default(subscriber, || {
            assert!(read_row_tags(path, false).is_none());
            assert!(read_row_tags(path, true).is_none());
        });

        let log =
            String::from_utf8(captured.0.lock().expect("log buffer").clone()).expect("utf-8 log");
        assert_eq!(log.matches("WARN").count(), 2, "{log}");
        assert_eq!(
            log.matches("path=/nonexistent/musicindex/track.mp3")
                .count(),
            2,
            "{log}"
        );
    }
}
