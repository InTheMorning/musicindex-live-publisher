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
        let (mut reader, request, body) = read_request(stream);
        sender.send((request, body)).unwrap();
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

fn read_request(stream: std::net::TcpStream) -> (BufReader<std::net::TcpStream>, String, Value) {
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
    let body = if body.is_empty() {
        json!(null)
    } else {
        serde_json::from_slice(&body).unwrap()
    };
    (reader, request, body)
}

use musicindex_live_publisher::studio::{RetryPolicy, live_value_uris, run_target};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use studio_app_client::nostr::nips::nip44::{self, Nonce};
use studio_app_client::nostr::prelude::{Keys, SecretKey};
use studio_app_client::{AppSigner, FileSigner};

fn fast_policy() -> RetryPolicy {
    RetryPolicy {
        initial_backoff: Duration::from_millis(5),
        max_backoff: Duration::from_millis(20),
        failure_limit: Duration::from_millis(45),
        draft_wait: Duration::from_millis(35),
        grant_wait: Duration::from_millis(5),
    }
}

struct LiveStudio {
    origin: String,
    requests: Arc<Mutex<Vec<(String, Value, Instant)>>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for LiveStudio {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        self.handle.take().unwrap().join().unwrap();
    }
}

fn live_stub(
    path: &Path,
    mut answer: impl FnMut(&str, &Value) -> (u16, Value) + Send + 'static,
) -> Result<LiveStudio> {
    let signer = FileSigner::load_or_create(key_path(path))?;
    let sender = Keys::new(SecretKey::from_slice(&[7; 32])?);
    let ciphertext = nip44::encrypt_with_nonce(
        sender.secret_key(),
        &signer.public_key(),
        "test-grant-vault-key",
        Nonce::V2([3; 32]),
    )?;
    let wrapper = json!({"sender": sender.public_key().to_hex(), "ciphertext": ciphertext});
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let origin = format!("http://{}", listener.local_addr()?);
    let requests = Arc::new(Mutex::new(Vec::new()));
    let received = requests.clone();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stopped = stop.clone();
    let handle = thread::spawn(move || {
        while !stopped.load(std::sync::atomic::Ordering::Relaxed) {
            let stream = match listener.accept() {
                Ok((stream, _)) => stream,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(1));
                    continue;
                }
                Err(error) => panic!("{error}"),
            };
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let (mut reader, request, body) = read_request(stream);
            received
                .lock()
                .unwrap()
                .push((request.clone(), body.clone(), Instant::now()));
            let (status, response) = if request.contains("/wrapper ") {
                (200, wrapper.clone())
            } else {
                answer(&request, &body)
            };
            let text = response.to_string();
            let _ = write!(
                reader.get_mut(),
                "HTTP/1.1 {status} Result\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    Ok(LiveStudio {
        origin,
        requests,
        stop,
        handle: Some(handle),
    })
}

fn shows() -> Value {
    json!([{"grant_id":5,"item_guid":"g"}])
}

fn live_config(path: &Path, origin: &str, endpoint: &str) -> Result<()> {
    let watch = path.parent().unwrap().join("watch");
    fs::create_dir_all(&watch)?;
    let token = path.parent().unwrap().join("token");
    musicindex_live_publisher::write_token_file(&token, "test-token")?;
    fs::write(
        path,
        format!(
            "watch_dir = '{}'\nendpoint = '{endpoint}'\nshow_log = false\n[studio]\norigin = '{origin}'\n[[target]]\nname = 'main'\nevent_id = 'a b/c'\ntoken_file = '{}'\nstudio_live_item_guid = 'g'\n",
            watch.display(),
            token.display()
        ),
    )?;
    Ok(())
}

fn status(dir: &Path, path: &Path) -> Value {
    let text = fs::read_to_string(dir.join("studio.json")).unwrap();
    let key = fs::read_to_string(key_path(path)).unwrap();
    assert!(!text.contains(key.trim()));
    assert!(!text.contains("Authorization"));
    assert!(!text.contains("test-grant-vault-key"));
    assert!(!text.contains("Nostr "));
    serde_json::from_str(&text).unwrap()
}

#[test]
fn studio_live_value_uris_encode_path_and_query() -> Result<()> {
    let (socket, musicindex) = live_value_uris("https://api.musicindex.org/x", "a b/c")?;
    assert_eq!(socket, "https://api.musicindex.org/event?event_id=a+b%2Fc");
    assert_eq!(
        musicindex,
        "https://api.musicindex.org/v1/liveitems/a%20b%2Fc"
    );
    Ok(())
}

#[test]
fn studio_start_writes_values_before_live_and_end_removes_each_protocol() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let server = live_stub(&path, |req, _| {
        (
            200,
            if req.contains("/shows ") {
                shows()
            } else {
                json!({})
            },
        )
    })?;
    live_config(&path, &server.origin, "https://api.musicindex.org/x")?;
    run_target(&path, temp.path(), "main", fast_policy(), false)?;
    assert_eq!(
        status(temp.path(), &path)["targets"]["main"]["state"],
        "live"
    );
    {
        let requests = server.requests.lock().unwrap();
        let writes: Vec<_> = requests
            .iter()
            .filter(|(req, _, _)| !req.starts_with("GET"))
            .collect();
        assert_eq!(writes.len(), 3);
        assert!(writes[0].0.starts_with("PUT "));
        assert_eq!(writes[0].1["protocol"], "socket.io");
        assert_eq!(
            writes[0].1["uri"],
            "https://api.musicindex.org/event?event_id=a+b%2Fc"
        );
        assert_eq!(writes[1].1["protocol"], "musicindex");
        assert_eq!(
            writes[1].1["uri"],
            "https://api.musicindex.org/v1/liveitems/a%20b%2Fc"
        );
        assert!(writes[2].0.starts_with("POST /app/v1/shows/5/status "));
        assert_eq!(writes[2].1["status"], "live");
    }
    let output = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
        .args(["studio", "end", "--config"])
        .arg(&path)
        .arg("--state-dir")
        .arg(temp.path())
        .args(["--target", "main", "--json"])
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout)?,
        json!({"ok":true,"state":"ended"})
    );
    assert_eq!(
        status(temp.path(), &path)["targets"]["main"]["state"],
        "ended"
    );
    let requests = server.requests.lock().unwrap();
    let writes: Vec<_> = requests
        .iter()
        .filter(|(req, _, _)| !req.starts_with("GET"))
        .collect();
    assert_eq!(writes.len(), 6);
    // Studio ends the grant at `ended`, so the values go first.
    for (index, protocol) in [(3, "socket.io"), (4, "musicindex")] {
        assert!(writes[index].0.starts_with("DELETE "));
        assert_eq!(writes[index].1["protocol"], protocol);
    }
    assert!(writes[5].0.starts_with("POST /app/v1/shows/5/status "));
    assert_eq!(writes[5].1["status"], "ended");
    Ok(())
}

#[test]
fn studio_404_stops_after_one_request() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let server = live_stub(&path, |_, _| (404, json!({"error":{"code":"not_granted"}})))?;
    live_config(&path, &server.origin, "https://relay.example")?;
    assert!(run_target(&path, temp.path(), "main", fast_policy(), false).is_err());
    let state = status(temp.path(), &path);
    assert_eq!(state["targets"]["main"]["state"], "stopped");
    assert_eq!(state["targets"]["main"]["code"], "not_granted");
    assert_eq!(server.requests.lock().unwrap().len(), 1);
    Ok(())
}

#[test]
fn studio_503_retries_with_backoff_until_failed() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let server = live_stub(&path, |_, _| (503, json!({"error":{"code":"unavailable"}})))?;
    live_config(&path, &server.origin, "https://relay.example")?;
    assert!(run_target(&path, temp.path(), "main", fast_policy(), false).is_err());
    assert_eq!(
        status(temp.path(), &path)["targets"]["main"]["state"],
        "failed"
    );
    let requests = server.requests.lock().unwrap();
    assert!(requests.len() >= 3);
    assert!(requests[2].2.duration_since(requests[1].2) >= Duration::from_millis(10));
    Ok(())
}

#[test]
fn studio_draft_wait_exceeds_network_limit_and_retries_only_failed_step() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let observed = temp.path().to_owned();
    let mut count = 0;
    let server = live_stub(&path, move |req, _| {
        if req.contains("/shows ") {
            return (200, shows());
        }
        count += 1;
        if count == 2 || count == 3 {
            if count == 3 {
                let state: Value =
                    serde_json::from_slice(&fs::read(observed.join("studio.json")).unwrap())
                        .unwrap();
                assert_eq!(state["targets"]["main"]["state"], "waiting");
                assert_eq!(state["targets"]["main"]["code"], "draft_open");
                assert_eq!(
                    state["targets"]["main"]["message"],
                    "Write or discard the draft of this feed in Studio"
                );
            }
            (409, json!({"error":{"code":"draft_open"}}))
        } else {
            (200, json!({}))
        }
    })?;
    live_config(&path, &server.origin, "https://relay.example")?;
    run_target(&path, temp.path(), "main", fast_policy(), false)?;
    assert_eq!(
        status(temp.path(), &path)["targets"]["main"]["state"],
        "live"
    );
    let requests = server.requests.lock().unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|(_, b, _)| b["protocol"] == "socket.io")
            .count(),
        1
    );
    assert_eq!(
        requests
            .iter()
            .filter(|(_, b, _)| b["protocol"] == "musicindex")
            .count(),
        3
    );
    Ok(())
}

#[test]
fn studio_ended_guid_suppresses_start_and_new_guid_starts() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let server = live_stub(&path, |req, _| {
        (
            200,
            if req.contains("/shows ") {
                shows()
            } else {
                json!({})
            },
        )
    })?;
    live_config(&path, &server.origin, "https://relay.example")?;
    run_target(&path, temp.path(), "main", fast_policy(), true)?;
    let count = server.requests.lock().unwrap().len();
    run_target(&path, temp.path(), "main", fast_policy(), false)?;
    assert_eq!(server.requests.lock().unwrap().len(), count);
    let mut state = status(temp.path(), &path);
    state["targets"]["main"]["item_guid"] = json!("old");
    state["targets"]["other"] = json!({"item_guid":"other", "state":"live", "code":null,"message":null,"updated_at":"unchanged"});
    fs::write(temp.path().join("studio.json"), state.to_string())?;
    run_target(&path, temp.path(), "main", fast_policy(), false)?;
    let state = status(temp.path(), &path);
    assert_eq!(state["targets"]["main"]["state"], "live");
    assert_eq!(state["targets"]["other"]["updated_at"], "unchanged");
    Ok(())
}

#[test]
fn studio_no_grant_reads_shows_again() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let observed = temp.path().to_owned();
    let mut count = 0;
    let server = live_stub(&path, move |req, _| {
        if req.contains("/shows ") {
            count += 1;
            if count == 1 {
                return (200, json!([]));
            }
            let state: Value =
                serde_json::from_slice(&fs::read(observed.join("studio.json")).unwrap()).unwrap();
            assert_eq!(state["targets"]["main"]["state"], "no_grant");
            return (200, shows());
        }
        (200, json!({}))
    })?;
    live_config(&path, &server.origin, "https://relay.example")?;
    run_target(&path, temp.path(), "main", fast_policy(), false)?;
    assert_eq!(
        status(temp.path(), &path)["targets"]["main"]["state"],
        "live"
    );
    Ok(())
}

#[test]
fn studio_table_requires_state_dir_before_relay_start() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    live_config(&path, "http://127.0.0.1:9", "http://127.0.0.1:9")?;
    let output = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
        .arg("--config")
        .arg(&path)
        .output()?;
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--state-dir"));
    Ok(())
}

#[test]
fn studio_end_no_grant_reports_error_and_does_not_wait() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let server = live_stub(&path, |_, _| (200, json!([])))?;
    live_config(&path, &server.origin, "https://relay.example")?;
    let output = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
        .args(["studio", "end", "--config"])
        .arg(&path)
        .arg("--state-dir")
        .arg(temp.path())
        .args(["--target", "main", "--json"])
        .output()?;
    assert!(!output.status.success());
    let body: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(body["ok"], false);
    assert_eq!(body["code"], "no_grant");
    assert_eq!(body["state"], "no_grant");
    assert_eq!(server.requests.lock().unwrap().len(), 1);
    status(temp.path(), &path);
    Ok(())
}

#[test]
fn studio_missing_pairing_does_not_create_a_key_or_send_requests() -> Result<()> {
    for no_table in [false, true] {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("config.toml");
        live_config(&path, "http://127.0.0.1:9", "https://relay.example")?;
        if no_table {
            let text =
                fs::read_to_string(&path)?.replace("[studio]\norigin = 'http://127.0.0.1:9'\n", "");
            fs::write(&path, text)?;
        }
        run_target(&path, temp.path(), "main", fast_policy(), false)?;
        assert!(!key_path(&path).exists());
        let state: Value = serde_json::from_slice(&fs::read(temp.path().join("studio.json"))?)?;
        assert_eq!(state["targets"]["main"]["state"], "not_paired");
    }
    Ok(())
}

#[test]
fn studio_end_cancels_a_start_wait_without_overwriting_ended() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let server = live_stub(&path, |req, _| {
        if req.contains("/shows ") {
            (200, shows())
        } else {
            (409, json!({"error":{"code":"draft_open"}}))
        }
    })?;
    live_config(&path, &server.origin, "https://relay.example")?;
    let worker_path = path.clone();
    let dir = temp.path().to_owned();
    let worker =
        thread::spawn(move || run_target(&worker_path, &dir, "main", fast_policy(), false));
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let state = fs::read(temp.path().join("studio.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        if state
            .as_ref()
            .is_some_and(|state| state["targets"]["main"]["state"] == "waiting")
        {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(1));
    }
    // Hold the same lock as the end command while changing its target record.
    let lock = fs::OpenOptions::new()
        .write(true)
        .open(temp.path().join("studio.json.lock"))?;
    lock.lock()?;
    let mut state = status(temp.path(), &path);
    state["targets"]["main"]["state"] = json!("ended");
    let temporary = temp.path().join("ended.tmp");
    fs::write(&temporary, state.to_string())?;
    fs::rename(temporary, temp.path().join("studio.json"))?;
    drop(lock);
    worker.join().unwrap()?;
    assert_eq!(
        status(temp.path(), &path)["targets"]["main"]["state"],
        "ended"
    );
    Ok(())
}

#[test]
fn studio_slow_answers_do_not_delay_the_first_relay_payload_or_shutdown() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let studio = live_stub(&path, |_, _| {
        thread::sleep(Duration::from_secs(10));
        (200, shows())
    })?;
    let (sent, received) = mpsc::channel();
    let relay = live_stub(&path, move |req, body| {
        if req.starts_with("POST ") {
            sent.send((Instant::now(), body.clone())).unwrap();
            (200, json!({"ok":true,"seq":1}))
        } else {
            (200, json!({}))
        }
    })?;
    live_config(&path, &studio.origin, &relay.origin)?;
    let started = Instant::now();
    let mut child = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
        .arg("--config")
        .arg(&path)
        .arg("--state-dir")
        .arg(temp.path())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let result = received.recv_timeout(Duration::from_secs(3));
    let studio_deadline = Instant::now() + Duration::from_secs(2);
    while studio.requests.lock().unwrap().is_empty() && Instant::now() < studio_deadline {
        thread::sleep(Duration::from_millis(1));
    }
    child.kill()?;
    child.wait()?;
    let (at, body) = result?;
    assert!(at.duration_since(started) < Duration::from_secs(3));
    assert!(body["blockGuid"].is_string(), "{body}");
    assert!(!studio.requests.lock().unwrap().is_empty());
    Ok(())
}

#[test]
fn studio_end_argument_errors_include_json_state() -> Result<()> {
    let output = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
        .args(["studio", "end", "--json"])
        .output()?;
    assert!(!output.status.success());
    let body: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(body["ok"], false);
    assert_eq!(body["state"], Value::Null);
    assert_eq!(body["code"], "usage");
    assert!(body["error"].is_string());
    Ok(())
}

fn studio_end_json(path: &Path, dir: &Path) -> Result<(bool, Value)> {
    let output = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
        .args(["studio", "end", "--config"])
        .arg(path)
        .arg("--state-dir")
        .arg(dir)
        .args(["--target", "main", "--json"])
        .output()?;
    Ok((
        output.status.success(),
        serde_json::from_slice(&output.stdout)?,
    ))
}

#[test]
fn studio_start_does_not_send_live_again_for_a_live_show() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let server = live_stub(&path, |req, _| {
        if req.contains("/shows ") {
            (200, json!([{"grant_id":5,"item_guid":"g","status":"live"}]))
        } else if req.contains("/status ") {
            (409, json!({"error":{"code":"bad_status"}}))
        } else {
            (200, json!({}))
        }
    })?;
    live_config(&path, &server.origin, "https://relay.example")?;
    run_target(&path, temp.path(), "main", fast_policy(), false)?;
    assert_eq!(
        status(temp.path(), &path)["targets"]["main"]["state"],
        "live"
    );
    let requests = server.requests.lock().unwrap();
    assert!(!requests.iter().any(|(req, _, _)| req.contains("/status ")));
    assert_eq!(
        requests
            .iter()
            .filter(|(req, _, _)| req.starts_with("PUT "))
            .count(),
        2
    );
    Ok(())
}

#[test]
fn studio_end_after_ended_sends_nothing_and_succeeds() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let server = live_stub(&path, |req, _| {
        (
            200,
            if req.contains("/shows ") {
                shows()
            } else {
                json!({})
            },
        )
    })?;
    live_config(&path, &server.origin, "https://relay.example")?;
    let (ok, body) = studio_end_json(&path, temp.path())?;
    assert!(ok);
    assert_eq!(body, json!({"ok":true,"state":"ended"}));
    let count = server.requests.lock().unwrap().len();
    let (ok, body) = studio_end_json(&path, temp.path())?;
    assert!(ok);
    assert_eq!(body, json!({"ok":true,"state":"ended"}));
    assert_eq!(server.requests.lock().unwrap().len(), count);
    Ok(())
}

#[test]
fn studio_stream_not_live_is_a_wait_with_no_time_limit() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let observed = temp.path().to_owned();
    let mut refusals = 0;
    let server = live_stub(&path, move |req, _| {
        if req.contains("/shows ") {
            return (200, shows());
        }
        if req.contains("/status ") && refusals < 3 {
            refusals += 1;
            if refusals == 3 {
                let state: Value =
                    serde_json::from_slice(&fs::read(observed.join("studio.json")).unwrap())
                        .unwrap();
                assert_eq!(state["targets"]["main"]["state"], "waiting");
                assert_eq!(state["targets"]["main"]["code"], "stream_not_live");
                assert_eq!(
                    state["targets"]["main"]["message"],
                    "Start the stream of this show"
                );
            }
            return (409, json!({"error":{"code":"stream_not_live"}}));
        }
        (200, json!({}))
    })?;
    live_config(&path, &server.origin, "https://relay.example")?;
    // Three waits of 35 ms pass the 45 ms limit of a network error.
    run_target(&path, temp.path(), "main", fast_policy(), false)?;
    assert_eq!(
        status(temp.path(), &path)["targets"]["main"]["state"],
        "live"
    );
    Ok(())
}

#[test]
fn studio_end_gives_a_code_for_each_local_failure() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    live_config(&path, "http://127.0.0.1:9", "https://relay.example")?;
    let (ok, body) = studio_end_json(&path, temp.path())?;
    assert!(!ok);
    assert_eq!(body["code"], "not_paired");
    assert_eq!(body["state"], "not_paired");
    let text = fs::read_to_string(&path)?.replace("studio_live_item_guid = 'g'\n", "");
    fs::write(&path, text)?;
    let (ok, body) = studio_end_json(&path, temp.path())?;
    assert!(!ok);
    assert_eq!(body["code"], "no_live_item_guid");
    Ok(())
}

#[test]
fn studio_dry_run_starts_no_worker() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    let server = live_stub(&path, |_, _| (200, shows()))?;
    live_config(&path, &server.origin, "https://relay.example")?;
    let mut child = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"))
        .arg("--config")
        .arg(&path)
        .arg("--state-dir")
        .arg(temp.path())
        .arg("--dry-run")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let stderr = child.stderr.take().unwrap();
    let (sent, received) = mpsc::channel();
    let logger = thread::spawn(move || {
        for line in BufReader::new(stderr).lines() {
            let Ok(line) = line else {
                break;
            };
            if line.contains("probed producer lock at startup") {
                let _ = sent.send(());
                break;
            }
        }
    });
    let ready = received.recv_timeout(Duration::from_secs(3));
    child.kill()?;
    child.wait()?;
    logger.join().unwrap();
    ready?;
    assert!(server.requests.lock().unwrap().is_empty());
    assert!(!temp.path().join("studio.json").exists());
    Ok(())
}

#[test]
fn studio_connect_gives_a_code_for_each_input_failure() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("config.toml");
    config(&path)?;
    for (flag, code) in [
        (None, "clipboard_unavailable"),
        (Some("--prompt"), "no_terminal"),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_musicindex-live-publisher"));
        command
            .args(["studio", "connect", "--config"])
            .arg(&path)
            .arg("--json")
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .stdin(std::process::Stdio::null());
        if let Some(flag) = flag {
            command.arg(flag);
        }
        let output = command.output()?;
        assert!(!output.status.success());
        let body: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(body["ok"], false);
        assert_eq!(body["code"], code);
    }
    Ok(())
}
