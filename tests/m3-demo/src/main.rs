use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::Parser;
use mio::net::{TcpListener as MioTcpListener, TcpStream as MioTcpStream};
use mio::{Events, Interest, Poll, Token, Waker};
use serde::{Deserialize, Serialize};
use socket2::{Domain, Protocol, SockAddr, Socket, Type};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, Notify};

extern "C" {
    fn m3_c_helper_mix(a: i32, b: i32) -> i32;
    fn m3_c_abi_check() -> i32;
}

#[derive(Parser, Debug)]
#[command(name = "m3-demo", version = "0.1.0")]
struct Cli {
    #[arg(long, default_value_t = 3)]
    rounds: usize,
    #[arg(long, default_value = "sylixos-m3")]
    message: String,
    #[arg(long, default_value = "127.0.0.1:0")]
    bind: String,
}

#[derive(Serialize, Deserialize, Debug, PartialEq, Eq)]
struct EchoPacket {
    seq: usize,
    payload: String,
    nonce_hex: String,
    c_mix: i32,
}

#[derive(Serialize, Deserialize, Debug)]
struct DemoReport {
    status: String,
    rounds_ok: usize,
    c_abi_ok: bool,
    c_mix: i32,
    getrandom_ok: bool,
    socket2_ok: bool,
    mio_waker_ok: bool,
    mio_tcp_ok: bool,
    tokio_echo_ok: bool,
}

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{:02x}", b);
    }
    s
}

fn test_getrandom() -> Result<[u8; 16], String> {
    let mut b2 = [0u8; 32];
    let mut b3 = [0u8; 32];
    let mut b4 = [0u8; 32];
    getrandom::getrandom(&mut b2).map_err(|e| format!("getrandom 0.2 failed: {e}"))?;
    getrandom_03::fill(&mut b3).map_err(|e| format!("getrandom 0.3 failed: {e}"))?;
    getrandom_04::fill(&mut b4).map_err(|e| format!("getrandom 0.4 failed: {e}"))?;
    if b2 == [0u8; 32] || b3 == [0u8; 32] || b4 == [0u8; 32] {
        return Err("getrandom returned all zeros".into());
    }
    if b2 == b3 || b3 == b4 {
        return Err("getrandom outputs unexpectedly collided".into());
    }
    let mut out = [0u8; 16];
    out.copy_from_slice(&b4[..16]);
    Ok(out)
}

fn test_socket2() -> Result<(), String> {
    let listener = Socket::new(Domain::IPV4, Type::STREAM.nonblocking(), Some(Protocol::TCP))
        .map_err(|e| format!("socket2 listener new: {e}"))?;
    if !listener.nonblocking().map_err(|e| format!("nonblocking check: {e}"))? {
        return Err("socket2 listener is not nonblocking".into());
    }
    let bind_addr: SocketAddr = "127.0.0.1:0".parse().unwrap();
    listener
        .bind(&SockAddr::from(bind_addr))
        .map_err(|e| format!("socket2 bind: {e}"))?;
    listener.listen(16).map_err(|e| format!("socket2 listen: {e}"))?;
    let local = listener
        .local_addr()
        .map_err(|e| format!("socket2 local_addr: {e}"))?;
    let local_ip = local
        .as_socket()
        .ok_or_else(|| "socket2 local_addr not socket".to_string())?;

    let client = Socket::new(Domain::IPV4, Type::STREAM.nonblocking(), Some(Protocol::TCP))
        .map_err(|e| format!("socket2 client new: {e}"))?;
    match client.connect(&SockAddr::from(local_ip)) {
        Ok(()) => {}
        Err(e) if e.raw_os_error() == Some(libc::EINPROGRESS) || e.kind() == std::io::ErrorKind::WouldBlock => {}
        Err(e) => return Err(format!("socket2 connect: {e}")),
    }

    let std_listener: StdTcpListener = listener.into();
    std_listener
        .set_nonblocking(false)
        .map_err(|e| format!("set_nonblocking false: {e}"))?;
    let accepted_sock = {
        let s2 = Socket::from(std_listener);
        let (acc, _peer) = s2.accept4(libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC).map_err(|e| format!("accept4: {e}"))?;
        if !acc.nonblocking().map_err(|e| format!("accept4 nonblocking: {e}"))? {
            return Err("accept4 socket is not nonblocking".into());
        }
        acc
    };

    let _ = client.send(b"ping");
    let mut buf = [std::mem::MaybeUninit::uninit(); 16];
    let mut got = 0usize;
    for _ in 0..20 {
        match accepted_sock.recv(&mut buf) {
            Ok(n) if n > 0 => {
                got = n;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(format!("socket2 recv: {e}")),
            _ => break,
        }
    }
    if got != 4 {
        return Err(format!("socket2 recv expected 4 bytes, got {got}"));
    }
    Ok(())
}

fn test_mio_waker_and_tcp() -> Result<(bool, bool), String> {
    let mut poll = Poll::new().map_err(|e| format!("mio Poll::new: {e}"))?;
    let mut events = Events::with_capacity(16);
    let waker = Arc::new(
        Waker::new(poll.registry(), Token(99)).map_err(|e| format!("mio Waker::new: {e}"))?,
    );
    let waker_bg = Arc::clone(&waker);
    let handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(15));
        waker_bg.wake().unwrap();
        waker_bg.wake().unwrap();
    });

    let mut woke = false;
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        poll.poll(&mut events, Some(Duration::from_millis(500)))
            .map_err(|e| format!("mio poll waker: {e}"))?;
        for ev in events.iter() {
            if ev.token() == Token(99) && ev.is_readable() {
                woke = true;
            }
        }
        if woke {
            break;
        }
    }
    handle.join().map_err(|_| "waker thread panicked".to_string())?;
    if !woke {
        return Err("mio Waker did not trigger readable event".into());
    }

    let t0 = Instant::now();
    poll.poll(&mut events, Some(Duration::from_millis(30)))
        .map_err(|e| format!("mio poll after drain: {e}"))?;
    if !events.is_empty() {
        return Err("mio eventfd waker busy-spun after wakeup".into());
    }
    if t0.elapsed() < Duration::from_millis(15) {
        return Err("mio poll returned prematurely after waker drain".into());
    }

    let addr: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let mut listener = MioTcpListener::bind(addr).map_err(|e| format!("mio bind: {e}"))?;
    let listen_addr = listener.local_addr().map_err(|e| format!("mio local_addr: {e}"))?;
    poll.registry()
        .register(&mut listener, Token(1), Interest::READABLE)
        .map_err(|e| format!("mio register listener: {e}"))?;

    let mut client =
        MioTcpStream::connect(listen_addr).map_err(|e| format!("mio connect: {e}"))?;
    poll.registry()
        .register(&mut client, Token(2), Interest::READABLE | Interest::WRITABLE)
        .map_err(|e| format!("mio register client: {e}"))?;

    let mut server_stream: Option<MioTcpStream> = None;
    let mut sent = false;
    let mut received = Vec::new();
    let mut saw_closed = false;

    let tcp_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < tcp_deadline && !(received == b"mio-ok" && saw_closed) {
        poll.poll(&mut events, Some(Duration::from_millis(200)))
            .map_err(|e| format!("mio tcp poll: {e}"))?;
        for ev in events.iter() {
            match ev.token() {
                Token(1) => {
                    while let Ok((mut conn, _)) = listener.accept() {
                        poll.registry()
                            .register(&mut conn, Token(3), Interest::READABLE)
                            .map_err(|e| format!("mio register server conn: {e}"))?;
                        server_stream = Some(conn);
                    }
                }
                Token(2) => {
                    if !sent && ev.is_writable() {
                        match client.write_all(b"mio-ok") {
                            Ok(()) => {
                                sent = true;
                                let _ = client.shutdown(std::net::Shutdown::Write);
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                            Err(e) => return Err(format!("mio client write: {e}")),
                        }
                    }
                    if ev.is_read_closed() || ev.is_error() {
                        saw_closed = true;
                    }
                }
                Token(3) => {
                    if let Some(ref mut conn) = server_stream {
                        let mut buf = [0u8; 32];
                        loop {
                            match conn.read(&mut buf) {
                                Ok(0) => {
                                    saw_closed = true;
                                    break;
                                }
                                Ok(n) => received.extend_from_slice(&buf[..n]),
                                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                                Err(e) => return Err(format!("mio server read: {e}")),
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    if received != b"mio-ok" {
        return Err(format!("mio tcp payload mismatch: {:?}", received));
    }

    Ok((woke, true))
}

fn main() {
    let cli = Cli::parse();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime build failed");
    rt.block_on(async_main(cli));
    rt.shutdown_timeout(Duration::from_secs(2));
}

async fn async_main(cli: Cli) {

    let abi_rc = unsafe { m3_c_abi_check() };
    assert_eq!(abi_rc, 0, "C ABI check failed: {abi_rc}");
    let c_mix = unsafe { m3_c_helper_mix(17, 42) };
    assert_eq!(c_mix, (17 * 31) ^ 42);

    let nonce = test_getrandom().expect("getrandom verification failed");
    let nonce_hex = to_hex(&nonce);

    test_socket2().expect("socket2 verification failed");
    let (mio_waker_ok, mio_tcp_ok) =
        test_mio_waker_and_tcp().expect("mio verification failed");

    let listener = TcpListener::bind(&cli.bind)
        .await
        .expect("tokio TcpListener::bind failed");
    let server_addr = listener.local_addr().expect("tokio local_addr failed");

    let ready_notify = Arc::new(Notify::new());
    let ready_notify_srv = Arc::clone(&ready_notify);
    let (tx, mut rx) = mpsc::channel::<usize>(16);
    let (done_tx, done_rx) = oneshot::channel::<()>();

    let rounds = cli.rounds;
    let server_handle = tokio::spawn(async move {
        ready_notify_srv.notify_one();
        let (mut socket, _) = listener.accept().await.expect("tokio accept failed");
        for _ in 0..rounds {
            let mut len_buf = [0u8; 4];
            socket.read_exact(&mut len_buf).await.expect("server read len");
            let frame_len = u32::from_be_bytes(len_buf) as usize;
            let mut payload = vec![0u8; frame_len];
            socket.read_exact(&mut payload).await.expect("server read body");
            let pkt: EchoPacket =
                serde_json::from_slice(&payload).expect("server json deserialize");
            tx.send(pkt.seq).await.expect("mpsc send");
            socket.write_all(&len_buf).await.expect("server write len");
            socket.write_all(&payload).await.expect("server write body");
        }
        let _ = done_tx.send(());
    });

    ready_notify.notified().await;
    tokio::time::sleep(Duration::from_millis(10)).await;

    let mut client = tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(server_addr))
        .await
        .expect("tokio connect timeout")
        .expect("tokio connect failed");

    let mut rounds_ok = 0usize;
    for seq in 0..cli.rounds {
        let pkt = EchoPacket {
            seq,
            payload: cli.message.clone(),
            nonce_hex: nonce_hex.clone(),
            c_mix,
        };
        let encoded = serde_json::to_vec(&pkt).expect("client json serialize");
        let len_buf = (encoded.len() as u32).to_be_bytes();
        client.write_all(&len_buf).await.expect("client write len");
        client.write_all(&encoded).await.expect("client write body");

        let mut rlen_buf = [0u8; 4];
        tokio::time::timeout(Duration::from_secs(3), client.read_exact(&mut rlen_buf))
            .await
            .expect("client read len timeout")
            .expect("client read len");
        let rlen = u32::from_be_bytes(rlen_buf) as usize;
        let mut rbuf = vec![0u8; rlen];
        tokio::time::timeout(Duration::from_secs(3), client.read_exact(&mut rbuf))
            .await
            .expect("client read body timeout")
            .expect("client read body");
        let decoded: EchoPacket =
            serde_json::from_slice(&rbuf).expect("client json deserialize");
        assert_eq!(decoded, pkt);
        rounds_ok += 1;
    }

    done_rx.await.expect("oneshot wait");
    server_handle.await.expect("server join");

    let mut seqs = Vec::new();
    while let Ok(seq) = rx.try_recv() {
        seqs.push(seq);
    }
    assert_eq!(seqs.len(), cli.rounds);

    let report = DemoReport {
        status: "ok".into(),
        rounds_ok,
        c_abi_ok: abi_rc == 0,
        c_mix,
        getrandom_ok: true,
        socket2_ok: true,
        mio_waker_ok,
        mio_tcp_ok,
        tokio_echo_ok: rounds_ok == cli.rounds,
    };

    let json_out = serde_json::to_string_pretty(&report).expect("report serialize");
    let roundtrip: DemoReport = serde_json::from_str(&json_out).expect("report roundtrip");
    assert_eq!(roundtrip.status, "ok");
    println!("{json_out}");
}
