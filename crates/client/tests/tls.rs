//! Regression: the first `wss://` connection used to abort the whole app because rustls had
//! no crypto provider selected. A TLS failure must become an ordinary connection error.

use std::time::{Duration, Instant};

use client::net::{ConnState, Net, NetCmd, NetEvent};

#[test]
fn wss_connection_failure_is_an_error_not_a_crash() {
    // A plain TCP server: accepts and hangs up, so the TLS handshake fails.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            drop(s);
        }
    });

    let net = Net::new(|| {});
    net.cmd(NetCmd::Connect {
        url: format!("wss://127.0.0.1:{port}/ws"),
        key: None,
        name: "Tls".into(),
    });

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        for e in net.poll() {
            if let NetEvent::State(ConnState::Waiting { error, .. }) = e {
                assert!(!format!("{error:?}").is_empty());
                return;
            }
        }
        assert!(
            Instant::now() < deadline,
            "network thread died or never reported the TLS failure"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
