//! The Ask answer lane: while the app squeezes, it keeps one socket open to the hub, and the hub may hand it a
//! question from "Ask the archive" to answer with the local Qwen model. The question and the answer stay in memory
//! and are never shown or saved; the Activity list only notes that a question was answered.
//!
//! The socket only goes out to the hub (it never listens), and it only ever asks Ollama for a plain chat with a
//! model this computer already has, with no images and no tools.

use serde_json::{json, Value};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

#[derive(Default)]
pub struct State {
    /// The latest ticket from a check-in; None when the hub offered no lane.
    pub ticket: Option<String>,
    /// True while the app is squeezing (not paused) and the member allows Ask answers or work notifications.
    pub on: bool,
    pub answers: bool,
    pub work: bool,
    pub work_hint: Option<Instant>,
    /// True while the normal job loop runs a job.
    pub busy: bool,
}

pub type Lane = Arc<Mutex<State>>;

pub fn start(hub: &str) -> Lane {
    let lane: Lane = Arc::new(Mutex::new(State::default()));
    let (shared, hub) = (lane.clone(), hub.trim_end_matches('/').to_string());
    thread::spawn(move || run(&hub, &shared));
    lane
}

type Socket = WebSocket<MaybeTlsStream<TcpStream>>;

fn now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }
fn expires(ticket: &str) -> u64 { ticket.split('.').nth(2).and_then(|v| v.parse().ok()).unwrap_or(0) }

fn lane_url(hub: &str, ticket: &str) -> String {
    let base = if let Some(rest) = hub.strip_prefix("https://") { format!("wss://{rest}") }
               else if let Some(rest) = hub.strip_prefix("http://") { format!("ws://{rest}") }
               else { format!("wss://{hub}") };
    // Query stays until the hub reads the ticket from Authorization. See the app-fixes hub contract.
    format!("{base}/v1/lane?ticket={ticket}")
}

fn lane_request(hub: &str, ticket: &str) -> Result<tungstenite::handshake::client::Request, String> {
    use tungstenite::client::IntoClientRequest;
    let mut request = lane_url(hub, ticket).into_client_request().map_err(|e| e.to_string())?;
    let value = format!("Bearer {ticket}").parse().map_err(|_| "bad ticket header".to_string())?;
    request.headers_mut().insert("Authorization", value);
    Ok(request)
}

/// Short reads, so the loop can notice a pause, a busy change or a fresh ticket within a second.
fn set_timeouts(socket: &mut Socket) {
    let tcp: Option<&TcpStream> = match socket.get_ref() {
        MaybeTlsStream::Plain(s) => Some(s),
        MaybeTlsStream::Rustls(s) => Some(s.get_ref()),
        _ => None,
    };
    if let Some(tcp) = tcp {
        let _ = tcp.set_read_timeout(Some(Duration::from_secs(1)));
        let _ = tcp.set_write_timeout(Some(Duration::from_secs(15)));
    }
}

/// The best Qwen this computer has for answers: qwen3.5:9b, else the 4b.
fn answer_model(installed: &[String]) -> Option<String> {
    ["qwen3.5:9b", "qwen3.5:4b"].iter().find(|m| installed.iter().any(|i| i == *m)).map(|m| m.to_string())
}

fn installed() -> Vec<String> {
    super::local_models().unwrap_or_default().iter().filter_map(|m| m["name"].as_str().map(String::from)).collect()
}

/// Runs one question on the local model. Any problem is a decline, and the hub asks someone else.
fn answer(job: &Value) -> Result<String, String> {
    let model = answer_model(&installed()).ok_or("no answer model here")?;
    let mut messages = Vec::new();
    for m in job["messages"].as_array().ok_or("no messages")?.iter().take(8) {
        let role = m["role"].as_str().unwrap_or("");
        if !["system", "user"].contains(&role) { return Err("bad role".into()); }
        let content = m["content"].as_str().ok_or("bad content")?;
        if content.len() > 40_000 { return Err("too large".into()); }
        messages.push(json!({"role": role, "content": content}));
    }
    let max_tokens = job["max_tokens"].as_u64().unwrap_or(320).clamp(32, 512);
    let temperature = job["temperature"].as_f64().unwrap_or(0.2).clamp(0.0, 1.0);
    let request = json!({"model": model, "messages": messages, "stream": false, "think": false,
                         "options": {"num_ctx": 4096, "num_predict": max_tokens, "temperature": temperature}});
    let response: Value = super::agent(60).post(&format!("{}/api/chat", super::work_url())).send_json(request)
        .map_err(|e| e.to_string())?.into_json().map_err(|e| e.to_string())?;
    let text = response["message"]["content"].as_str().unwrap_or("").to_string();
    if text.trim().is_empty() { Err("empty answer".into()) } else { Ok(text) }
}

fn send(socket: &mut Socket, value: Value) -> bool { socket.send(Message::text(value.to_string())).is_ok() }

fn run(hub: &str, lane: &Lane) {
    let mut backoff = 2u64;
    loop {
        let (ticket, on) = { let s = lane.lock().unwrap(); (s.ticket.clone(), s.on) };
        let Some(mut ticket) = ticket.filter(|t| on && expires(t) > now() + 30) else { thread::sleep(Duration::from_secs(1)); continue };
        let mut socket = match lane_request(hub, &ticket).and_then(|req| tungstenite::connect(req).map_err(|e| e.to_string())) {
            Ok((socket, _)) => socket,
            Err(_) => {
                // Hub unreachable or the ticket was refused: wait, then try again with whatever ticket is newest.
                for _ in 0..backoff { thread::sleep(Duration::from_secs(1)); if !lane.lock().unwrap().on { break; } }
                backoff = (backoff * 2).min(60);
                continue;
            }
        };
        set_timeouts(&mut socket);
        let connected = Instant::now();
        let (mut busy, answers, work) = {
            let s = lane.lock().unwrap();
            (s.busy, s.answers, s.work)
        };
        let models = if answers { installed() } else { Vec::new() };
        if !send(&mut socket, json!({"type": "hello", "models": models, "busy": busy, "answers": answers, "work": work, "app": env!("CARGO_PKG_VERSION")})) { continue; }
        // The hub answers every ping. A minute and a half of silence means the connection died, say while the computer slept.
        let (mut pinged, mut heard) = (Instant::now(), Instant::now());
        loop {
            if heard.elapsed() > Duration::from_secs(90) { break; }
            let (newest, on, now_busy) = { let s = lane.lock().unwrap(); (s.ticket.clone(), s.on && s.answers == answers && s.work == work, s.busy) };
            // Paused, stopped squeezing, or the hub stopped offering the lane: close the socket.
            let Some(newest) = newest.filter(|_| on) else { let _ = socket.close(None); let _ = socket.flush(); break };
            if now_busy != busy {
                busy = now_busy;
                if !send(&mut socket, json!({"type": "status", "busy": busy})) { break; }
            }
            // A fresh ticket keeps this socket open past the old ticket's 20 minutes.
            if newest != ticket && expires(&ticket) < now() + 8 * 60 {
                ticket = newest;
                if !send(&mut socket, json!({"type": "ticket", "ticket": ticket})) { break; }
            }
            if pinged.elapsed() >= Duration::from_secs(30) {
                if socket.send(Message::text("ping")).is_err() { break; }
                pinged = Instant::now();
            }
            let read = socket.read();
            if read.is_ok() { heard = Instant::now(); }
            match read {
                Ok(Message::Text(text)) => {
                    if text.as_str() == "pong" { continue; }
                    let Ok(msg) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                    if msg["type"] == "work" {
                        let mut s = lane.lock().unwrap();
                        if s.on && s.work { s.work_hint = Some(Instant::now()); }
                        continue;
                    }
                    if msg["type"] != "job" { continue; }
                    let job = msg["job"].clone();
                    let can_answer = {
                        let s = lane.lock().unwrap();
                        s.on && s.answers && !s.busy
                    };
                    let reply = match can_answer.then(|| answer(&msg)) {
                        Some(Ok(text)) => json!({"type": "answer", "job": job, "text": text}),
                        _ => json!({"type": "decline", "job": job}),
                    };
                    let answered = reply["type"] == "answer";
                    if !send(&mut socket, reply) { break; }
                    heard = Instant::now(); // A long answer is not silence.
                    if answered { println!("[{}] Answered an Ask question.", &super::clock()[..5]); }
                }
                Ok(Message::Close(_)) => break,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                Err(_) => break,
            }
        }
        backoff = if connected.elapsed() > Duration::from_secs(60) { 2 } else { (backoff * 2).min(60) };
        thread::sleep(Duration::from_secs(backoff.min(5)));
    }
}
