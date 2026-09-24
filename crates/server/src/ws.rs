//! WebSocket session handling: handshake, authentication, rate limiting, dispatch.

use crate::AppState;
use crate::core::ApiError;
use crate::util::{TokenBucket, now_ms};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response as HttpResponse};
use futures_util::{SinkExt, StreamExt};
use protocol::*;
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub const MAX_CONNS_PER_IP: u32 = 32;
pub const MAX_ACCOUNTS_PER_IP_PER_HOUR: usize = 20;
const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
const IDLE_TIMEOUT: Duration = Duration::from_secs(75);
const PING_EVERY: Duration = Duration::from_secs(25);
const OUTBOX: usize = 512;

#[derive(Default)]
pub struct IpLimits {
    ips: HashMap<IpAddr, IpState>,
}

#[derive(Default)]
struct IpState {
    conns: u32,
    created: VecDeque<Instant>,
}

impl IpLimits {
    fn acquire(&mut self, ip: IpAddr) -> bool {
        let s = self.ips.entry(ip).or_default();
        if s.conns >= MAX_CONNS_PER_IP {
            return false;
        }
        s.conns += 1;
        true
    }
    fn release(&mut self, ip: IpAddr) {
        if let Some(s) = self.ips.get_mut(&ip) {
            s.conns = s.conns.saturating_sub(1);
            let hour = Duration::from_secs(3600);
            s.created.retain(|t| t.elapsed() < hour);
            if s.conns == 0 && s.created.is_empty() {
                self.ips.remove(&ip);
            }
        }
    }
    fn may_create_account(&mut self, ip: IpAddr) -> bool {
        let s = self.ips.entry(ip).or_default();
        let hour = Duration::from_secs(3600);
        s.created.retain(|t| t.elapsed() < hour);
        if s.created.len() >= MAX_ACCOUNTS_PER_IP_PER_HOUR {
            return false;
        }
        s.created.push_back(Instant::now());
        true
    }
}

fn client_ip(app: &AppState, peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
    if app.config.trust_proxy {
        let forwarded = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.trim().parse().ok());
        if let Some(ip) = forwarded {
            return ip;
        }
    }
    peer.ip()
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(app): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> HttpResponse {
    let ip = client_ip(&app, peer, &headers);
    if !app.limits.lock().unwrap().acquire(ip) {
        return (StatusCode::TOO_MANY_REQUESTS, "too many connections").into_response();
    }
    ws.max_message_size(MAX_FRAME_BYTES)
        .max_frame_size(MAX_FRAME_BYTES)
        .on_upgrade(move |socket| async move {
            session(app.clone(), socket, ip).await;
            app.limits.lock().unwrap().release(ip);
        })
}

fn text(msg: &ServerMsg) -> Message {
    Message::text(serde_json::to_string(msg).expect("serialize"))
}

async fn session(app: AppState, socket: WebSocket, ip: IpAddr) {
    let (mut sink, mut stream) = socket.split();

    // --- handshake
    let hello = match tokio::time::timeout(HELLO_TIMEOUT, stream.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str::<ClientMsg>(t.as_str()).ok(),
        _ => None,
    };
    let Some(ClientMsg::Hello {
        protocol,
        key,
        name,
        client_version,
    }) = hello
    else {
        let _ = sink
            .send(text(&ServerMsg::Fatal {
                code: ErrorCode::BadRequest,
                message: "expected hello".into(),
            }))
            .await;
        return;
    };
    if protocol != PROTOCOL_VERSION {
        let _ = sink
            .send(text(&ServerMsg::Fatal {
                code: ErrorCode::UnsupportedProtocol,
                message: format!("server speaks protocol {PROTOCOL_VERSION}, client {protocol}"),
            }))
            .await;
        return;
    }
    let auth: Result<(Me, Option<String>), ApiError> = async {
        let mut core = app.core.lock().await;
        match key {
            Some(k) => match core.user_by_key(&k).await? {
                Some(me) => Ok((me, None)),
                None => Err(ApiError::new(
                    ErrorCode::Unauthorized,
                    "unknown account key",
                )),
            },
            None => {
                let Some(name) = name.as_deref().and_then(clean_name) else {
                    return Err(ApiError::new(ErrorCode::BadRequest, "invalid name"));
                };
                if !app.limits.lock().unwrap().may_create_account(ip) {
                    return Err(ApiError::new(
                        ErrorCode::RateLimited,
                        "too many new accounts from this address",
                    ));
                }
                let (me, key) = core.create_user(&name).await?;
                tracing::info!(user = me.id, "account created");
                Ok((me, Some(key)))
            }
        }
    }
    .await;
    let (me, new_key) = match auth {
        Ok(v) => v,
        Err(e) => {
            let _ = sink
                .send(text(&ServerMsg::Fatal {
                    code: e.code,
                    message: e.message,
                }))
                .await;
            return;
        }
    };
    let user = me.id.clone();
    tracing::debug!(user, client_version, "session start");

    // --- register connection
    let (tx, mut rx) = mpsc::channel::<Arc<str>>(OUTBOX);
    let welcome = ServerMsg::Welcome {
        me,
        new_key,
        server_version: env!("CARGO_PKG_VERSION").to_string(),
        server_time: now_ms(),
    };
    let _ = tx.try_send(serde_json::to_string(&welcome).unwrap().into());
    let conn_id = {
        let mut core = app.core.lock().await;
        let (conn_id, first) = core.add_conn(&user, tx.clone());
        if let Err(e) = core.initial_sync(&user, conn_id).await {
            tracing::warn!("initial sync failed: {}", e.message);
        }
        if first {
            core.broadcast_presence(&user, true).await;
        }
        conn_id
    };

    // --- writer
    let writer = tokio::spawn(async move {
        let mut ping = tokio::time::interval(PING_EVERY);
        ping.tick().await;
        loop {
            tokio::select! {
                m = rx.recv() => match m {
                    Some(t) => if sink.send(Message::text(t.to_string())).await.is_err() { break },
                    None => break,
                },
                _ = ping.tick() => if sink.send(Message::Ping(Default::default())).await.is_err() { break },
            }
        }
        let _ = sink.close().await;
    });

    // --- reader
    let mut bucket = TokenBucket::new(40.0, 10.0);
    let mut strikes = 0u32;
    loop {
        let msg = match tokio::time::timeout(IDLE_TIMEOUT, stream.next()).await {
            Ok(Some(Ok(m))) => m,
            _ => break,
        };
        let t = match msg {
            Message::Text(t) => t,
            Message::Close(_) => break,
            Message::Binary(_) => break,
            _ => continue, // ping/pong
        };
        let parsed = serde_json::from_str::<ClientMsg>(t.as_str());
        let reply = match parsed {
            Ok(ClientMsg::Ping) => Some(ServerMsg::Pong),
            Ok(ClientMsg::Hello { .. }) => None,
            Ok(ClientMsg::Req { id, cmd }) => {
                if !bucket.take() {
                    strikes += 1;
                    if strikes > 200 {
                        tracing::warn!(user, "closing flooding connection");
                        break;
                    }
                    Some(ServerMsg::Resp {
                        id,
                        result: Response::Err {
                            code: ErrorCode::RateLimited,
                            message: "slow down".into(),
                        },
                    })
                } else {
                    let result = {
                        let mut core = app.core.lock().await;
                        core.handle(&user, conn_id, cmd).await
                    };
                    Some(ServerMsg::Resp {
                        id,
                        result: match result {
                            Ok(data) => Response::Ok { data },
                            Err(e) => Response::Err {
                                code: e.code,
                                message: e.message,
                            },
                        },
                    })
                }
            }
            Err(_) => {
                strikes += 10;
                if strikes > 200 {
                    break;
                }
                None
            }
        };
        if let Some(r) = reply
            && tx
                .send(serde_json::to_string(&r).unwrap().into())
                .await
                .is_err()
        {
            break;
        }
    }

    // --- cleanup
    {
        let mut core = app.core.lock().await;
        let offline = core.remove_conn(&user, conn_id);
        if offline {
            core.touch_user(&user).await;
            core.broadcast_presence(&user, false).await;
        }
    }
    drop(tx);
    writer.abort();
    tracing::debug!(user, "session end");
}
