use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use musicindex_live_publisher::{
    ArtworkImage, DisplayState, ImageMime, LiveValue, LiveValueDestination, LiveValueModel,
    LiveValuePayload, ProducerState, PublishOutcome, PublisherConfig, PublisherTarget, RelayClient,
    RelayPublisher, RelayTarget, ShowLog, dead_payload, write_token_file,
};
use serde_json::{Value, json};
use tempfile::TempDir;

#[derive(Debug, Clone)]
struct StubResponse {
    status: u16,
    body: String,
}

#[derive(Debug, Clone)]
struct StubRequest {
    method: String,
    path: String,
    authorization: Option<String>,
    listener_delay_secs: Option<String>,
    body: Value,
}

#[derive(Debug)]
struct StubServer {
    endpoint: String,
    requests: Arc<Mutex<Vec<StubRequest>>>,
    received: mpsc::Receiver<()>,
}

impl StubServer {
    fn start(responses: Vec<StubResponse>) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let endpoint = format!("http://{}", listener.local_addr()?);
        let responses = Arc::new(Mutex::new(VecDeque::from(responses)));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (sender, received) = mpsc::channel();

        thread::spawn({
            let responses = responses.clone();
            let requests = requests.clone();
            move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else {
                        break;
                    };
                    if handle_connection(stream, &responses, &requests).is_ok() {
                        let _ignored = sender.send(());
                    }
                }
            }
        });

        Ok(Self {
            endpoint,
            requests,
            received,
        })
    }

    fn wait_for_requests(&self, count: usize) -> Result<()> {
        for _ in 0..count {
            self.received.recv_timeout(Duration::from_secs(2))?;
        }
        Ok(())
    }

    fn requests(&self) -> Result<Vec<StubRequest>> {
        self.requests
            .lock()
            .map(|requests| requests.clone())
            .map_err(|_| anyhow!("request mutex poisoned"))
    }

    /// Asserts that no further request arrives within `duration`.
    ///
    /// Used to show a worker stopped its keepalive: with no timer armed,
    /// the worker blocks on its command channel and never sends a request
    /// again, so this never flakes on a slow machine.
    fn expect_no_request_within(&self, duration: Duration) -> Result<()> {
        match self.received.recv_timeout(duration) {
            Ok(()) => Err(anyhow!("unexpected relay request arrived")),
            Err(mpsc::RecvTimeoutError::Timeout | mpsc::RecvTimeoutError::Disconnected) => Ok(()),
        }
    }
}

fn handle_connection(
    stream: TcpStream,
    responses: &Arc<Mutex<VecDeque<StubResponse>>>,
    requests: &Arc<Mutex<Vec<StubRequest>>>,
) -> Result<()> {
    let mut reader = BufReader::new(stream);
    let mut first_line = String::new();
    reader.read_line(&mut first_line)?;
    let path = first_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| anyhow!("request line missing path"))?
        .to_owned();
    let method = first_line
        .split_whitespace()
        .next()
        .ok_or_else(|| anyhow!("request line missing method"))?
        .to_owned();

    let mut content_length = 0_usize;
    let mut authorization = None;
    let mut listener_delay_secs = None;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.parse()?;
            }
            if name.eq_ignore_ascii_case("authorization") {
                authorization = Some(value.to_owned());
            }
            if name.eq_ignore_ascii_case("listener-delay-secs") {
                listener_delay_secs = Some(value.to_owned());
            }
        }
    }

    let mut body = vec![0_u8; content_length];
    reader.read_exact(&mut body)?;
    // An artwork upload body is raw image bytes, not JSON. Fall back to
    // `Value::Null` for it, the same as for an empty body.
    let body = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).unwrap_or(Value::Null)
    };
    requests
        .lock()
        .map_err(|_| anyhow!("request mutex poisoned"))?
        .push(StubRequest {
            method,
            path,
            authorization,
            listener_delay_secs,
            body,
        });

    let response = responses
        .lock()
        .map_err(|_| anyhow!("response mutex poisoned"))?
        .pop_front()
        .ok_or_else(|| anyhow!("stub response queue exhausted"))?;
    let reason = if response.status == 200 {
        "OK"
    } else {
        "Error"
    };
    let raw = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        response.status,
        reason,
        response.body.len(),
        response.body
    );
    reader.get_mut().write_all(raw.as_bytes())?;
    Ok(())
}

fn response(status: u16) -> StubResponse {
    StubResponse {
        status,
        body: json!({"error": status}).to_string(),
    }
}

fn accepted(seq: u64) -> StubResponse {
    StubResponse {
        status: 200,
        body: json!({"event_id": "event-guid", "accepted": true, "seq": seq}).to_string(),
    }
}

fn accepted_with_interval(seq: u64, keepalive_interval_secs: u64) -> StubResponse {
    StubResponse {
        status: 200,
        body: json!({
            "event_id": "event-guid",
            "accepted": true,
            "seq": seq,
            "lease_secs": 90,
            "keepalive_interval_secs": keepalive_interval_secs,
        })
        .to_string(),
    }
}

fn keepalive_renewed(keepalive_interval_secs: u64) -> StubResponse {
    StubResponse {
        status: 200,
        body: json!({
            "event_id": "event-guid",
            "lease_expires_at": "2026-09-27T18:00:00Z",
            "keepalive_interval_secs": keepalive_interval_secs,
        })
        .to_string(),
    }
}

fn metadata(payload: Value) -> StubResponse {
    StubResponse {
        status: 200,
        body: json!({
            "event_id": "event-guid",
            "seq": 1,
            "updated_at": "2026-11-21T00:00:00Z",
            "renewed_at": "2026-11-21T00:00:00Z",
            "lease_expires_at": "2026-11-21T00:01:30Z",
            "metadata": payload,
        })
        .to_string(),
    }
}

fn relay_payload(payload: &LiveValuePayload) -> Result<Value> {
    Ok(serde_json::to_value(payload)?)
}

fn target(endpoint: &str) -> RelayTarget {
    target_with_delay(endpoint, 0)
}

fn target_with_delay(endpoint: &str, listener_delay_secs: u64) -> RelayTarget {
    RelayTarget {
        name: "default".to_owned(),
        endpoint: endpoint.to_owned(),
        event_id: "event-guid".to_owned(),
        token: "secret-token".to_owned(),
        dead_block: musicindex_live_publisher::DeadBlockSettings::default(),
        listener_delay_secs,
    }
}

fn payload(title: &str) -> LiveValuePayload {
    LiveValuePayload {
        title: title.to_owned(),
        image: None,
        description: String::new(),
        kind: "music".to_owned(),
        start_time: 0,
        duration: Some(187.326),
        event_guid: "event-guid".to_owned(),
        block_guid: format!("block-{title}"),
        feed_guid: None,
        item_guid: None,
        line: Some(vec![title.to_owned(), "Alice".to_owned()]),
        author: Some("Alice".to_owned()),
        podcast_name: None,
        value: LiveValue {
            model: LiveValueModel {
                kind: "lightning".to_owned(),
                method: "keysend".to_owned(),
                suggested: None,
            },
            destinations: vec![LiveValueDestination {
                kind: Some("node".to_owned()),
                name: Some("Alice".to_owned()),
                address: Some("03alice".to_owned()),
                split: Some("100".to_owned()),
                custom_key: None,
                custom_value: None,
                fee: None,
            }],
        },
        play_id: None,
        log: None,
    }
}

fn config(endpoint: &str) -> PublisherConfig {
    PublisherConfig {
        watch_dir: Path::new("/tmp").to_path_buf(),
        endpoint: endpoint.to_owned(),
        targets: vec![publisher_target_with_stream_delay(Duration::ZERO)],
        show_log_retention_days: 365,
        show_log: true,
    }
}

fn publisher_target_with_stream_delay(stream_delay: Duration) -> PublisherTarget {
    PublisherTarget {
        name: "default".to_owned(),
        event_id: "event-guid".to_owned(),
        token_file: Path::new("/tmp/default.token").to_path_buf(),
        token: "secret-token".to_owned(),
        stream_delay,
        listener_delay_secs: u64::try_from(stream_delay.as_millis().saturating_add(500) / 1000)
            .unwrap_or(u64::MAX),
        dead_block: musicindex_live_publisher::DeadBlockSettings::default(),
        display_dir: None,
    }
}

#[test]
fn relay_publish_success_posts_direct_payload_and_returns_seq() -> Result<()> {
    let server = StubServer::start(vec![accepted(7)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;

    let outcome = client.publish(&target(&server.endpoint), &payload("First"))?;

    assert_eq!(
        outcome,
        PublishOutcome::Accepted {
            seq: 7,
            keepalive_interval_secs: None,
        }
    );
    server.wait_for_requests(1)?;
    let requests = server.requests()?;
    assert_eq!(requests[0].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(
        requests[0].authorization.as_deref(),
        Some("Bearer secret-token")
    );
    assert_eq!(requests[0].body["title"], "First");
    assert!(requests[0].body.get("metadata").is_none());
    Ok(())
}

#[test]
fn relay_target_debug_redacts_token() {
    let rendered = format!("{:?}", target("https://relay.example.test"));

    assert!(rendered.contains("<redacted>"));
    assert!(!rendered.contains("secret-token"));
}

#[test]
fn relay_status_codes_map_to_documented_outcomes() -> Result<()> {
    for status in [401_u16, 403, 404] {
        let server = StubServer::start(vec![response(status)])?;
        let client = RelayClient::new(Duration::from_secs(1))?;
        let outcome = client.publish(&target(&server.endpoint), &payload("Fatal"))?;
        assert!(matches!(outcome, PublishOutcome::Fatal { .. }));
    }

    let server = StubServer::start(vec![response(413)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;
    assert!(matches!(
        client.publish(&target(&server.endpoint), &payload("Large"))?,
        PublishOutcome::Dropped { .. }
    ));

    for status in [429_u16, 500] {
        let server = StubServer::start(vec![response(status)])?;
        let client = RelayClient::new(Duration::from_secs(1))?;
        let outcome = client.publish(&target(&server.endpoint), &payload("Retry"))?;
        assert!(matches!(outcome, PublishOutcome::Retryable { .. }));
    }
    Ok(())
}

#[test]
fn relay_network_error_is_retryable() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let endpoint = format!("http://{}", listener.local_addr()?);
    drop(listener);
    let client = RelayClient::new(Duration::from_millis(200))?;

    let outcome = client.publish(&target(&endpoint), &payload("Network"))?;

    assert!(matches!(outcome, PublishOutcome::Retryable { .. }));
    Ok(())
}

#[test]
fn relay_rejects_exact_wrapped_payload_shape_before_sending() -> Result<()> {
    let server = StubServer::start(vec![accepted(1)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;
    let wrapped = json!({"event_id": "event-guid", "metadata": {}});

    let error = client.publish_value(&target(&server.endpoint), &wrapped);

    assert!(error.is_err());
    assert!(server.requests()?.is_empty());
    Ok(())
}

#[test]
fn relay_worker_retries_429_and_new_payload_supersedes_pending_retry() -> Result<()> {
    let server = StubServer::start(vec![response(429), accepted(2)])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(200),
        Duration::from_secs(1),
    )?;

    publisher.publish(payload("Old"))?;
    server.wait_for_requests(1)?;
    publisher.publish(payload("New"))?;
    server.wait_for_requests(1)?;

    let requests = server.requests()?;
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].body["title"], "Old");
    assert_eq!(requests[1].body["title"], "New");
    Ok(())
}

#[test]
fn relay_worker_retries_429_until_payload_is_accepted() -> Result<()> {
    let server = StubServer::start(vec![response(429), accepted(2)])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(5),
        Duration::from_millis(20),
    )?;

    publisher.publish(payload("Retry Same"))?;
    server.wait_for_requests(2)?;

    let requests = server.requests()?;
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].body["title"], "Retry Same");
    assert_eq!(requests[1].body["title"], "Retry Same");
    Ok(())
}

#[test]
fn provision_writes_token_file_with_private_permissions() -> Result<()> {
    let body = json!({
        "event_id": "created-event",
        "broadcaster_token": "created-secret",
        "metadata_url": "/v1/liveitems/created-event/metadata",
        "remote_value_url": "/v1/liveitems/created-event/remoteValue",
        "events_url": "/v1/liveitems/created-event/events",
        "socket_io_url": "/event?event_id=created-event"
    });
    let server = StubServer::start(vec![StubResponse {
        status: 200,
        body: body.to_string(),
    }])?;
    let temp = TempDir::new()?;
    let token_file = temp.path().join("default.token");
    let client = RelayClient::new(Duration::from_secs(1))?;

    let item = client.provision(&server.endpoint)?;
    write_token_file(&token_file, &item.broadcaster_token)?;

    assert_eq!(item.event_id, "created-event");
    assert_eq!(fs::read_to_string(&token_file)?, "created-secret\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&token_file)?.permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    Ok(())
}

#[test]
#[ignore = "requires a running local musicindex-live-relay; set LOCAL_RELAY_ENDPOINT"]
fn relay_integration_round_trips_remote_value_against_local_relay() -> Result<()> {
    let endpoint = std::env::var("LOCAL_RELAY_ENDPOINT")
        .map_err(|_| anyhow!("LOCAL_RELAY_ENDPOINT must point at a local relay"))?;
    if endpoint.contains("api.musicindex.org") {
        return Err(anyhow!(
            "refusing to run integration test against api.musicindex.org"
        ));
    }

    let client = RelayClient::new(Duration::from_secs(2))?;
    let item = client.provision(&endpoint)?;
    let relay_target = RelayTarget {
        name: "default".to_owned(),
        endpoint: endpoint.clone(),
        event_id: item.event_id,
        token: item.broadcaster_token,
        dead_block: musicindex_live_publisher::DeadBlockSettings::default(),
        listener_delay_secs: 0,
    };
    let sent = payload("Integration");
    let sent_value = serde_json::to_value(&sent)?;

    assert!(matches!(
        client.publish(&relay_target, &sent)?,
        PublishOutcome::Accepted { .. }
    ));

    let remote_value: Value = reqwest::blocking::get(format!(
        "{}/v1/liveitems/{}/remoteValue",
        endpoint.trim_end_matches('/'),
        relay_target.event_id
    ))?
    .json()?;
    assert_eq!(remote_value, sent_value);
    Ok(())
}

#[test]
fn relay_worker_stops_after_fatal_so_the_process_cannot_publish_silently() -> Result<()> {
    // 401 is fatal: the token is bad and no amount of retrying fixes it.
    let server = StubServer::start(vec![response(401)])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(5),
        Duration::from_millis(20),
    )?;

    publisher.publish(payload("Fatal"))?;

    // The worker must stop, which closes its channel. The next publish then
    // fails instead of being accepted into a queue nobody drains.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut last = Ok(());
    while Instant::now() < deadline {
        last = publisher.publish(payload("After Fatal"));
        if last.is_err() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    let error = last.expect_err("publishing after a fatal outcome must fail");
    assert!(
        error.to_string().contains("stopped"),
        "unexpected error: {error}"
    );
    Ok(())
}

#[test]
fn relay_worker_survives_a_dropped_payload() -> Result<()> {
    // The relay drops this dead block, but the worker still accepts later work.
    let server = StubServer::start(vec![response(413), accepted(1)])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(5),
        Duration::from_millis(20),
    )?;

    publisher.publish(dead_payload(
        "event-guid",
        "dead-block",
        &musicindex_live_publisher::DeadBlockSettings::default(),
    ))?;
    server.wait_for_requests(1)?;
    publisher.publish(payload("Next Track"))?;
    server.wait_for_requests(1)?;

    let requests = server.requests()?;
    assert_eq!(
        requests.len(),
        2,
        "worker should still accept work after 413"
    );
    assert_eq!(requests[1].body["title"], "Next Track");
    Ok(())
}

#[test]
fn relay_dropped_new_track_publishes_the_dead_block() -> Result<()> {
    let server = StubServer::start(vec![accepted(1), response(413), accepted(2)])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(5),
        Duration::from_millis(20),
    )?;
    let mut first = payload("First");
    first.value.destinations[0].address = Some("03first".to_owned());
    let mut dropped = payload("Dropped");
    dropped.value.destinations[0].address = Some("03dropped".to_owned());

    publisher.publish(first)?;
    server.wait_for_requests(1)?;
    publisher.publish(dropped)?;
    server.wait_for_requests(1)?;
    server.wait_for_requests(1)?;

    let requests = server.requests()?;
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[2].body["title"], "No V4V track playing");
    assert_eq!(requests[2].body["eventGuid"], "event-guid");
    assert_ne!(requests[2].body["blockGuid"], requests[0].body["blockGuid"]);
    assert_ne!(requests[2].body["blockGuid"], requests[1].body["blockGuid"]);
    assert_eq!(
        requests[2].body["value"]["destinations"][0]["address"],
        "no-v4v-track@example.invalid"
    );
    Ok(())
}

#[test]
fn relay_keepalive_409_republishes_the_dead_block_after_a_dropped_track() -> Result<()> {
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        response(413),
        accepted_with_interval(2, 1),
        response(409),
        accepted_with_interval(3, 1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(100),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);
    let mut first = payload("First");
    first.value.destinations[0].address = Some("03first".to_owned());
    let mut dropped = payload("Dropped");
    dropped.value.destinations[0].address = Some("03dropped".to_owned());

    publisher.publish(first)?;
    server.wait_for_requests(1)?;
    publisher.publish(dropped)?;
    server.wait_for_requests(1)?;
    server.wait_for_requests(3)?;

    let requests = server.requests()?;
    assert_eq!(requests[3].path, "/v1/liveitems/event-guid/keepalive");
    assert_eq!(requests[4].body["title"], "No V4V track playing");
    Ok(())
}

#[test]
fn relay_dropped_dead_block_stops_keepalive_until_a_publish_succeeds() -> Result<()> {
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        response(413),
        response(413),
        accepted_with_interval(2, 1),
        metadata(relay_payload(&payload("Next"))?),
        keepalive_renewed(1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(50),
        Duration::from_millis(100),
    )?;
    publisher.set_producer(ProducerState::Running);
    publisher.publish(payload("First"))?;
    server.wait_for_requests(1)?;
    let mut dropped = payload("Dropped");
    dropped.value.destinations[0].address = Some("03dropped".to_owned());
    publisher.publish(dropped)?;
    server.wait_for_requests(2)?;

    server.expect_no_request_within(Duration::from_millis(2200))?;
    publisher.publish(payload("Next"))?;
    server.wait_for_requests(3)?;
    let requests = server.requests()?;
    assert_eq!(requests.len(), 6);
    assert_eq!(requests[3].body["title"], "Next");
    assert_eq!(requests[5].path, "/v1/liveitems/event-guid/keepalive");
    Ok(())
}

#[test]
fn relay_dropped_dead_block_of_the_watcher_stops_the_keepalive_of_a_track() -> Result<()> {
    let server = StubServer::start(vec![accepted_with_interval(1, 1), response(413)])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(50),
        Duration::from_millis(100),
    )?;
    publisher.set_producer(ProducerState::Running);
    publisher.publish(payload("First"))?;
    server.wait_for_requests(1)?;
    publisher.publish(dead_payload(
        "event-guid",
        "dead-block",
        &musicindex_live_publisher::DeadBlockSettings::default(),
    ))?;
    server.wait_for_requests(1)?;

    // A keepalive would renew "First" on the relay.
    server.expect_no_request_within(Duration::from_millis(2500))?;
    assert_eq!(server.requests()?.len(), 2);
    Ok(())
}

#[test]
fn relay_newer_track_in_the_retry_of_the_dead_block_also_gets_the_dead_block() -> Result<()> {
    let server = StubServer::start(vec![
        accepted(1),
        response(413),
        response(503),
        response(413),
        accepted(2),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(500),
        Duration::from_secs(1),
    )?;
    publisher.publish(payload("First"))?;
    server.wait_for_requests(1)?;
    let mut dropped = payload("Dropped");
    dropped.value.destinations[0].address = Some("03dropped".to_owned());
    publisher.publish(dropped)?;
    // The dropped block, then the dead block that gets 503.
    server.wait_for_requests(2)?;
    let mut newer = payload("Newer");
    newer.value.destinations[0].address = Some("03newer".to_owned());
    publisher.publish(newer)?;
    // The newer block that gets 413, then the dead block in its place.
    server.wait_for_requests(2)?;

    let requests = server.requests()?;
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[2].body["title"], "No V4V track playing");
    assert_eq!(requests[3].body["title"], "Newer");
    assert_eq!(requests[4].body["title"], "No V4V track playing");
    assert_ne!(requests[4].body["blockGuid"], requests[2].body["blockGuid"]);
    Ok(())
}

#[test]
fn relay_publish_during_keepalive_retry_replaces_dropped_track_with_dead_block() -> Result<()> {
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&payload("First"))?),
        response(503),
        response(413),
        accepted_with_interval(2, 1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(500),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);
    publisher.publish(payload("First"))?;
    server.wait_for_requests(1)?;
    server.wait_for_requests(2)?;
    let mut dropped = payload("Dropped");
    dropped.value.destinations[0].address = Some("03dropped".to_owned());
    publisher.publish(dropped)?;
    server.wait_for_requests(2)?;

    let requests = server.requests()?;
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[4].body["title"], "No V4V track playing");
    Ok(())
}

#[test]
fn relay_dropped_track_dead_block_writes_one_clear_show_log_entry() -> Result<()> {
    let server = StubServer::start(vec![accepted(1), response(413), accepted(2)])?;
    let state_dir = TempDir::new()?;
    let log_dir = state_dir.path().join("showlog");
    let log = Arc::new(ShowLog::open(&log_dir, 365)?);
    let publisher = RelayPublisher::start_with_show_log(
        &config(&server.endpoint),
        Duration::from_millis(5),
        Duration::from_millis(20),
        Some(log),
    )?;
    publisher.publish(payload("First"))?;
    server.wait_for_requests(1)?;
    let mut dropped = payload("Dropped");
    dropped.value.destinations[0].address = Some("03dropped".to_owned());
    publisher.publish(dropped)?;
    server.wait_for_requests(2)?;

    // The worker writes the entry after the relay reply.
    thread::sleep(Duration::from_millis(300));
    let files = fs::read_dir(&log_dir)?;
    let mut entries = Vec::new();
    for file in files {
        for line in fs::read_to_string(file?.path())?.lines() {
            entries.push(serde_json::from_str::<Value>(line)?);
        }
    }
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["kind"], "clear");
    assert_eq!(entries[0]["publish_result"], "accepted");
    Ok(())
}

#[test]
fn relay_publish_response_without_interval_sends_no_keepalive() -> Result<()> {
    // The second response answers a keepalive, so the stub counts one if the
    // worker sends it.
    let server = StubServer::start(vec![accepted(1), keepalive_renewed(1)])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(200),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);

    publisher.publish(payload("No Lease"))?;
    server.wait_for_requests(1)?;

    server.expect_no_request_within(Duration::from_millis(300))?;
    Ok(())
}

#[test]
fn relay_publish_response_with_interval_sends_keepalive_with_bearer_and_no_body() -> Result<()> {
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&payload("With Lease"))?),
        keepalive_renewed(1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(200),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);

    publisher.publish(payload("With Lease"))?;
    server.wait_for_requests(3)?;

    let requests = server.requests()?;
    assert_eq!(requests[1].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[1].method, "GET");
    assert_eq!(requests[1].authorization, None);
    assert_eq!(requests[2].path, "/v1/liveitems/event-guid/keepalive");
    assert_eq!(
        requests[2].authorization.as_deref(),
        Some("Bearer secret-token")
    );
    assert_eq!(requests[2].body, Value::Null);
    Ok(())
}

#[test]
fn relay_producer_missing_stops_keepalive_requests() -> Result<()> {
    // The third response answers one more keepalive, so the stub counts it if
    // the worker sends it.
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&payload("Track"))?),
        keepalive_renewed(1),
        metadata(relay_payload(&payload("Track"))?),
        keepalive_renewed(1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(200),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);

    publisher.publish(payload("Track"))?;
    server.wait_for_requests(3)?;

    publisher.set_producer_for_target("event-guid", ProducerState::Missing)?;

    server.expect_no_request_within(Duration::from_millis(1500))?;
    Ok(())
}

#[test]
fn relay_set_producer_running_resumes_keepalive_after_missing() -> Result<()> {
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&payload("Track"))?),
        keepalive_renewed(1),
        metadata(relay_payload(&payload("Track"))?),
        keepalive_renewed(1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(200),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);

    publisher.publish(payload("Track"))?;
    server.wait_for_requests(3)?;

    publisher.set_producer_for_target("event-guid", ProducerState::Missing)?;
    server.expect_no_request_within(Duration::from_millis(500))?;

    publisher.set_producer(ProducerState::Running);
    server.wait_for_requests(2)?;

    let requests = server.requests()?;
    assert_eq!(requests.len(), 5);
    assert_eq!(requests[3].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[4].path, "/v1/liveitems/event-guid/keepalive");
    Ok(())
}

#[test]
fn relay_keepalive_409_republishes_last_payload_with_same_block_guid() -> Result<()> {
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&payload("Track"))?),
        response(409),
        accepted_with_interval(2, 1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(200),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);

    publisher.publish(payload("Track"))?;
    server.wait_for_requests(4)?;

    let requests = server.requests()?;
    assert_eq!(requests[0].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[1].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[2].path, "/v1/liveitems/event-guid/keepalive");
    assert_eq!(requests[3].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[3].body["blockGuid"], requests[0].body["blockGuid"]);
    assert_eq!(requests[3].body["title"], "Track");
    Ok(())
}

#[test]
fn relay_takeover_foreign_dead_block_republishes_last_payload() -> Result<()> {
    let track = payload("Track");
    let foreign_dead = dead_payload(
        "event-guid",
        "foreign-dead-block",
        &musicindex_live_publisher::DeadBlockSettings::default(),
    );
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&foreign_dead)?),
        accepted_with_interval(2, 1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(100),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);
    publisher.publish(track.clone())?;
    server.wait_for_requests(1)?;
    thread::sleep(Duration::from_millis(1200));
    server.wait_for_requests(2)?;

    let requests = server.requests()?;
    assert_eq!(requests[1].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[1].authorization, None);
    assert_eq!(requests[2].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[2].body["blockGuid"], track.block_guid);
    assert_eq!(requests[2].body["blockGuid"], requests[0].body["blockGuid"]);
    Ok(())
}

#[test]
fn relay_takeover_foreign_payable_block_keeps_alive_without_republishing() -> Result<()> {
    let foreign = payload("Other Sender");
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&foreign)?),
        keepalive_renewed(1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(100),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);
    publisher.publish(payload("Track"))?;
    server.wait_for_requests(1)?;
    thread::sleep(Duration::from_millis(1200));
    server.wait_for_requests(2)?;

    let requests = server.requests()?;
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[1].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[2].path, "/v1/liveitems/event-guid/keepalive");
    assert_eq!(requests[2].body, Value::Null);
    Ok(())
}

#[test]
fn relay_takeover_metadata_not_found_and_failed_read_still_keep_alive() -> Result<()> {
    for read_response in [
        response(404),
        response(500),
        StubResponse {
            status: 200,
            body: "not json".to_owned(),
        },
    ] {
        let server = StubServer::start(vec![
            accepted_with_interval(1, 1),
            read_response,
            keepalive_renewed(1),
        ])?;
        let publisher = RelayPublisher::start_with_backoff(
            &config(&server.endpoint),
            Duration::from_millis(100),
            Duration::from_secs(1),
        )?;
        publisher.set_producer(ProducerState::Running);
        publisher.publish(payload("Track"))?;
        server.wait_for_requests(1)?;
        thread::sleep(Duration::from_millis(1200));
        server.wait_for_requests(2)?;
        let requests = server.requests()?;
        assert_eq!(requests[1].path, "/v1/liveitems/event-guid/metadata");
        assert_eq!(requests[2].path, "/v1/liveitems/event-guid/keepalive");
    }
    Ok(())
}

#[test]
fn relay_dead_last_block_skips_metadata_read() -> Result<()> {
    let server = StubServer::start(vec![accepted_with_interval(1, 1), keepalive_renewed(1)])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(100),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);
    publisher.publish(dead_payload(
        "event-guid",
        "dead-block",
        &musicindex_live_publisher::DeadBlockSettings::default(),
    ))?;
    server.wait_for_requests(1)?;
    thread::sleep(Duration::from_millis(1200));
    server.wait_for_requests(1)?;

    let requests = server.requests()?;
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().all(|request| {
        request.path == "/v1/liveitems/event-guid/metadata"
            || request.path == "/v1/liveitems/event-guid/keepalive"
    }));
    assert_eq!(requests[1].path, "/v1/liveitems/event-guid/keepalive");
    Ok(())
}

#[test]
fn relay_missing_producer_sends_no_metadata_read_or_keepalive() -> Result<()> {
    let server = StubServer::start(vec![accepted_with_interval(1, 1)])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(100),
        Duration::from_secs(1),
    )?;

    publisher.publish(payload("Track"))?;
    server.wait_for_requests(1)?;
    server.expect_no_request_within(Duration::from_millis(1300))?;

    let requests = server.requests()?;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[0].method, "POST");
    Ok(())
}

#[test]
fn relay_keepalive_403_sets_fatal_state() -> Result<()> {
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&payload("Track"))?),
        response(403),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(200),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);

    publisher.publish(payload("Track"))?;
    server.wait_for_requests(3)?;

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut result = Ok(());
    while Instant::now() < deadline {
        result = publisher.check_health();
        if result.is_err() {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    assert!(result.is_err(), "check_health should report the 403");
    Ok(())
}

#[test]
fn relay_keepalive_503_retries_then_succeeds() -> Result<()> {
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&payload("Track"))?),
        response(503),
        keepalive_renewed(1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(100),
        Duration::from_millis(500),
    )?;
    publisher.set_producer(ProducerState::Running);

    publisher.publish(payload("Track"))?;
    server.wait_for_requests(4)?;

    let requests = server.requests()?;
    assert_eq!(requests[1].path, "/v1/liveitems/event-guid/metadata");
    assert_eq!(requests[2].path, "/v1/liveitems/event-guid/keepalive");
    assert_eq!(requests[3].path, "/v1/liveitems/event-guid/keepalive");
    publisher.check_health()?;
    Ok(())
}

#[test]
fn relay_producer_missing_stops_a_keepalive_in_retry() -> Result<()> {
    // The third response answers a keepalive retry, so the stub counts that
    // retry if the worker sends it. A request with no response left is not
    // counted.
    let server = StubServer::start(vec![
        accepted_with_interval(1, 1),
        metadata(relay_payload(&payload("Track"))?),
        response(503),
        keepalive_renewed(1),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(500),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);

    publisher.publish(payload("Track"))?;
    server.wait_for_requests(3)?;

    // The keepalive got 503 and waits for its retry. The producer goes missing
    // during that wait, so the retry must not go out.
    publisher.set_producer_for_target("event-guid", ProducerState::Missing)?;

    server.expect_no_request_within(Duration::from_millis(1500))?;
    Ok(())
}

#[test]
fn relay_dead_block_is_retried_to_success_before_the_keepalive_stops() -> Result<()> {
    // ADR 0011 §Invariants: the keepalive stops only after the dead block
    // publish succeeds. The dead block gets 503 one time. The producer goes
    // missing at once, but the dead block is sent again until the relay
    // accepts it.
    let server = StubServer::start(vec![
        accepted_with_interval(1, 60),
        response(503),
        accepted(2),
    ])?;
    let publisher = RelayPublisher::start_with_backoff(
        &config(&server.endpoint),
        Duration::from_millis(200),
        Duration::from_secs(1),
    )?;
    publisher.set_producer(ProducerState::Running);

    publisher.publish(payload("Track"))?;
    server.wait_for_requests(1)?;
    publisher.publish(dead_payload(
        "event-guid",
        "dead-block",
        &musicindex_live_publisher::DeadBlockSettings::default(),
    ))?;
    publisher.set_producer_for_target("event-guid", ProducerState::Missing)?;

    // The 503 answer and the retry.
    server.wait_for_requests(2)?;
    server.expect_no_request_within(Duration::from_millis(1500))?;
    let requests = server.requests()?;
    assert_eq!(requests.len(), 3);
    for request in &requests[1..] {
        assert!(request.path.ends_with("/metadata"), "{}", request.path);
        assert_eq!(request.body["blockGuid"], "dead-block");
    }
    Ok(())
}

// ADR 0011 and relay-delay-task-001: a live value publish carries the
// rounded stream delay of its target in the `Listener-Delay-Secs` header. A
// keepalive, a display request, and an artwork upload carry no such header.

#[test]
fn relay_publish_sends_listener_delay_secs_header_from_target_delay() -> Result<()> {
    let server = StubServer::start(vec![accepted(1)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;
    let relay_target = RelayTarget::from_config(
        &server.endpoint,
        &publisher_target_with_stream_delay(Duration::from_secs_f64(12.0)),
    );

    client.publish(&relay_target, &payload("Delayed"))?;

    server.wait_for_requests(1)?;
    let requests = server.requests()?;
    assert_eq!(requests[0].listener_delay_secs.as_deref(), Some("12"));
    Ok(())
}

#[test]
fn relay_publish_rounds_a_half_second_up() -> Result<()> {
    let server = StubServer::start(vec![accepted(1), accepted(2)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;
    let rounds_down = RelayTarget::from_config(
        &server.endpoint,
        &publisher_target_with_stream_delay(Duration::from_secs_f64(12.4)),
    );
    let rounds_up = RelayTarget::from_config(
        &server.endpoint,
        &publisher_target_with_stream_delay(Duration::from_secs_f64(12.5)),
    );

    client.publish(&rounds_down, &payload("RoundsDown"))?;
    client.publish(&rounds_up, &payload("RoundsUp"))?;

    server.wait_for_requests(2)?;
    let requests = server.requests()?;
    assert_eq!(requests[0].listener_delay_secs.as_deref(), Some("12"));
    assert_eq!(requests[1].listener_delay_secs.as_deref(), Some("13"));
    Ok(())
}

#[test]
fn relay_publish_uses_calculated_icecast_delay() -> Result<()> {
    let server = StubServer::start(vec![accepted(1), accepted(2)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;
    let mut target = publisher_target_with_stream_delay(Duration::from_nanos(2_730_000_000));
    target.listener_delay_secs = 2;
    let calculated = RelayTarget::from_config(&server.endpoint, &target);
    target.stream_delay = Duration::from_nanos(2_990_000_000);
    target.listener_delay_secs = 2;
    let fractional = RelayTarget::from_config(&server.endpoint, &target);

    client.publish(&calculated, &payload("Icecast"))?;
    client.publish(&fractional, &payload("Floor"))?;

    server.wait_for_requests(2)?;
    let requests = server.requests()?;
    assert_eq!(requests[0].listener_delay_secs.as_deref(), Some("2"));
    assert_eq!(requests[1].listener_delay_secs.as_deref(), Some("2"));
    Ok(())
}

#[test]
fn relay_publish_with_no_stream_delay_sends_zero_header() -> Result<()> {
    let server = StubServer::start(vec![accepted(1)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;
    let relay_target = RelayTarget::from_config(
        &server.endpoint,
        &publisher_target_with_stream_delay(Duration::ZERO),
    );

    client.publish(&relay_target, &payload("NoDelay"))?;

    server.wait_for_requests(1)?;
    let requests = server.requests()?;
    assert_eq!(requests[0].listener_delay_secs.as_deref(), Some("0"));
    Ok(())
}

#[test]
fn relay_keepalive_request_has_no_listener_delay_header() -> Result<()> {
    let server = StubServer::start(vec![keepalive_renewed(1)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;

    client.keepalive(&target_with_delay(&server.endpoint, 12))?;

    server.wait_for_requests(1)?;
    let requests = server.requests()?;
    assert_eq!(requests[0].listener_delay_secs, None);
    Ok(())
}

#[test]
fn relay_display_request_has_no_listener_delay_header() -> Result<()> {
    let server = StubServer::start(vec![accepted(1)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;

    client.publish_display(
        &target_with_delay(&server.endpoint, 12),
        &DisplayState::null(),
        None,
    )?;

    server.wait_for_requests(1)?;
    let requests = server.requests()?;
    assert_eq!(requests[0].path, "/v1/liveitems/event-guid/display");
    assert_eq!(requests[0].listener_delay_secs, None);
    Ok(())
}

#[test]
fn relay_artwork_upload_request_has_no_listener_delay_header() -> Result<()> {
    let server = StubServer::start(vec![accepted(1)])?;
    let client = RelayClient::new(Duration::from_secs(1))?;
    let image = ArtworkImage::from_bytes(ImageMime::Jpeg, vec![0xFF, 0xD8, 0xFF, 0x00]);

    client.upload_artwork(&target_with_delay(&server.endpoint, 12), &image)?;

    server.wait_for_requests(1)?;
    let requests = server.requests()?;
    assert_eq!(
        requests[0].path,
        format!("/v1/liveitems/event-guid/artwork/{}", image.sha256())
    );
    assert_eq!(requests[0].listener_delay_secs, None);
    Ok(())
}

#[test]
fn relay_target_debug_shows_listener_delay_secs_and_still_redacts_token() {
    let rendered = format!("{:?}", target_with_delay("https://relay.example.test", 12));

    assert!(rendered.contains("listener_delay_secs: 12"));
    assert!(rendered.contains("<redacted>"));
    assert!(!rendered.contains("secret-token"));
}

#[test]
fn relay_publish_above_body_limit_returns_decode_error() -> Result<()> {
    let mut reply = accepted(1);
    reply.body.push_str(&" ".repeat(256 * 1024));
    let server = StubServer::start(vec![reply])?;
    let client = RelayClient::new(Duration::from_secs(2))?;
    let error = client
        .publish(&target(&server.endpoint), &payload("Song"))
        .unwrap_err();
    assert_eq!(error.to_string(), "parse relay publish success response");
    assert_eq!(
        error.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::FileTooLarge
    );
    Ok(())
}
