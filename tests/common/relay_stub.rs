use anyhow::{Result, anyhow};
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct StubResponse {
    pub status: u16,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct StubRequest {
    pub method: String,
    pub path: String,
    pub authorization: Option<String>,
    pub listener_delay_secs: Option<String>,
    pub user_agent: Option<String>,
    pub body: Value,
}

#[derive(Debug)]
pub struct StubServer {
    pub endpoint: String,
    requests: Arc<Mutex<Vec<StubRequest>>>,
    received: mpsc::Receiver<()>,
}

impl StubServer {
    pub fn start(responses: Vec<StubResponse>) -> Result<Self> {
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

    pub fn wait_for_requests(&self, count: usize) -> Result<()> {
        for _ in 0..count {
            self.received.recv_timeout(Duration::from_secs(2))?;
        }
        Ok(())
    }

    pub fn requests(&self) -> Result<Vec<StubRequest>> {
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
    pub fn expect_no_request_within(&self, duration: Duration) -> Result<()> {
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
    let mut user_agent = None;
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
            if name.eq_ignore_ascii_case("user-agent") {
                user_agent = Some(value.to_owned());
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
            user_agent,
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
