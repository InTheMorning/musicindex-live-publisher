//! Bounded reads of regular files and HTTP response bodies
//!
//! Unix opens refuse symbolic links and use nonblocking descriptors.
//! Metadata checks use the opened descriptor. Other platforms keep the file type and byte limit checks.
//! Errors use `InvalidInput` for file types and `FileTooLarge` for byte limits.
//! Other I/O errors keep their initial `ErrorKind`. Each error names the path or URL.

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

/// Reads an HTTP response body with a byte limit
///
/// The limit applies to decoded body bytes. The read does not use `Content-Length`.
///
/// # Errors
/// Returns an error if the read fails or the body exceeds `limit`.
/// Each error names the URL. An error for a body above the limit also names the limit.
pub fn read_response(response: reqwest::blocking::Response, limit: u64) -> io::Result<Vec<u8>> {
    let url = response.url().clone();
    let mut bytes = Vec::new();
    response
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| io::Error::new(error.kind(), format!("{url}: {error}")))?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            format!("{url} exceeds the limit of {limit} bytes"),
        ));
    }
    Ok(bytes)
}

/// Parses JSON from an HTTP response body with a byte limit
///
/// # Errors
/// Returns an error if the bounded read or JSON parse fails.
pub fn response_json<T: serde::de::DeserializeOwned>(
    response: reqwest::blocking::Response,
    limit: u64,
) -> io::Result<T> {
    let url = response.url().clone();
    let bytes = read_response(response, limit)?;
    serde_json::from_slice(&bytes)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, format!("{url}: {error}")))
}

/// Decodes text from an HTTP response body with a byte limit
///
/// Uses the response charset, with UTF-8 as the default, as reqwest does.
/// Byte order marks select the encoding. Invalid sequences get replacement characters.
///
/// # Errors
/// Returns an error if the bounded read fails.
pub fn response_text(response: reqwest::blocking::Response, limit: u64) -> io::Result<String> {
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<mime::Mime>().ok());
    let charset = content_type
        .as_ref()
        .and_then(|mime| mime.get_param("charset"))
        .map_or("utf-8", |charset| charset.as_str());
    let encoding =
        encoding_rs::Encoding::for_label(charset.as_bytes()).unwrap_or(encoding_rs::UTF_8);
    let bytes = read_response(response, limit)?;
    Ok(encoding.decode(&bytes).0.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_response(body: &[u8], headers: &str) -> reqwest::blocking::Response {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/body", listener.local_addr().unwrap());
        let body = body.to_vec();
        let headers = headers.to_owned();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut reader = BufReader::new(&mut stream);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\n{headers}\r\n"
            )
            .unwrap();
            let _ = stream.write_all(&body);
        });
        reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap()
            .get(url)
            .send()
            .unwrap()
    }

    #[test]
    fn response_at_limit_returns_all_bytes() {
        let response = http_response(b"1234", "Content-Length: 4\r\n");
        assert_eq!(read_response(response, 4).unwrap(), b"1234");
    }

    #[test]
    fn response_above_limit_returns_size_error() {
        let response = http_response(b"12345", "Content-Length: 5\r\n");
        let url = response.url().to_string();
        let error = read_response(response, 4).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
        assert!(error.to_string().contains(&url));
        assert!(error.to_string().contains("4 bytes"));
    }

    #[test]
    fn chunked_response_above_limit_returns_size_error() {
        let response = http_response(
            b"3\r\n123\r\n2\r\n45\r\n0\r\n\r\n",
            "Transfer-Encoding: chunked\r\n",
        );
        assert!(response.content_length().is_none());
        let error = read_response(response, 4).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::FileTooLarge);
    }

    #[test]
    fn response_json_parses_bounded_bytes_and_rejects_invalid_json() {
        let response = http_response(b"[1]", "Content-Length: 3\r\n");
        assert_eq!(response_json::<Vec<u8>>(response, 3).unwrap(), vec![1]);
        let response = http_response(b"[1] ", "Content-Length: 4\r\n");
        assert_eq!(
            response_json::<Vec<u8>>(response, 3).unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
        let response = http_response(b"bad", "Content-Length: 3\r\n");
        assert_eq!(
            response_json::<Vec<u8>>(response, 3).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn response_text_preserves_charset_bom_and_replacement() {
        let response = http_response(
            b"caf\xe9",
            "Content-Type: text/plain; charset=windows-1252\r\nContent-Length: 4\r\n",
        );
        assert_eq!(response_text(response, 4).unwrap(), "café");
        let response = http_response(b"\xef\xbb\xbfx\xff", "Content-Length: 5\r\n");
        assert_eq!(response_text(response, 5).unwrap(), "x\u{fffd}");
        let response = http_response(b"12345", "Content-Length: 5\r\n");
        assert_eq!(
            response_text(response, 4).unwrap_err().kind(),
            io::ErrorKind::FileTooLarge
        );
    }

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
