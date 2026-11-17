//! Background network worker: one WebSocket connection with automatic reconnection.
//!
//! The UI thread never blocks on the network. It sends [`NetCmd`]s through an unbounded
//! channel and drains [`NetEvent`]s once per frame; the worker wakes the UI with
//! `request_repaint` whenever an event arrives.

use futures_util::{SinkExt, StreamExt};
use protocol::*;
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const PING_EVERY: Duration = Duration::from_secs(15);
const DEAD_AFTER: Duration = Duration::from_secs(45);
const BACKOFF_MAX: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq)]
pub enum ConnState {
    /// Not trying to connect (no profile yet, or stopped after a fatal error).
    Idle,
    Connecting,
    Connected,
    /// Disconnected; next attempt at `retry_at`.
    Waiting {
        retry_at: Instant,
        error: String,
    },
}

#[derive(Debug)]
pub enum NetEvent {
    State(ConnState),
    Welcome { me: Me, new_key: Option<String> },
    Fatal { code: ErrorCode, message: String },
    Msg(ServerMsg),
}

#[derive(Debug)]
pub enum NetCmd {
    Connect {
        url: String,
        key: Option<String>,
        name: String,
    },
    Disconnect,
    RetryNow,
    Send(ClientMsg),
}

pub struct Net {
    tx: mpsc::UnboundedSender<NetCmd>,
    rx: std_mpsc::Receiver<NetEvent>,
}

/// Selects rustls' crypto backend once per process. Without it the first `wss://` connection
/// panics ("Could not automatically determine the process-level CryptoProvider").
pub fn install_tls_provider() {
    // ring is deprecated in rustls only for lacking post-quantum key exchange; the alternative
    // (aws-lc-rs) needs cmake/NASM on every build host. Plain TLS 1.2/1.3 is enough here.
    // Err only means a provider is already installed — that is fine.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
}

impl Net {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Net {
        install_tls_provider();
        let (tx, cmd_rx) = mpsc::unbounded_channel();
        let (ev_tx, rx) = std_mpsc::channel();
        std::thread::Builder::new()
            .name("pocket-net".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("tokio runtime");
                rt.block_on(worker(
                    cmd_rx,
                    Emitter {
                        tx: ev_tx,
                        wake: Box::new(wake),
                    },
                ));
            })
            .expect("spawn network thread");
        Net { tx, rx }
    }

    pub fn cmd(&self, c: NetCmd) {
        let _ = self.tx.send(c);
    }

    pub fn send(&self, m: ClientMsg) {
        self.cmd(NetCmd::Send(m));
    }

    pub fn poll(&self) -> Vec<NetEvent> {
        self.rx.try_iter().collect()
    }
}

struct Emitter {
    tx: std_mpsc::Sender<NetEvent>,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Emitter {
    fn emit(&self, e: NetEvent) {
        let _ = self.tx.send(e);
        (self.wake)();
    }
}

struct Target {
    url: String,
    key: Option<String>,
    name: String,
}

enum Outcome {
    /// Connection ended; retry after backoff.
    Retry(String),
    /// Server refused us for good.
    Stop,
    /// A command changed the target or asked to disconnect.
    Command(NetCmd),
}

async fn worker(mut cmds: mpsc::UnboundedReceiver<NetCmd>, em: Emitter) {
    let mut target: Option<Target> = None;
    let mut backoff = Duration::from_secs(1);
    let mut pending: Option<NetCmd> = None;
    loop {
        let cmd = match pending.take() {
            Some(c) => Some(c),
            None if target.is_none() => match cmds.recv().await {
                Some(c) => Some(c),
                None => return,
            },
            None => None,
        };
        match cmd {
            Some(NetCmd::Connect { url, key, name }) => {
                target = Some(Target { url, key, name });
                backoff = Duration::from_secs(1);
            }
            Some(NetCmd::Disconnect) => {
                target = None;
                em.emit(NetEvent::State(ConnState::Idle));
                continue;
            }
            Some(NetCmd::RetryNow) | Some(NetCmd::Send(_)) | None => {}
        }
        let Some(t) = target.as_mut() else { continue };
        em.emit(NetEvent::State(ConnState::Connecting));
        match session(t, &mut cmds, &em).await {
            Outcome::Stop => {
                target = None;
                em.emit(NetEvent::State(ConnState::Idle));
            }
            Outcome::Command(c) => pending = Some(c),
            Outcome::Retry(error) => {
                let wait = backoff + Duration::from_millis(rand::random::<u64>() % 500);
                backoff = (backoff * 2).min(BACKOFF_MAX);
                let retry_at = Instant::now() + wait;
                em.emit(NetEvent::State(ConnState::Waiting { retry_at, error }));
                // Wait, but react to commands immediately.
                let sleep = tokio::time::sleep(wait);
                tokio::pin!(sleep);
                loop {
                    tokio::select! {
                        _ = &mut sleep => break,
                        c = cmds.recv() => match c {
                            None => return,
                            Some(NetCmd::Send(_)) => continue, // dropped while offline
                            Some(NetCmd::RetryNow) => { backoff = Duration::from_secs(1); break }
                            Some(c) => { pending = Some(c); break }
                        }
                    }
                }
            }
        }
    }
}

async fn session(
    t: &mut Target,
    cmds: &mut mpsc::UnboundedReceiver<NetCmd>,
    em: &Emitter,
) -> Outcome {
    let connect = tokio::time::timeout(
        CONNECT_TIMEOUT,
        tokio_tungstenite::connect_async(t.url.as_str()),
    )
    .await;
    let mut ws = match connect {
        Ok(Ok((ws, _))) => ws,
        Ok(Err(e)) => return Outcome::Retry(e.to_string()),
        Err(_) => return Outcome::Retry("timeout".into()),
    };
    let hello = ClientMsg::Hello {
        protocol: PROTOCOL_VERSION,
        key: t.key.clone(),
        name: Some(t.name.clone()),
        client_version: env!("CARGO_PKG_VERSION").into(),
    };
    if let Err(e) = ws
        .send(Message::text(serde_json::to_string(&hello).unwrap()))
        .await
    {
        return Outcome::Retry(e.to_string());
    }
    // First message must be Welcome or Fatal.
    let first = loop {
        match tokio::time::timeout(CONNECT_TIMEOUT, ws.next()).await {
            Ok(Some(Ok(Message::Text(txt)))) => match serde_json::from_str::<ServerMsg>(&txt) {
                Ok(m) => break m,
                Err(e) => return Outcome::Retry(format!("bad server message: {e}")),
            },
            Ok(Some(Ok(_))) => continue,
            Ok(Some(Err(e))) => return Outcome::Retry(e.to_string()),
            Ok(None) => return Outcome::Retry("closed".into()),
            Err(_) => return Outcome::Retry("timeout".into()),
        }
    };
    match first {
        ServerMsg::Welcome { me, new_key, .. } => {
            if let Some(k) = &new_key {
                t.key = Some(k.clone());
            }
            em.emit(NetEvent::State(ConnState::Connected));
            em.emit(NetEvent::Welcome { me, new_key });
        }
        ServerMsg::Fatal { code, message } => {
            em.emit(NetEvent::Fatal {
                code,
                message: message.clone(),
            });
            return match code {
                ErrorCode::RateLimited | ErrorCode::Internal => Outcome::Retry(message),
                _ => Outcome::Stop,
            };
        }
        other => return Outcome::Retry(format!("unexpected first message: {other:?}")),
    }

    let mut ping = tokio::time::interval(PING_EVERY);
    ping.tick().await;
    let mut last_rx = Instant::now();
    loop {
        tokio::select! {
            m = ws.next() => {
                last_rx = Instant::now();
                match m {
                    Some(Ok(Message::Text(txt))) => match serde_json::from_str::<ServerMsg>(&txt) {
                        Ok(ServerMsg::Pong) => {}
                        Ok(msg) => em.emit(NetEvent::Msg(msg)),
                        Err(e) => tracing::warn!("ignoring bad server message: {e}"),
                    },
                    Some(Ok(Message::Close(_))) | None => return Outcome::Retry("closed by server".into()),
                    Some(Ok(_)) => {}
                    Some(Err(e)) => return Outcome::Retry(e.to_string()),
                }
            }
            c = cmds.recv() => match c {
                None => return Outcome::Stop,
                Some(NetCmd::Send(msg)) => {
                    if let Err(e) = ws.send(Message::text(serde_json::to_string(&msg).unwrap())).await {
                        return Outcome::Retry(e.to_string());
                    }
                }
                Some(NetCmd::RetryNow) => {}
                Some(c) => {
                    let _ = ws.close(None).await;
                    return Outcome::Command(c);
                }
            },
            _ = ping.tick() => {
                if last_rx.elapsed() > DEAD_AFTER {
                    return Outcome::Retry("connection lost".into());
                }
                if ws.send(Message::text(serde_json::to_string(&ClientMsg::Ping).unwrap())).await.is_err() {
                    return Outcome::Retry("connection lost".into());
                }
            }
        }
    }
}
