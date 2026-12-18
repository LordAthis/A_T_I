use crate::base::state::*;
use std::io::{self, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const DISCOVERY_PORT: u16 = 45678;

pub const BENCH_PORT: u16 = 45679;

pub fn local_ip() -> Option<IpAddr> {
    // UDP "connect" nem küld csomagot, csak kiválasztja a kimenő interfészt.
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:9").ok()?;
    sock.local_addr().ok().map(|a| a.ip())
}

// ---------------------------------------------------------------------------
// LAN sebességmérés, port/tűzfal ellenőrzés
// ---------------------------------------------------------------------------

pub fn lan_server(state: &Arc<Mutex<SharedState>>, stop: &Arc<AtomicBool>) {
    log_msg(
        &state,
        format!(
            "Szerver figyel a {} porton (UDP felderítés: {})...",
            BENCH_PORT, DISCOVERY_PORT
        ),
    );
    if let Some(ip) = local_ip() {
        log_msg(
            &state,
            format!("A szerver IP-címe: {} (ezt add meg a kliensen)", ip),
        );
    }
    let stop_udp = Arc::clone(&stop);
    thread::spawn(move || {
        if let Ok(udp) = UdpSocket::bind(format!("0.0.0.0:{}", DISCOVERY_PORT)) {
            let _ = udp.set_read_timeout(Some(Duration::from_millis(500)));
            let mut buf = [0u8; 64];
            while !stop_udp.load(Ordering::SeqCst) {
                if let Ok((len, src)) = udp.recv_from(&mut buf) {
                    if &buf[..len] == b"ALLTESTS_DISCOVER" {
                        let _ = udp.send_to(b"ALLTESTS_HERE", src);
                    }
                }
            }
        }
    });
    let listener = match TcpListener::bind(format!("0.0.0.0:{}", BENCH_PORT)) {
        Ok(l) => l,
        Err(e) => {
            log_msg(&state, format!("TŰZFAL / PORT HIBA: {}", e));
            return;
        }
    };
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::SeqCst) {
        if let Ok((mut stream, addr)) = listener.accept() {
            let _ = stream.set_nonblocking(false);
            log_msg(&state, format!("Kliens csatlakozott: {}", addr));
            let total = 64 * 1024 * 1024usize;
            let mut buf = vec![0u8; 65536];
            let mut rx = 0;
            let st_rx = Instant::now();
            while rx < total {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => rx += n,
                }
            }
            let rx_spd = (rx as f64 / 1048576.0) / st_rx.elapsed().as_secs_f64();
            let chunk = vec![0xEEu8; 65536];
            let mut tx = 0;
            let st_tx = Instant::now();
            while tx < total {
                match stream.write(&chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => tx += n,
                }
            }
            let tx_spd = (tx as f64 / 1048576.0) / st_tx.elapsed().as_secs_f64();
            log_msg(
                &state,
                format!(
                    "Mérés kész ({}) -> Fogadás: {:.2} MB/s | Küldés: {:.2} MB/s",
                    addr, rx_spd, tx_spd
                ),
            );
        }
        thread::sleep(Duration::from_millis(100));
    }
}

pub fn lan_client(state: &Arc<Mutex<SharedState>>, manual_ip: &str) {
    let mut target: Option<IpAddr> = manual_ip.parse().ok();
    if target.is_none() {
        if let Ok(udp) = UdpSocket::bind("0.0.0.0:0") {
            let _ = udp.set_broadcast(true);
            let _ = udp.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = udp.send_to(
                b"ALLTESTS_DISCOVER",
                format!("255.255.255.255:{}", DISCOVERY_PORT),
            );
            let mut buf = [0u8; 64];
            if let Ok((len, src)) = udp.recv_from(&mut buf) {
                if &buf[..len] == b"ALLTESTS_HERE" {
                    target = Some(src.ip());
                }
            }
        }
    }
    let ip = match target {
        Some(i) => i,
        None => {
            log_msg(
                &state,
                "[HIBA] Nem található szerver (Tűzfal blokkolhatja az UDP felderítést).",
            );
            return;
        }
    };
    let addr = SocketAddr::new(ip, BENCH_PORT);
    let p_start = Instant::now();
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_secs(4)) {
        Ok(s) => s,
        Err(e) => {
            log_msg(
                &state,
                format!(
                    "[TŰZFAL / ÁTJÁRÓ HIBA] TCP {} port elérhetetlen: {}",
                    BENCH_PORT, e
                ),
            );
            return;
        }
    };
    let ping_ms = p_start.elapsed().as_secs_f64() * 1000.0;
    let total = 64 * 1024 * 1024usize;
    let chunk = vec![0xAAu8; 65536];
    let st_tx = Instant::now();
    let mut tx = 0;
    while tx < total {
        match stream.write(&chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => tx += n,
        }
    }
    let tx_spd = (tx as f64 / 1048576.0) / st_tx.elapsed().as_secs_f64();
    let mut rbuf = vec![0u8; 65536];
    let st_rx = Instant::now();
    let mut rx = 0;
    while rx < total {
        match stream.read(&mut rbuf) {
            Ok(0) | Err(_) => break,
            Ok(n) => rx += n,
        }
    }
    let rx_spd = (rx as f64 / 1048576.0) / st_rx.elapsed().as_secs_f64();
    log_msg(
        &state,
        format!(
            "EREDMÉNY ({} | Ping: {:.2} ms) -> Küldés: {:.2} MB/s | Fogadás: {:.2} MB/s",
            ip, ping_ms, tx_spd, rx_spd
        ),
    );
}

pub fn port_scan(state: &Arc<Mutex<SharedState>>, host: &str) {
    for (p, name) in [
        (22, "SSH"),
        (80, "HTTP"),
        (443, "HTTPS"),
        (445, "SMB"),
        (3389, "RDP"),
        (BENCH_PORT, "a_t_i Bench"),
    ] {
        if let Ok(addr) = format!("{}:{}", host, p).parse::<SocketAddr>() {
            let res = match TcpStream::connect_timeout(&addr, Duration::from_millis(700)) {
                Ok(_) => "[NYITVA] Elérhető".to_string(),
                Err(e) => match e.kind() {
                    io::ErrorKind::TimedOut => {
                        "[BLOKKOLVA] Tűzfal / Átjáró hiba (Timeout)".to_string()
                    }
                    io::ErrorKind::ConnectionRefused => {
                        "[ZÁRVA] Gép elérhető, szolgáltatás nem fut".to_string()
                    }
                    _ => format!("[HIBA] {}", e),
                },
            };
            log_msg(&state, format!("Port {:<5} ({:<14}) -> {}", p, name, res));
        } else {
            log_msg(
                &state,
                format!("[HIBA] '{}' nem érvényes IP-cím (pl. 192.168.1.1).", host),
            );
            return;
        }
    }
}
