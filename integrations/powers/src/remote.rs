//! Private, opt-in device endpoint. Only the isolated device host may link
//! this feature. The CLI has no network setup, key loader or fallback.
use crate::{Broker, Channel, Error, Profile, Result, Stop, broker::now, serve, wire};
use formola_store::Workspace;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection,
    client::{Resumption, WebPkiServerVerifier, danger::ServerCertVerifier},
    crypto::aws_lc_rs::default_provider,
    pki_types::{CertificateDer, CertificateRevocationListDer, ServerName, UnixTime},
    server::{NoServerSessionStorage, WebPkiClientVerifier, danger::ClientCertVerifier},
    sign::{CertifiedKey, SingleCertAndKey},
    version::TLS13,
};
use std::{
    io::{self, Read, Write},
    net::{Shutdown, SocketAddrV4, TcpListener, TcpStream},
    os::unix::net::UnixStream,
    sync::Arc,
    thread,
    time::Duration,
};

type Leaf = CertificateDer<'static>;
fn deny<T>(_: T) -> Error {
    Error::Denied
}

/// One independently authenticated pairing. Direct signed leaves only.
/// The host supplies current, dedicated trust material. Never load defaults.
#[derive(Clone)]
pub struct Pairing {
    address: SocketAddrV4,
    dns: ServerName<'static>,
    server: Leaf,
    client: Leaf,
    servers: Arc<WebPkiServerVerifier>,
    clients: Arc<dyn ClientCertVerifier>,
}

impl Pairing {
    pub fn verify(
        address: SocketAddrV4,
        dns: String,
        root: Leaf,
        crl: CertificateRevocationListDer<'static>,
        server: Leaf,
        client: Leaf,
    ) -> Result<Self> {
        // Keep the pre-release build on loopback until the operator trust,
        // credential, independent isolation and network gates have passed.
        if !address.ip().is_loopback()
            || address.port() == 0
            || client == server
            || [&root, &server, &client].iter().any(|c| c.len() > 16384)
            || crl.len() > 1_048_576
        {
            return Err(Error::Denied);
        }
        let dns = ServerName::try_from(dns).map_err(deny)?;
        if !matches!(dns, ServerName::DnsName(_)) {
            return Err(Error::Denied);
        }
        let mut roots = RootCertStore::empty();
        roots.add(root).map_err(deny)?;
        let roots = Arc::new(roots);
        let provider = Arc::new(default_provider());
        let servers = WebPkiServerVerifier::builder_with_provider(roots.clone(), provider.clone())
            .with_crls([crl.clone()])
            .enforce_revocation_expiration()
            .build()
            .map_err(deny)?;
        let clients = WebPkiClientVerifier::builder_with_provider(roots, provider)
            .with_crls([crl])
            .enforce_revocation_expiration()
            .build()
            .map_err(deny)?;
        let pair = Self {
            address,
            dns,
            server,
            client,
            servers,
            clients,
        };
        pair.current()?;
        Ok(pair)
    }

    /// Use as the peer in an exact trusted preview. Binds both pins, the
    /// device address and DNS name without persisting a reusable credential.
    pub fn identity(&self) -> String {
        format!(
            "{} {} {} {}",
            self.address,
            self.dns.to_str(),
            wire::hash(&self.server),
            wire::hash(&self.client)
        )
    }

    fn current(&self) -> Result<()> {
        self.valid_at(UnixTime::now())
    }
    fn valid_at(&self, t: UnixTime) -> Result<()> {
        self.clients
            .verify_client_cert(&self.client, &[], t)
            .map_err(deny)?;
        self.servers
            .verify_server_cert(&self.server, &[], &self.dns, &[], t)
            .map_err(deny)?;
        Ok(())
    }

    fn config(&self, key: CertifiedKey) -> Result<Arc<ServerConfig>> {
        self.current()?;
        if key.cert.as_slice() != std::slice::from_ref(&self.server) {
            return Err(Error::Denied);
        }
        key.keys_match().map_err(deny)?;
        let mut c = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_protocol_versions(&[&TLS13])
            .map_err(deny)?
            .with_client_cert_verifier(self.clients.clone())
            .with_cert_resolver(Arc::new(SingleCertAndKey::from(key)));
        c.send_tls13_tickets = 0;
        c.max_early_data_size = 0;
        c.session_storage = Arc::new(NoServerSessionStorage {});
        Ok(Arc::new(c))
    }

    fn connect_config(&self, key: CertifiedKey) -> Result<ClientConnection> {
        self.current()?;
        if key.cert.as_slice() != std::slice::from_ref(&self.client) {
            return Err(Error::Denied);
        }
        key.keys_match().map_err(deny)?;
        let mut c = ClientConfig::builder_with_provider(Arc::new(default_provider()))
            .with_protocol_versions(&[&TLS13])
            .map_err(deny)?
            .with_webpki_verifier(self.servers.clone())
            .with_client_cert_resolver(Arc::new(SingleCertAndKey::from(key)));
        c.resumption = Resumption::disabled();
        c.enable_early_data = false;
        ClientConnection::new(Arc::new(c), self.dns.clone()).map_err(deny)
    }

    /// Trusted device entry point. The controller retains a Stop handle.
    /// The accepted channel consumes the grant even on peer disconnect.
    pub fn listen(
        self,
        key: CertifiedKey,
        w: &mut Workspace,
        b: Broker,
        controller: &mut impl Channel,
    ) -> Result<()> {
        if b.profile() != Profile::Machine || b.peer() != self.identity() {
            return Err(Error::Denied);
        }
        b.unchanged(w, &|| !b.active())?;
        // Require credentials covering the entire grant. A credential that
        // could lapse while a local transaction commits is ineligible.
        self.valid_at(UnixTime::since_unix_epoch(Duration::from_secs(
            b.expires_at().saturating_add(1),
        )))?;
        let config = self.config(key)?;
        if !b.active() {
            return Err(Error::Denied);
        }
        let listener = TcpListener::bind(self.address)?;
        listener.set_nonblocking(true)?;
        let mut failures = 0;
        let (mut connection, mut socket) = loop {
            b.check(w)?;
            self.current()?;
            let mut socket = match listener.accept() {
                Ok((socket, _)) => socket,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    wait_ready(&mut [PollFd::new(&listener, PollFlags::IN)], b.deadline())?;
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            let mut tls = ServerConnection::new(config.clone()).map_err(deny)?;
            tls.set_buffer_limit(Some(65536));
            socket.set_nonblocking(true)?;
            let deadline = now() + Duration::from_secs(5);
            let admitted = (|| -> Result<()> {
                while tls.is_handshaking() {
                    if !b.active() || now() >= deadline {
                        return Err(Error::Timeout);
                    }
                    match tls.complete_io(&mut socket) {
                        Ok((0, 0)) => return Err(Error::Denied),
                        Ok(_) => {}
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => pause(),
                        Err(e) => return Err(e.into()),
                    }
                }
                if tls.peer_certificates() != Some(std::slice::from_ref(&self.client))
                    || tls.server_name() != Some(self.dns.to_str().as_ref())
                {
                    return Err(Error::Denied);
                }
                self.current()
            })();
            if admitted.is_ok() {
                break (tls, socket);
            }
            failures += 1;
            if failures >= 3 {
                return Err(Error::Denied);
            }
        };
        drop(listener);
        b.unchanged(w, &|| !b.active())?;
        let (server, mut pipe) = UnixStream::pair()?;
        let stop = b.stop_handle();
        let deadline = b.deadline();
        thread::scope(|threads| {
            let pump = threads.spawn(|| {
                let res = self.forward(&mut connection, &mut socket, &mut pipe, &stop, deadline);
                stop.revoke();
                let _ = pipe.shutdown(Shutdown::Both);
                let _ = socket.shutdown(Shutdown::Both);
                res
            });
            let result = serve(w, b, server, controller);
            stop.revoke();
            result.and(pump.join().map_err(|_| Error::Unavailable)?)
        })
    }

    fn forward(
        &self,
        tls: &mut ServerConnection,
        socket: &mut TcpStream,
        pipe: &mut UnixStream,
        stop: &Stop,
        deadline: Duration,
    ) -> Result<()> {
        let mut bytes = [0u8; 16384];
        pipe.set_nonblocking(true)?;
        let mut total = 0;
        let mut encrypted = 0;
        let mut checked = UnixTime::now();
        self.current()?;
        while !stop.stopped() && now() < deadline {
            if checked != UnixTime::now() {
                self.current()?;
                checked = UnixTime::now();
            }
            let mut progress = false;
            if tls.wants_read()
                && let Some(n) = nonblocking(tls.read_tls(socket))?
            {
                if n == 0 {
                    return Ok(());
                }
                encrypted += n;
                if encrypted > 1_048_576 {
                    return Err(Error::Limit);
                }
                tls.process_new_packets().map_err(deny)?;
                progress = true;
            }
            if let Some(n) = nonblocking(tls.reader().read(&mut bytes))? {
                if n == 0 {
                    return Ok(());
                }
                total += n;
                if total > Profile::Machine.total_limit() {
                    return Err(Error::Limit);
                }
                self.current()?;
                if stop.stopped() || now() >= deadline {
                    return Err(Error::Denied);
                }
                pipe.write_all(&bytes[..n])?;
                progress = true;
            }
            if !tls.wants_write()
                && let Some(n) = nonblocking(pipe.read(&mut bytes))?
            {
                if n == 0 {
                    return Ok(());
                }
                total += n;
                if total > Profile::Machine.total_limit() {
                    return Err(Error::Limit);
                }
                tls.writer().write_all(&bytes[..n])?;
                progress = true;
            }
            if tls.wants_write() {
                self.current()?;
                if stop.stopped() || now() >= deadline {
                    return Err(Error::Denied);
                }
                if let Some(n) = nonblocking(tls.write_tls(socket))? {
                    if n == 0 {
                        return Err(Error::Unavailable);
                    }
                    progress = true;
                }
            }
            if !progress {
                let writing = tls.wants_write();
                let peer = if writing {
                    PollFlags::OUT
                } else {
                    PollFlags::IN
                };
                let local = if writing {
                    PollFlags::empty()
                } else {
                    PollFlags::IN
                };
                wait_ready(
                    &mut [PollFd::new(&*socket, peer), PollFd::new(&*pipe, local)],
                    deadline,
                )?;
            }
        }
        Ok(())
    }

    /// The loopback integration consumer checks the actual peer leaf after
    /// hostname, chain and revocation verification and before the first byte.
    pub fn connect(self, key: CertifiedKey) -> Result<Client> {
        let mut tls = self.connect_config(key)?;
        let deadline = now() + Duration::from_secs(5);
        let mut socket = TcpStream::connect_timeout(&self.address.into(), Duration::from_secs(5))?;
        socket.set_nonblocking(true)?;
        while tls.is_handshaking() || tls.wants_write() {
            if now() >= deadline {
                return Err(Error::Timeout);
            }
            match tls.complete_io(&mut socket) {
                Ok((0, 0)) => return Err(Error::Denied),
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => pause(),
                Err(e) => return Err(e.into()),
            }
        }
        if tls.peer_certificates() != Some(std::slice::from_ref(&self.server)) {
            return Err(Error::Denied);
        }
        self.current()?;
        Ok(Client {
            pair: self,
            socket,
            tls,
            hello: false,
        })
    }
}

// Wake on admission, TLS traffic, broker shutdown or the next time check.
// Quiet sessions need no ten-millisecond database or certificate polling.
fn wait_ready(fds: &mut [PollFd<'_>], deadline: Duration) -> Result<()> {
    let wait = deadline.saturating_sub(now()).min(Duration::from_secs(1));
    let timeout = Timespec {
        tv_sec: wait.as_secs() as _,
        tv_nsec: wait.subsec_nanos() as _,
    };
    poll(fds, Some(&timeout)).map_err(|_| Error::Unavailable)?;
    Ok(())
}

fn nonblocking<T>(r: io::Result<T>) -> Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(e.into()),
    }
}
fn pause() {
    thread::sleep(Duration::from_millis(10))
}

pub struct Client {
    pair: Pairing,
    socket: TcpStream,
    tls: ClientConnection,
    hello: bool,
}
impl Client {
    /// No automatic replay on an incomplete response. Discard failed clients.
    pub fn request(&mut self, p: &serde_json::Value) -> Result<serde_json::Value> {
        let method = wire::request(p, false)?;
        if (!self.hello && method != "hello") || method == "cancel" {
            return Err(Error::Denied);
        }
        self.pair.current()?;
        let mut data = serde_json::to_vec(p).map_err(deny)?;
        data.push(b'\n');
        if data.len() > Profile::Machine.frame_limit() {
            return Err(Error::Limit);
        }
        self.tls.writer().write_all(&data)?;
        let reply = self.exchange(p).map_err(|_| {
            let _ = self.socket.shutdown(Shutdown::Both);
            Error::Uncertain
        })?;
        if method == "hello" {
            let schema = &reply["result"]["schema"];
            if schema["id"] != "urn:formola:machine:v1"
                || schema["sha256"] != wire::hash(wire::SCHEMA)
            {
                return Err(Error::Incompatible);
            }
            self.hello = true
        }
        Ok(reply)
    }
    fn exchange(&mut self, p: &serde_json::Value) -> Result<serde_json::Value> {
        let deadline = now() + Duration::from_secs(5);
        let mut data = Vec::new();
        let mut bytes = [0u8; 16384];
        while now() < deadline {
            if self.tls.wants_write() {
                self.pair.current()?;
                nonblocking(self.tls.write_tls(&mut self.socket))?;
            }
            if self.tls.wants_read()
                && let Some(n) = nonblocking(self.tls.read_tls(&mut self.socket))?
            {
                if n == 0 {
                    return Err(Error::Uncertain);
                }
                self.tls.process_new_packets().map_err(deny)?;
            }
            if let Some(n) = nonblocking(self.tls.reader().read(&mut bytes))? {
                if n == 0 {
                    return Err(Error::Uncertain);
                }
                data.extend_from_slice(&bytes[..n]);
                if data.len() > Profile::Machine.frame_limit() {
                    return Err(Error::Limit);
                }
                if data.ends_with(b"\n") {
                    self.pair.current()?;
                    let reply = formola_protocol::decode(&data).map_err(deny)?;
                    if reply["v"] != 1
                        || reply["id"] != p["id"]
                        || reply.get("result").is_some() == reply.get("error").is_some()
                    {
                        return Err(Error::Invalid);
                    }
                    return Ok(reply);
                }
            }
            pause()
        }
        Err(Error::Timeout)
    }
}
