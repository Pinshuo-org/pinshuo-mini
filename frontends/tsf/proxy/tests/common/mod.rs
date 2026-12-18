//! Shared parts of the proxy integration tests: a fake Gateway (a real tonic server on loopback TCP), a real `Server` (loopback TCP instead of a named pipe) and a client that speaks the wire protocol.
//! The named pipe itself (security descriptor, overlapped I/O) is not reached here; that part is tested only on Windows (`tests/winpipe.rs`).

#![allow(dead_code)]

use std::io::Write;
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use pinshuo_mini_tsf_desktop_test::fake_gateway::FakeGateway;
use pinshuo_mini_tsf_ipc::{read_frame, FromProxy, RenderState, ToProxy, PROTOCOL_VERSION};
use pinshuo_mini_tsf_proxy::server::Server;
use pinshuo_mini_tsf_proxy::transport::tcp::TcpTransport;

pub const K_N: u32 = 'n' as u32;
pub const K_I: u32 = 'i' as u32;
pub const K_H: u32 = 'h' as u32;
pub const K_A: u32 = 'a' as u32;
pub const K_O: u32 = 'o' as u32;
pub const K_SPACE: u32 = 0x20;
pub const K_ESCAPE: u32 = 0xff1b;
pub const K_PAGE_DOWN: u32 = 0xff56;
pub const K_F1: u32 = 0xffbe;
pub fn digit(n: u32) -> u32 {
    0x30 + n
}

/// Fake Gateway plus proxy server. Field order sets drop order: stop the proxy first (it releases its sessions), then the Gateway.
pub struct Harness {
    pub server: Server,
    pub proxy: SocketAddr,
    pub gateway: FakeGateway,
}

impl Harness {
    pub fn start() -> Harness {
        let gateway = FakeGateway::start(0);
        Self::start_with(gateway)
    }

    pub fn start_with(gateway: FakeGateway) -> Harness {
        let transport = TcpTransport::bind_loopback().expect("bind proxy listener");
        let proxy = transport.local_addr();
        let server = Server::start(transport, &gateway.address).expect("start proxy server");
        Harness { server, proxy, gateway }
    }

    /// Connects to the proxy and completes Hello.
    pub fn connect(&self) -> Client {
        let mut c = Client::open(self.proxy);
        c.hello();
        c
    }
}

/// A client that speaks the wire protocol (plays the DLL side).
pub struct Client {
    pub stream: TcpStream,
}

impl Client {
    pub fn open(addr: SocketAddr) -> Client {
        let stream = TcpStream::connect(addr).expect("connect to proxy");
        stream.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        stream.set_nodelay(true).unwrap();
        Client { stream }
    }

    pub fn send_raw(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).expect("write to proxy");
    }

    pub fn send(&mut self, msg: &ToProxy) {
        self.send_raw(&msg.encode());
    }

    /// Reads and decodes one frame. Returns `None` if nothing can be read (timeout, peer closed).
    pub fn try_recv(&mut self) -> Option<FromProxy> {
        let payload = read_frame(&mut self.stream).ok()?;
        FromProxy::decode(&payload)
    }

    pub fn recv(&mut self) -> FromProxy {
        self.try_recv().expect("a frame from the proxy")
    }

    pub fn hello(&mut self) {
        self.send(&ToProxy::Hello { version: PROTOCOL_VERSION, instance: 1, pid: std::process::id() });
        assert_eq!(self.recv(), FromProxy::HelloAck { version: PROTOCOL_VERSION, gateway_ok: true });
    }

    /// Sends a request, collects all effects before `KeyReply` and returns `(effects, eaten)`.
    pub fn request(&mut self, msg: &ToProxy) -> (Vec<FromProxy>, bool) {
        self.send(msg);
        let mut effects = Vec::new();
        loop {
            match self.recv() {
                FromProxy::KeyReply { eaten } => return (effects, eaten),
                other => effects.push(other),
            }
        }
    }

    pub fn key(&mut self, keysym: u32) -> (Vec<FromProxy>, bool) {
        self.request(&ToProxy::Key { keysym, mods: 0, release: false, probe: false })
    }

    pub fn probe(&mut self, keysym: u32, mods: u32) -> bool {
        let (effects, eaten) = self.request(&ToProxy::Key { keysym, mods, release: false, probe: true });
        assert!(effects.is_empty(), "a probe must not produce any effect");
        eaten
    }

    pub fn type_keys(&mut self, keys: &[u32]) {
        for &k in keys {
            let (_, eaten) = self.key(k);
            assert!(eaten, "key {k:#x} should have been eaten");
        }
    }
}

/// The last render among the effects.
pub fn last_render(effects: &[FromProxy]) -> RenderState {
    effects
        .iter()
        .rev()
        .find_map(|e| if let FromProxy::Render(r) = e { Some(r.clone()) } else { None })
        .expect("a Render effect")
}

pub fn commits(effects: &[FromProxy]) -> Vec<String> {
    effects.iter().filter_map(|e| if let FromProxy::Commit(t) = e { Some(t.clone()) } else { None }).collect()
}

/// Waits until the condition holds, for at most `secs` seconds.
pub fn wait_for(secs: u64, mut cond: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < until {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    cond()
}
