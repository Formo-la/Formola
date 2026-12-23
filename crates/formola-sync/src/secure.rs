//! A disposable HTTPS front, standing in for an operator's own proxy.
use super::*;
use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    crypto::aws_lc_rs::default_provider,
    pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer},
};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use ureq::tls::{Certificate, RootCerts};

/// Forward one prefixed path to one local relay, as its README prescribes.
pub(crate) struct Front {
    pub port: u16,
    pub calls: Arc<AtomicUsize>,
    root: Certificate<'static>,
    stop: Arc<AtomicBool>,
}
impl Front {
    pub fn start(base: &'static str, upstream: impl Fn(&[u8]) -> Vec<u8> + Send + 'static) -> Self {
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec!["localhost".into()])
            .unwrap()
            .self_signed(&key)
            .unwrap();
        let config = Arc::new(
            ServerConfig::builder_with_provider(default_provider().into())
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(
                    vec![cert.der().clone()],
                    PrivateKeyDer::from(PrivatePkcs8KeyDer::from(key.serialize_der())),
                )
                .unwrap(),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (calls, stop) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let (seen, ended) = (calls.clone(), stop.clone());
        std::thread::spawn(move || {
            for socket in listener.incoming() {
                if ended.load(Ordering::SeqCst) {
                    return;
                }
                let socket = socket.unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let tls = ServerConnection::new(config.clone()).unwrap();
                let mut tls = StreamOwned::new(tls, socket);
                // A refused certificate ends here, before any request exists.
                let Some(request) = request(&mut tls) else {
                    continue;
                };
                seen.fetch_add(1, Ordering::SeqCst);
                let line = format!("POST {base}/v1/");
                let reply = match request.strip_prefix(line.as_bytes()) {
                    Some(rest) => upstream(&[b"POST /v1/", rest].concat()),
                    None => b"HTTP/1.1 404 Missing\r\nContent-Length: 0\r\n\r\n".to_vec(),
                };
                let _ = tls.write_all(&reply);
                tls.conn.send_close_notify();
                let _ = tls.flush();
            }
        });
        Self {
            port,
            calls,
            stop,
            root: Certificate::from_der(cert.der()).to_owned(),
        }
    }
    /// Accept this front's certificate on the current test thread.
    pub fn trust(&self) {
        wire::ROOTS.set(Some(RootCerts::new_with_certs(std::slice::from_ref(
            &self.root,
        ))));
    }
}
impl Drop for Front {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}
fn request(peer: &mut impl Read) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    while !data.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        peer.read_exact(&mut byte).ok()?;
        data.push(byte[0]);
        assert!(data.len() < 16384);
    }
    let head = String::from_utf8(data.clone())
        .unwrap()
        .to_ascii_lowercase();
    let size = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length: "))
        .map_or(0, |n| n.parse().unwrap());
    let mut body = vec![0; size];
    peer.read_exact(&mut body).ok()?;
    data.extend(body);
    Some(data)
}
/// One closed connection per request keeps the forwarder free of framing.
pub(crate) fn forward(port: u16) -> impl Fn(&[u8]) -> Vec<u8> {
    move |request| {
        let mut peer = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let split = request.windows(2).position(|w| w == b"\r\n").unwrap();
        peer.write_all(&request[..split]).unwrap();
        peer.write_all(b"\r\nConnection: close").unwrap();
        peer.write_all(&request[split..]).unwrap();
        let mut reply = Vec::new();
        peer.read_to_end(&mut reply).unwrap();
        reply
    }
}
fn capabilities() -> Vec<u8> {
    let operations = [
        "activate",
        "head",
        "append",
        "read",
        "receipt",
        "pause",
        "transition",
        "transitions",
        "stage",
        "publish",
        "checkpoint",
        "recovery",
        "cleanup",
        "retire",
    ];
    let header = serde_json::json!({"v":1,"auth":"operator","frame":FRAME,"page":PAGE,"frames":64,"header":32768,"operations":operations})
        .to_string();
    let mut reply = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        header.len() + 4
    )
    .into_bytes();
    reply.extend((header.len() as u32).to_be_bytes());
    reply.extend(header.as_bytes());
    reply
}

#[test]
fn https_requires_a_trusted_certificate_for_this_exact_address() {
    let front = Front::start("/formola", |request| {
        assert!(request.starts_with(b"POST /v1/capabilities HTTP/1.1\r\n"));
        capabilities()
    });
    let address = |host: &str, base: &str| format!("https://{host}:{}{base}", front.port);
    let relay = |host: &str, base: &str| Relay::at(&address(host, base)).unwrap();
    // The operating system does not know this certificate.
    assert_eq!(
        relay("localhost", "/formola").verify(),
        Err(Error::Untrusted)
    );
    assert_eq!(front.calls.load(Ordering::SeqCst), 0);
    front.trust();
    let trusted = relay("localhost", "/formola");
    assert_eq!(trusted.origin(), address("localhost", "/formola"));
    assert_eq!(trusted.verify(), Ok(true));
    assert_eq!(trusted.verify(), Ok(false));
    // Neither another name for the same host nor another base may stand in.
    assert_eq!(
        relay("127.0.0.1", "/formola").verify(),
        Err(Error::Untrusted)
    );
    assert_eq!(relay("localhost", "").verify(), Err(Error::Incompatible));
    assert_eq!(front.calls.load(Ordering::SeqCst), 2);
    for unpinned in [
        address("localhost", "/formola/"),
        address("LOCALHOST", "/formola"),
        format!("http://localhost:{}", front.port),
        format!("localhost:{}", front.port),
    ] {
        assert!(matches!(Relay::at(&unpinned), Err(Error::Invalid)));
    }
}

#[test]
fn https_never_follows_a_redirect_or_falls_back() {
    let elsewhere = TcpListener::bind("127.0.0.1:0").unwrap();
    elsewhere.set_nonblocking(true).unwrap();
    let port = elsewhere.local_addr().unwrap().port();
    let front = Front::start("", move |_| {
        format!("HTTP/1.1 307 Moved\r\nLocation: http://127.0.0.1:{port}/v1/capabilities\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .into_bytes()
    });
    front.trust();
    let relay = Relay::at(&format!("https://localhost:{}", front.port)).unwrap();
    assert_eq!(relay.verify(), Err(Error::Incompatible));
    assert_eq!(front.calls.load(Ordering::SeqCst), 1);
    // This listener speaks no HTTPS and must see no readable request.
    let relay = Relay::at(&format!("https://localhost:{port}")).unwrap();
    let plain = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        loop {
            if let Ok((mut peer, _)) = elsewhere.accept() {
                peer.set_nonblocking(false).unwrap();
                let mut first = [0; 5];
                peer.read_exact(&mut first).unwrap();
                peer.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").unwrap();
                return first;
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    assert_eq!(relay.verify(), Err(Error::Incompatible));
    assert_eq!(plain.join().unwrap()[0], 22, "a TLS handshake record");
    // An address without a listener is only unreachable.
    let free = TcpListener::bind("127.0.0.1:0").unwrap();
    let gone = free.local_addr().unwrap().port();
    drop(free);
    let relay = Relay::at(&format!("https://localhost:{gone}")).unwrap();
    assert_eq!(relay.verify(), Err(Error::Offline));
}

fn answer(status: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// Something stands in front of most servers. While the server restarts, or
/// when a person is not let through, that something answers in its place.
#[test]
fn a_refusal_counts_only_in_the_servers_own_words() {
    let next = Arc::new(std::sync::Mutex::new((String::new(), String::new())));
    let said = next.clone();
    let front = Front::start("", move |_| {
        let (status, body) = said.lock().unwrap().clone();
        if status.is_empty() {
            capabilities()
        } else {
            answer(&status, &body)
        }
    });
    front.trust();
    let relay = || Relay::at(&format!("https://localhost:{}", front.port)).unwrap();
    let set = |status: &str, body: &str| *next.lock().unwrap() = (status.into(), body.into());
    let page = "<html>Not now</html>";
    for (status, body, expected) in [
        ("502 Bad Gateway", page, Error::Offline),
        ("503 Unavailable", page, Error::Offline),
        (
            "503 Unavailable",
            r#"{"v":1,"error":"unknown"}"#,
            Error::Offline,
        ),
        (
            "429 Slow",
            r#"{"v":1,"error":"throttled","retryAfter":7}"#,
            Error::Throttled(7),
        ),
        (
            "429 Slow",
            r#"{"v":1,"error":"throttled"}"#,
            Error::Throttled(0),
        ),
        ("429 Slow", page, Error::Unknown),
        ("200 OK", page, Error::Incompatible),
        ("404 Missing", page, Error::Incompatible),
    ] {
        set(status, body);
        assert_eq!(relay().verify(), Err(expected), "{status} {body}");
    }
    let denied = r#"{"v":1,"error":"denied"}"#;
    let access = wire::Access::fresh([7; 32]).unwrap();
    for (status, body, op, expected) in [
        (
            "401 Signed out",
            r#"{"v":1,"error":"session"}"#,
            "head",
            Error::Authentication,
        ),
        ("403 Forbidden", denied, "head", Error::Revoked),
        (
            "403 Forbidden",
            r#"{"v":1,"error":"invitation"}"#,
            "head",
            Error::Expired,
        ),
        // Nobody was removed from a group by a page like these.
        ("403 Forbidden", page, "head", Error::Unknown),
        ("403 Forbidden", r#"["denied"]"#, "head", Error::Unknown),
        (
            "403 Forbidden",
            r#"{"v":2,"error":"denied"}"#,
            "head",
            Error::Unknown,
        ),
        ("404 Missing", page, "head", Error::Unknown),
        (
            "404 Missing",
            r#"{"v":1,"error":"absent"}"#,
            "head",
            Error::Continuity,
        ),
        (
            "409 Conflict",
            r#"{"v":1,"error":"paused"}"#,
            "head",
            Error::Waiting,
        ),
        (
            "409 Conflict",
            r#"{"v":1,"error":"stale"}"#,
            "head",
            Error::Conflict,
        ),
        (
            "409 Conflict",
            r#"{"v":1,"error":"conflict"}"#,
            "head",
            Error::Conflict,
        ),
        (
            "413 Full",
            r#"{"v":1,"error":"capacity"}"#,
            "head",
            Error::Limit,
        ),
        ("502 Bad Gateway", page, "head", Error::Unknown),
    ] {
        set("", "");
        let relay = relay();
        relay.verify().unwrap();
        set(status, body);
        let done = relay.send(&access, op, serde_json::json!({"gen":1}), &[], None);
        assert_eq!(done.err(), Some(expected), "{status} {body}");
    }
}
