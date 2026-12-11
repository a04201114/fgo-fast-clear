//! One user-started upload to an ephemeral loopback listener. The callback commits a validated Box.
use anyhow::{bail, ensure, Context, Result};
use rustls::pki_types::PrivatePkcs8KeyDer;
use serde::{Deserialize, Serialize};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
const LIMIT: usize = 128 * 1024 * 1024;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Idle,
    Listening,
    Importing,
    Completed,
    Failed,
    Cancelled,
    TimedOut,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Status {
    pub phase: Phase,
    pub address: Option<SocketAddr>,
    pub upload_url: Option<String>,
    pub cert_pem: Option<String>,
    pub revision: Option<i64>,
    pub error: Option<String>,
}
impl Default for Status {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            address: None,
            upload_url: None,
            cert_pem: None,
            revision: None,
            error: None,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Interface {
    pub name: String,
    pub ip: IpAddr,
    pub loopback: bool,
}
#[derive(Serialize)]
pub struct Availability {
    pub manual_file: bool,
    pub selected_loopback_upload: bool,
    pub live_game_capture: bool,
    pub interfaces: Vec<Interface>,
    pub interface_error: Option<String>,
    pub loopback_error: Option<String>,
}
pub fn availability() -> Result<Availability> {
    let listed = if_addrs::get_if_addrs();
    let interface_error = listed.as_ref().err().map(ToString::to_string);
    let mut interfaces: Vec<_> = listed
        .unwrap_or_default()
        .into_iter()
        .map(|i| Interface {
            ip: i.ip(),
            loopback: i.is_loopback(),
            name: i.name,
        })
        .collect();
    interfaces.sort_by(|a, b| (&a.name, a.ip).cmp(&(&b.name, b.ip)));
    let loopback_error = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .err()
        .map(|e| e.to_string());
    Ok(Availability {
        manual_file: true,
        selected_loopback_upload: loopback_error.is_none(),
        live_game_capture: false,
        interfaces,
        loopback_error,
        interface_error,
    })
}
struct Running {
    cancel: Arc<AtomicBool>,
    active: Arc<Mutex<Option<TcpStream>>>,
    handle: JoinHandle<()>,
}
#[derive(Default)]
pub struct Bridge {
    status: Arc<Mutex<Status>>,
    running: Option<Running>,
}
impl Bridge {
    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
    pub fn start(
        &mut self,
        port: u16,
        tls: bool,
        commit: impl FnOnce(&[u8]) -> Result<i64> + Send + 'static,
    ) -> Result<Status> {
        self.start_guarded(port, tls, |data, _| commit(data))
    }
    pub fn start_guarded(
        &mut self,
        port: u16,
        tls: bool,
        commit: impl FnOnce(&[u8], &dyn Fn() -> bool) -> Result<i64> + Send + 'static,
    ) -> Result<Status> {
        self.start_for(port, tls, Duration::from_secs(300), commit)
    }
    fn start_for(
        &mut self,
        port: u16,
        tls: bool,
        ttl: Duration,
        commit: impl FnOnce(&[u8], &dyn Fn() -> bool) -> Result<i64> + Send + 'static,
    ) -> Result<Status> {
        ensure!(
            !matches!(self.status().phase, Phase::Listening | Phase::Importing),
            "import listener already running"
        );
        self.join();
        let result = self.launch(port, tls, Instant::now() + ttl, commit);
        if let Err(e) = &result {
            *self.status.lock().unwrap() = Status {
                phase: Phase::Failed,
                error: Some(e.to_string()),
                ..Status::default()
            };
        }
        result
    }
    fn launch(
        &mut self,
        port: u16,
        tls: bool,
        deadline: Instant,
        commit: impl FnOnce(&[u8], &dyn Fn() -> bool) -> Result<i64> + Send + 'static,
    ) -> Result<Status> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let (config, pem) = if tls {
            let cert =
                rcgen::generate_simple_self_signed(vec!["localhost".into(), "127.0.0.1".into()])?;
            let config = rustls::ServerConfig::builder()
                .with_no_client_auth()
                .with_single_cert(
                    vec![cert.cert.der().clone()],
                    PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()).into(),
                )?;
            (Some(Arc::new(config)), Some(cert.cert.pem()))
        } else {
            (None, None)
        };
        let path = format!("/import/{}", uuid::Uuid::new_v4());
        let scheme = if tls { "https" } else { "http" };
        let st = Status {
            phase: Phase::Listening,
            address: Some(addr),
            upload_url: Some(format!("{scheme}://{addr}{path}")),
            cert_pem: pem.clone(),
            ..Status::default()
        };
        *self.status.lock().unwrap() = st.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let active = Arc::new(Mutex::new(None::<TcpStream>));
        let stop = cancel.clone();
        let socket = active.clone();
        let status = self.status.clone();
        let handle = thread::Builder::new()
            .name("selected-box-import".into())
            .spawn(move || {
                // An absolute deadline also interrupts a blocked TLS handshake or a trickle upload.
                let valid = || !stop.load(Ordering::Acquire) && Instant::now() < deadline;
                let outcome = thread::scope(|scope| {
                    let timer = scope.spawn(|| {
                        while valid() {
                            thread::park_timeout(
                                deadline.saturating_duration_since(Instant::now()),
                            );
                        }
                        if let Some(s) = socket.lock().unwrap().as_ref() {
                            let _ = s.shutdown(Shutdown::Both);
                        }
                    });
                    let result = (|| -> Result<Option<i64>> {
                        let mut commit = Some(commit);
                        while valid() {
                            match listener.accept() {
                                Ok((stream, peer)) => {
                                    ensure!(peer.ip().is_loopback(), "non-loopback connection");
                                    stream.set_nonblocking(false)?;
                                    stream.set_read_timeout(Some(Duration::from_secs(4)))?;
                                    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
                                    *socket.lock().unwrap() = Some(stream.try_clone()?);
                                    if !valid() {
                                        break;
                                    }
                                    let mut io: Box<dyn ReadWrite> = if let Some(c) = &config {
                                        Box::new(rustls::StreamOwned::new(
                                            rustls::ServerConnection::new(c.clone())?,
                                            stream,
                                        ))
                                    } else {
                                        Box::new(stream)
                                    };
                                    let body = read_request(&mut *io, addr, &path, pem.as_deref());
                                    match body {
                                        Ok(None) => {
                                            io.finish();
                                        }
                                        Ok(Some(bytes)) => {
                                            if !valid() {
                                                break;
                                            }
                                            drop(listener);
                                            *status.lock().unwrap() = Status {
                                                phase: Phase::Importing,
                                                ..Default::default()
                                            };
                                            let r = commit.take().unwrap()(&bytes, &valid);
                                            drop(bytes);
                                            let _ = respond(
                                                &mut *io,
                                                if r.is_ok() {
                                                    "200 OK"
                                                } else {
                                                    "422 Unprocessable Entity"
                                                },
                                                "text/plain",
                                                if r.is_ok() {
                                                    b"Imported"
                                                } else {
                                                    b"Invalid Box"
                                                },
                                            );
                                            io.finish();
                                            return r.map(Some);
                                        }
                                        Err(e) => {
                                            let _ = respond(
                                                &mut *io,
                                                "400 Bad Request",
                                                "text/plain",
                                                b"Invalid upload",
                                            );
                                            io.finish();
                                            return Err(e);
                                        }
                                    }
                                    *socket.lock().unwrap() = None;
                                }
                                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                    thread::sleep(Duration::from_millis(10))
                                }
                                Err(e) => return Err(e.into()),
                            }
                        }
                        Ok(None)
                    })();
                    *socket.lock().unwrap() = None;
                    let cancelled = stop.swap(true, Ordering::AcqRel);
                    timer.thread().unpark();
                    (result, cancelled)
                });
                let (outcome, cancelled) = outcome;
                *status.lock().unwrap() = match outcome {
                    Ok(Some(rev)) => Status {
                        phase: Phase::Completed,
                        revision: Some(rev),
                        ..Status::default()
                    },
                    _ if Instant::now() >= deadline => Status {
                        phase: Phase::TimedOut,
                        ..Default::default()
                    },
                    _ if cancelled => Status {
                        phase: Phase::Cancelled,
                        ..Status::default()
                    },
                    Err(_) => Status {
                        phase: Phase::Failed,
                        error: Some("Invalid upload or connection failed".into()),
                        ..Status::default()
                    },
                    Ok(None) => Status {
                        phase: Phase::Cancelled,
                        ..Status::default()
                    },
                };
            })?;
        self.running = Some(Running {
            cancel,
            active,
            handle,
        });
        Ok(st)
    }
    fn join(&mut self) {
        if let Some(r) = self.running.take() {
            let _ = r.handle.join();
        }
    }
    pub fn stop(&mut self) -> Status {
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Release);
            if let Some(s) = r.active.lock().unwrap().as_ref() {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
        self.join();
        self.status()
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop();
    }
}
trait ReadWrite: Read + Write {
    fn finish(&mut self) {}
}
impl ReadWrite for TcpStream {}
impl ReadWrite for rustls::StreamOwned<rustls::ServerConnection, TcpStream> {
    fn finish(&mut self) {
        self.conn.send_close_notify();
        let _ = self.flush();
    }
}
fn respond(io: &mut dyn ReadWrite, code: &str, kind: &str, body: &[u8]) -> Result<()> {
    write!(io,"HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",body.len())?;
    io.write_all(body)?;
    io.flush()?;
    Ok(())
}
fn read_request(
    io: &mut dyn ReadWrite,
    addr: SocketAddr,
    path: &str,
    pem: Option<&str>,
) -> Result<Option<zeroize::Zeroizing<Vec<u8>>>> {
    let mut reader = BufReader::new(io);
    let mut buf = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !buf.ends_with(b"\r\n\r\n") {
        ensure!(
            buf.len() < 8192 && Instant::now() < deadline,
            "invalid HTTP headers"
        );
        let n = reader
            .by_ref()
            .take((8192 - buf.len()) as u64)
            .read_until(b'\n', &mut buf)?;
        ensure!(n > 0, "incomplete HTTP headers");
    }
    let mut lines = std::str::from_utf8(&buf)?.lines();
    let request = lines.next().context("missing HTTP request")?;
    let mut headers = std::collections::BTreeMap::new();
    for line in lines.filter(|l| !l.is_empty()) {
        let (k, v) = line.split_once(':').context("invalid header")?;
        ensure!(
            headers.insert(k.to_ascii_lowercase(), v.trim()).is_none(),
            "duplicate header"
        );
    }
    ensure!(
        headers.get("host") == Some(&addr.to_string().as_str())
            && !headers.contains_key("origin")
            && !headers.contains_key("transfer-encoding"),
        "invalid upload origin or framing"
    );
    if request == "GET /cert HTTP/1.1" {
        if let Some(pem) = pem {
            respond(
                reader.into_inner(),
                "200 OK",
                "application/x-pem-file",
                pem.as_bytes(),
            )?;
        } else {
            respond(
                reader.into_inner(),
                "404 Not Found",
                "text/plain",
                b"No TLS certificate",
            )?;
        }
        return Ok(None);
    }
    if request != format!("POST {path} HTTP/1.1") {
        respond(
            reader.into_inner(),
            "404 Not Found",
            "text/plain",
            b"Unknown path",
        )?;
        return Ok(None);
    }
    ensure!(
        matches!(
            headers.get("content-type"),
            Some(&"application/json" | &"application/octet-stream")
        ),
        "unsupported content type"
    );
    let count: usize = headers
        .get("content-length")
        .context("content length required")?
        .parse()?;
    ensure!((1..=LIMIT).contains(&count), "invalid upload size");
    let mut body = zeroize::Zeroizing::new(Vec::new());
    let mut block = [0u8; 16384];
    while body.len() < count {
        ensure!(Instant::now() < deadline, "upload timed out");
        let limit = (count - body.len()).min(block.len());
        let n = reader.read(&mut block[..limit])?;
        if n == 0 {
            bail!("incomplete upload");
        }
        body.extend_from_slice(&block[..n]);
    }
    Ok(Some(body))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absolute_timeout_closes_idle_and_partial_requests() {
        for slow in [false, true] {
            let mut bridge = Bridge::default();
            let addr = bridge
                .start_for(0, false, Duration::from_millis(150), |_, _| {
                    panic!("unexpected body")
                })
                .unwrap()
                .address
                .unwrap();
            let _client = slow.then(|| TcpStream::connect(addr).unwrap());
            bridge.join();
            let s = bridge.status();
            assert_eq!(s.phase, Phase::TimedOut);
            assert!(s.address.is_none() && s.upload_url.is_none() && s.cert_pem.is_none());
            assert!(TcpStream::connect(addr).is_err());
        }
    }
}
