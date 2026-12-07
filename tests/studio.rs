//! Checks the Studio pairing command and its local API request.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use anyhow::Result;
use musicindex_live_publisher::studio::{error_code, key_path, pair};
use serde_json::{Value, json};

#[test]
fn studio_key_path_uses_the_config_folder() {
    assert_eq!(
        key_path(Path::new("/x/inst/config.toml")),
        Path::new("/x/inst/studio/studio.key")
    );
    assert_eq!(
        key_path(Path::new("config.toml")),
        Path::new("studio/studio.key")
    );
}

fn config(path: &Path) -> Result<()> {
    fs::write(
        path,
        "# keep this comment\nwatch_dir = '/w'\nendpoint = 'https://relay.example:8443/v1/liveitems?x=1'\n[[target]]\nname = 'main'\nevent_id = 'event-a'\ntoken_file = '/missing-token'\n",
    )?;
    Ok(())
}

struct StudioStub {
    origin: String,
    received: mpsc::Receiver<(String, Value)>,
    server: thread::JoinHandle<()>,
}

fn stub(status: u16, response: Value) -> Result<StudioStub> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let origin = format!("http://{}", listener.local_addr()?);
    let (sender, receiver) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream);
        let mut request = String::new();
        reader.read_line(&mut request).unwrap();
        let mut length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some((key, value)) = line.split_once(':')
                && key.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        sender
            .send((request, serde_json::from_slice(&body).unwrap()))
            .unwrap();
        let body = response.to_string();
        write!(reader.get_mut(), "HTTP/1.1 {status} Result\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
    });
    Ok(StudioStub {
        origin,
        received: receiver,
        server: handle,
    })
}

#[test]
fn studio_pair_posts_relay_origin_and_saves_studio_origin() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    config(&path)?;
    let original = fs::read_to_string(&path)?;
    let StudioStub {
        origin,
        received,
        server,
    } = stub(200, json!({"id": 1, "name": "Publisher"}))?;
    let connection = pair(&path, &format!("{origin}#pair=K7M2-Q9XD"))?;
    let (request, body) = received.recv_timeout(Duration::from_secs(5))?;
    server.join().unwrap();
    assert_eq!(request, "POST /app/v1/pair HTTP/1.1\r\n");
    assert_eq!(body["live_value_origin"], "https://relay.example:8443");
    assert!(connection.ok);
    assert_eq!(connection.studio_origin, origin);
    assert_eq!(connection.live_value_origin, "https://relay.example:8443");
    assert_eq!(
        Some(connection.short_key.clone()),
        musicindex_live_publisher::studio::existing_short_key(&path)?
    );
    assert!(fs::read_to_string(&path)?.starts_with(&original));
    let summary = musicindex_live_publisher::show_config(&path)?;
    assert_eq!(summary.studio.unwrap().origin, origin);
    let secret = fs::read_to_string(key_path(&path))?;
    assert!(!serde_json::to_string(&connection)?.contains(secret.trim()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(key_path(&path))?.permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(key_path(&path).parent().unwrap())?
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
    }
    Ok(())
}

#[test]
fn studio_pair_accepts_code_with_saved_origin_and_reports_code_used() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    config(&path)?;
    let StudioStub {
        origin,
        received,
        server,
    } = stub(409, json!({"error": {"code": "app_code_used"}}))?;
    let mut text = fs::read_to_string(&path)?;
    text.push_str(&format!("\n[studio]\norigin = '{origin}'\n"));
    fs::write(&path, &text)?;
    let error = pair(&path, "K7M2-Q9XD").unwrap_err();
    received.recv_timeout(Duration::from_secs(5))?;
    server.join().unwrap();
    assert_eq!(error_code(&error), "app_code_used");
    let message = error.to_string();
    assert!(message.contains("different app possibly used"));
    assert!(message.contains("Remove that app in Studio"));
    assert!(message.contains("make a new pairing text"));
    assert!(!format!("{error:#}").contains("K7M2"));
    assert_eq!(fs::read_to_string(&path)?, text);
    Ok(())
}

#[test]
fn studio_connect_refuses_pairing_argument_without_echo() -> Result<()> {
    for json in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"));
        command.args(["studio", "connect", "--config", "/missing/config.toml"]);
        if json {
            command.arg("--json");
        }
        let output = command.arg("K7M2-Q9XD").output()?;
        assert!(!output.status.success());
        let all = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(all.contains("does not take the pairing text as an argument"));
        assert!(!all.contains("K7M2"));
        if json {
            let value: Value = serde_json::from_slice(&output.stdout)?;
            assert_eq!(value["ok"], false);
            assert!(value["code"].is_string());
        }
    }
    Ok(())
}

#[test]
fn studio_show_with_no_key_does_not_create_one() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    config(&path)?;
    assert!(
        musicindex_live_publisher::show_config(&path)?
            .short_key
            .is_none()
    );
    assert!(!key_path(&path).exists());
    Ok(())
}

#[test]
fn studio_pair_replaces_saved_origin_and_keeps_other_lines() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    config(&path)?;
    let initial = fs::read_to_string(&path)?;
    let original = format!(
        "{initial}\n[studio] # keep header\norigin = 'https://old.example' # keep origin comment\n[extra]\nnote = 'keep'\n"
    );
    fs::write(&path, &original)?;
    let StudioStub {
        origin,
        received,
        server,
    } = stub(200, json!({}))?;
    pair(&path, &format!("{origin}#pair=K7M2-Q9XD"))?;
    received.recv_timeout(Duration::from_secs(5))?;
    server.join().unwrap();
    assert_eq!(
        fs::read_to_string(&path)?,
        original.replace("'https://old.example'", &format!("\"{origin}\""))
    );
    Ok(())
}

#[test]
fn studio_pair_hides_an_unknown_server_error_code() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    config(&path)?;
    let StudioStub {
        origin,
        received,
        server,
    } = stub(400, json!({"error": {"code": "K7M2-Q9XD"}}))?;
    let error = pair(&path, &format!("{origin}#pair=K7M2-Q9XD")).unwrap_err();
    received.recv_timeout(Duration::from_secs(5))?;
    server.join().unwrap();
    assert!(!format!("{error:#}").contains("K7M2"));
    Ok(())
}
