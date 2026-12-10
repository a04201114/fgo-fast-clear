#[path = "support/mod.rs"]
#[allow(dead_code)]
mod support;
use fgo_application::*;
use fgo_domain::Field;
use fgo_local_bridge::Phase;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    time::{Duration, Instant},
};
use support::{import_fixture, Fixtures, TempDb};

fn selection(region: Region) -> ImportSelection {
    ImportSelection {
        region,
        profile: "local box".into(),
        format: Format::Toplogin,
        user_index: None,
    }
}
fn setup(regions: &[Region]) -> (TempDb, Backend) {
    let db = TempDb::new();
    let mut b = Backend::open(&db.0).unwrap();
    for &r in regions {
        b.refresh(&Fixtures::default(), r).unwrap();
    }
    (db, b)
}
fn upload(st: &ImportStatus, data: &[u8]) -> String {
    let addr = st.address.unwrap();
    let mut client = TcpStream::connect(addr).unwrap();
    let path = st
        .upload_url
        .as_ref()
        .unwrap()
        .split_once("/import/")
        .unwrap()
        .1;
    write!(client,"POST /import/{path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",data.len()).unwrap();
    client.write_all(data).unwrap();
    let mut response = String::new();
    client.read_to_string(&mut response).unwrap();
    response
}
fn settle(bridge: &Bridge) -> ImportStatus {
    let until = Instant::now() + Duration::from_secs(4);
    loop {
        let s = bridge.status();
        if !matches!(s.phase, Phase::Listening | Phase::Importing) {
            return s;
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
}
#[test]
fn five_selected_offline_exports_commit_from_file_and_one_shot_http() {
    let (db, b) = setup(&Region::ALL);
    let mut bridge = Bridge::default();
    for (i, r) in Region::ALL.into_iter().enumerate() {
        let input = import_fixture(&format!("selected-{}.json", r.code()));
        let selection = selection(r);
        let id = b.import_selected(&selection, &input).unwrap();
        let st = start_importer(
            &mut bridge,
            db.0.clone(),
            StartInput {
                selection: selection.clone(),
                port: 0,
                tls: false,
            },
        )
        .unwrap();
        assert!(st.address.unwrap().ip().is_loopback());
        assert!(upload(&st, &input).starts_with("HTTP/1.1 200"));
        let done = settle(&bridge);
        assert_eq!(done.phase, Phase::Completed);
        assert!(done.revision.unwrap() > id);
        assert!(done.upload_url.is_none());
        assert!(TcpStream::connect(st.address.unwrap()).is_err());
        let out = b.store.player(r, "local box").unwrap().unwrap();
        assert_eq!(out.coins[&101], Field::Actual(120));
        assert_eq!(out.items[&1], Field::Actual(i as u64));
        assert_eq!(out.servants.len(), 1);
    }
}
#[test]
fn malformed_or_mismatched_upload_never_commits_and_releases_port() {
    let (db, b) = setup(&[Region::JP]);
    let mut bridge = Bridge::default();
    let st = start_importer(
        &mut bridge,
        db.0.clone(),
        StartInput {
            selection: selection(Region::JP),
            port: 0,
            tls: false,
        },
    )
    .unwrap();
    assert!(upload(&st, &import_fixture("selected-KR.json")).starts_with("HTTP/1.1 422"));
    assert_eq!(settle(&bridge).phase, Phase::Failed);
    assert!(b.store.player(Region::JP, "local box").unwrap().is_none());
    assert!(TcpStream::connect(st.address.unwrap()).is_err());
    let mut data: serde_json::Value =
        serde_json::from_slice(&import_fixture("selected-JP.json")).unwrap();
    data["response"][0]["resCode"] = "99".into();
    assert!(b
        .import_selected(&selection(Region::JP), &serde_json::to_vec(&data).unwrap())
        .is_err());
}
#[test]
fn duplicate_start_busy_port_cancel_restart_and_status() {
    let (db, _) = setup(&[Region::NA]);
    let mut bridge = Bridge::default();
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = occupied.local_addr().unwrap();
    let start = |bridge: &mut Bridge, port| {
        start_importer(
            bridge,
            db.0.clone(),
            StartInput {
                selection: selection(Region::NA),
                port,
                tls: false,
            },
        )
    };
    assert!(start(&mut bridge, addr.port()).is_err());
    assert_eq!(bridge.status().phase, Phase::Failed);
    drop(occupied);
    let st = start(&mut bridge, addr.port()).unwrap();
    assert!(start(&mut bridge, 0).is_err());
    assert_eq!(bridge.status().address, st.address);
    let mut slow = TcpStream::connect(addr).unwrap();
    slow.write_all(b"POST ").unwrap();
    assert_eq!(bridge.stop().phase, Phase::Cancelled);
    drop(slow);
    assert_eq!(start(&mut bridge, addr.port()).unwrap().address, Some(addr));
    assert_eq!(bridge.stop().phase, Phase::Cancelled);
    let _free = TcpListener::bind(addr).unwrap();
    let capabilities = import_availability().unwrap();
    assert!(
        capabilities.manual_file
            && capabilities.selected_loopback_upload
            && !capabilities.live_game_capture
    );
}
#[test]
fn local_tls_serves_only_its_own_public_certificate() {
    use rustls::{
        pki_types::{pem::PemObject, CertificateDer},
        ClientConfig, ClientConnection, RootCertStore, StreamOwned,
    };
    let mut bridge = Bridge::default();
    let st = bridge.start(0, true, |_| Ok(1)).unwrap();
    let addr: SocketAddr = st.address.unwrap();
    let pem = st.cert_pem.unwrap();
    let cert = CertificateDer::from_pem_slice(pem.as_bytes()).unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(cert).unwrap();
    let config = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let conn = ClientConnection::new(std::sync::Arc::new(config), "localhost".try_into().unwrap())
        .unwrap();
    let mut tls = StreamOwned::new(conn, TcpStream::connect(addr).unwrap());
    write!(tls, "GET /cert HTTP/1.1\r\nHost: {addr}\r\n\r\n").unwrap();
    tls.flush().unwrap();
    let mut reply = String::new();
    let r = tls.read_to_string(&mut reply);
    assert!(r.is_ok() || r.unwrap_err().kind() == std::io::ErrorKind::UnexpectedEof);
    assert!(reply.starts_with("HTTP/1.1 200 OK"));
    assert_eq!(reply.split_once("\r\n\r\n").unwrap().1, pem);
    assert_eq!(bridge.status().phase, Phase::Listening);
    bridge.stop();
}
