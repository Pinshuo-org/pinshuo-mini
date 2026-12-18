//! Integration tests for the Windows named pipe server (`winpipe`): a real pipe, a real `Server` and a fake Gateway (real tonic) on loopback TCP.
//! Compiled only on Windows. The Linux behavior tests (`behavior.rs`) use TCP loopback and cannot reach the security settings and pipe semantics covered here.
//!
//! **Status: runs natively and passes on GitHub Actions `windows-latest` (Windows Server, built-in Administrator account); not yet run on a desktop edition of Windows.**
//! The first run had a single failure: the test treated `LA`, the SDDL abbreviation for the RID 500 account, as an error. Fixed.
//!
//! Each test uses a unique pipe name (`\\.\pipe\pinshuo-mini-tsf-test-<pid>-<nanos>-<seq>`) and never touches the real
//! `\\.\pipe\pinshuo-mini-tsf-<SID>`. The one exception is the single-instance mutex: its name is hard-coded in `SingleInstance::acquire`
//! and cannot be isolated, so that test is `#[ignore]` by default; see the end of the file.
//!
//! Run (on Windows): `winpipe-<hash>.exe --test-threads=4`; add `--nocapture` to see the DACL's SDDL and the "INCONCLUSIVE" notes.
#![cfg(windows)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::wait_for;
use pinshuo_mini_tsf_desktop_test::fake_gateway::FakeGateway;
use pinshuo_mini_tsf_ipc::{FromProxy, RenderState, ToProxy, MAX_FRAME_PAYLOAD, PROTOCOL_VERSION};
use pinshuo_mini_tsf_proxy::server::Server;
use pinshuo_mini_tsf_proxy::winpipe::{current_user_sid, PipeListener, SingleInstance};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT};
use windows::Win32::Security::{DACL_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION, OBJECT_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_MODE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows::Win32::System::Pipes::{CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT};
use windows::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

const KEY_N: u32 = 'n' as u32;
const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_PIPE_BUSY: u32 = 231;

// ------------------------------------------------------------------ helpers

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Assertion with an explanation; panics on failure.
fn check(ok: bool, what: &str) {
    assert!(ok, "CHECK FAILED: {what}");
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn unique_pipe_name() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!(r"\\.\pipe\pinshuo-mini-tsf-test-{}-{}-{}", std::process::id(), nanos, COUNTER.fetch_add(1, Ordering::SeqCst))
}

/// Watchdog: if a test hangs (e.g. `Server::stop` deadlocks), the whole process exits with 99 and an explanation, so no stuck process is left on win01.
struct Watchdog(Arc<AtomicBool>);

impl Watchdog {
    fn new(what: &str, secs: u64) -> Watchdog {
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        let what = what.to_string();
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(secs);
            while Instant::now() < until {
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            eprintln!("WATCHDOG: test '{what}' did not finish in {secs}s; exiting with code 99");
            std::process::exit(99);
        });
        Watchdog(done)
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

// ------------------------------------------------------------------ pipe client (overlapped I/O, with timeouts)

#[derive(Debug, PartialEq, Eq)]
enum ReadEnd {
    Timeout,
    Closed,
}

struct Pipe {
    h: HANDLE,
    read_ev: HANDLE,
    write_ev: HANDLE,
}

impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.h);
            let _ = CloseHandle(self.read_ev);
            let _ = CloseHandle(self.write_ev);
        }
    }
}

/// Opens the pipe; when `identification` is true, passes SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION like the DLL's `connect_to_proxy`.
/// Returns the Win32 error code on failure.
fn open_raw(name: &str, identification: bool) -> Result<HANDLE, u32> {
    let w = wide(name);
    let mut flags = FILE_FLAG_OVERLAPPED;
    if identification {
        flags |= SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION;
    }
    unsafe { CreateFileW(PCWSTR(w.as_ptr()), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_MODE(0), None, OPEN_EXISTING, flags, None) }
        .map_err(|e| (e.code().0 as u32) & 0xffff)
}

impl Pipe {
    fn from_handle(h: HANDLE) -> Pipe {
        unsafe {
            let read_ev = CreateEventW(None, true, false, PCWSTR::null()).expect("CreateEvent");
            let write_ev = CreateEventW(None, true, false, PCWSTR::null()).expect("CreateEvent");
            Pipe { h, read_ev, write_ev }
        }
    }

    /// Connects, retrying for a few seconds while the pipe is busy (the moment two instances hand over) or not yet created.
    fn connect(name: &str, identification: bool) -> Result<Pipe, u32> {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            match open_raw(name, identification) {
                Ok(h) => return Ok(Pipe::from_handle(h)),
                Err(e) if (e == ERROR_PIPE_BUSY || e == ERROR_FILE_NOT_FOUND) && Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(e),
            }
        }
    }

    fn write_all(&self, mut data: &[u8]) -> bool {
        while !data.is_empty() {
            let mut ov = OVERLAPPED { hEvent: self.write_ev, ..Default::default() };
            let mut n = 0u32;
            unsafe {
                let _ = ResetEvent(self.write_ev);
                if windows::Win32::Storage::FileSystem::WriteFile(self.h, Some(data), Some(&mut n), Some(&mut ov)).is_err() {
                    if GetLastError().0 != 997 {
                        return false; // 997 = ERROR_IO_PENDING
                    }
                    if WaitForSingleObject(self.write_ev, 3000) != WAIT_OBJECT_0 {
                        let _ = CancelIoEx(self.h, Some(&ov));
                        let _ = GetOverlappedResult(self.h, &ov, &mut n, true);
                        return false;
                    }
                    if GetOverlappedResult(self.h, &ov, &mut n, false).is_err() {
                        return false;
                    }
                }
            }
            data = &data[n as usize..];
        }
        true
    }

    fn read_some(&self, buf: &mut [u8], timeout_ms: u32) -> Result<usize, ReadEnd> {
        let mut ov = OVERLAPPED { hEvent: self.read_ev, ..Default::default() };
        let mut n = 0u32;
        unsafe {
            let _ = ResetEvent(self.read_ev);
            if windows::Win32::Storage::FileSystem::ReadFile(self.h, Some(buf), Some(&mut n), Some(&mut ov)).is_err() {
                if GetLastError().0 != 997 {
                    return Err(ReadEnd::Closed);
                }
                if WaitForSingleObject(self.read_ev, timeout_ms) != WAIT_OBJECT_0 {
                    let _ = CancelIoEx(self.h, Some(&ov));
                    let _ = GetOverlappedResult(self.h, &ov, &mut n, true);
                    return Err(ReadEnd::Timeout);
                }
                if GetOverlappedResult(self.h, &ov, &mut n, false).is_err() {
                    return Err(ReadEnd::Closed);
                }
            }
        }
        if n == 0 {
            Err(ReadEnd::Closed)
        } else {
            Ok(n as usize)
        }
    }

    fn read_exact(&self, dst: &mut [u8], timeout_ms: u32) -> Result<(), ReadEnd> {
        let mut got = 0;
        while got < dst.len() {
            got += self.read_some(&mut dst[got..], timeout_ms)?;
        }
        Ok(())
    }

    fn read_frame(&self, timeout_ms: u32) -> Result<Vec<u8>, ReadEnd> {
        let mut header = [0u8; 4];
        self.read_exact(&mut header, timeout_ms)?;
        let len = u32::from_le_bytes(header);
        if len == 0 || len > MAX_FRAME_PAYLOAD {
            return Err(ReadEnd::Closed);
        }
        let mut payload = vec![0u8; len as usize];
        self.read_exact(&mut payload, timeout_ms)?;
        Ok(payload)
    }

    /// Has the peer closed this connection? Reading data counts as "not closed" (in the protocol-defense cases the proxy should not reply any more).
    fn closed_within(&self, ms: u32) -> bool {
        let mut b = [0u8; 1];
        matches!(self.read_some(&mut b, ms), Err(ReadEnd::Closed))
    }
}

#[derive(Debug, Default)]
struct Reply {
    eaten: bool,
    renders: Vec<RenderState>,
    commits: Vec<String>,
}

/// A client that has completed Hello/HelloAck.
struct Client(Pipe);

impl Client {
    fn connect(name: &str) -> Client {
        Client::connect_with(name, true)
    }

    fn connect_with(name: &str, identification: bool) -> Client {
        let pipe = Pipe::connect(name, identification).unwrap_or_else(|e| panic!("cannot connect to {name}: Win32 error {e}"));
        let c = Client(pipe);
        c.send(&ToProxy::Hello { version: PROTOCOL_VERSION, instance: 7, pid: std::process::id() });
        check(c.read() == Some(FromProxy::HelloAck { version: PROTOCOL_VERSION, gateway_ok: true }), "Hello gets a HelloAck");
        c
    }

    fn send(&self, m: &ToProxy) {
        check(self.0.write_all(&m.encode()), "write to the pipe");
    }

    fn read(&self) -> Option<FromProxy> {
        let payload = self.0.read_frame(3000).ok()?;
        FromProxy::decode(&payload)
    }

    fn request(&self, m: &ToProxy) -> Option<Reply> {
        self.send(m);
        let mut r = Reply::default();
        loop {
            match self.read()? {
                FromProxy::Render(s) => r.renders.push(s),
                FromProxy::Commit(t) => r.commits.push(t),
                FromProxy::KeyReply { eaten } => {
                    r.eaten = eaten;
                    return Some(r);
                }
                FromProxy::HelloAck { .. } => return None,
            }
        }
    }

    fn key(&self, keysym: u32, probe: bool) -> Option<Reply> {
        self.request(&ToProxy::Key { keysym, mods: 0, release: false, probe })
    }
}

// ------------------------------------------------------------------ test environment: fake Gateway + real proxy (named pipe)

struct WinEnv {
    gw: FakeGateway,
    server: Option<Server>,
    name: String,
    _watchdog: Watchdog,
}

impl WinEnv {
    fn new(test: &str) -> WinEnv {
        let watchdog = Watchdog::new(test, 60);
        let gw = FakeGateway::start(0);
        let name = unique_pipe_name();
        let listener = match PipeListener::create(&name) {
            Ok(l) => l,
            Err(e) => panic!("PipeListener::create({name}) failed: {e}"),
        };
        let server = Server::start(listener, &gw.address).expect("start the proxy server");
        WinEnv { gw, server: Some(server), name, _watchdog: watchdog }
    }

    fn client(&self) -> Client {
        Client::connect(&self.name)
    }

    /// A brand-new connection can still complete Hello and answer a probe key: the previous bad connection did not kill the proxy.
    fn assert_still_serving(&self, after: &str) {
        let c = self.client();
        let r = c.key(KEY_N, true);
        check(r.is_some_and(|r| r.eaten), &format!("after {after}: a fresh connection still gets a probe answer"));
    }
}

impl Drop for WinEnv {
    fn drop(&mut self) {
        if let Some(mut s) = self.server.take() {
            s.stop();
        }
    }
}

// ------------------------------------------------------------------ fetching and parsing SDDL

fn sddl_of(h: HANDLE, info: OBJECT_SECURITY_INFORMATION) -> String {
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let rc = GetSecurityInfo(h, SE_KERNEL_OBJECT, info, None, None, None, None, Some(&mut sd));
        assert_eq!(rc.0, 0, "GetSecurityInfo failed with Win32 error {}", rc.0);
        let mut text = PWSTR::null();
        ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, SDDL_REVISION_1, info, &mut text, None).expect("ConvertSecurityDescriptorToStringSecurityDescriptor");
        let s = text.to_string().expect("SDDL is valid UTF-16");
        let _ = LocalFree(Some(HLOCAL(text.0 as *mut _)));
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        s
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Ace {
    kind: String,
    rights: String,
    sid: String,
}

/// Extracts the parenthesized ACEs in `section` ("D:" or "S:"). In SDDL an ACE is `(type;flags;rights;object GUID;inherit GUID;SID)`.
fn parse_aces(sddl: &str, section: &str) -> Vec<Ace> {
    let Some(start) = sddl.find(section) else { return Vec::new() };
    let rest = &sddl[start + section.len()..];
    // up to the next section ("D:"/"S:", outside parentheses)
    let mut depth = 0;
    let mut end = rest.len();
    let b = rest.as_bytes();
    for i in 0..b.len() {
        match b[i] {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'D' | b'S' if depth == 0 && i + 1 < b.len() && b[i + 1] == b':' => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    let rest = &rest[..end];
    let mut aces = Vec::new();
    let mut cur = String::new();
    let mut depth = 0;
    for ch in rest.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.clear();
            }
            ')' => {
                depth -= 1;
                let f: Vec<&str> = cur.split(';').collect();
                if f.len() >= 6 {
                    aces.push(Ace { kind: f[0].to_string(), rights: f[2].to_string(), sid: f[5].to_string() });
                }
            }
            c if depth > 0 => cur.push(c),
            _ => {}
        }
    }
    aces
}

// ================================================================== tests

/// 1. The listener is really up: it accepts connections, Hello/HelloAck round-trips, and a request goes through the whole chain (pipe → proxy → fake Gateway → back to the pipe).
#[test]
fn listens_and_answers_hello() {
    let env = WinEnv::new("listens_and_answers_hello");
    let c = env.client(); // connect() already asserts HelloAck{version, gateway_ok}
    let r = c.key(KEY_N, false).expect("a reply to the key");
    check(r.eaten, "letter n is eaten");
    check(r.renders.last().is_some_and(|s| s.composing && s.preedit == "n"), "the preedit comes back through the pipe");
    check(env.gw.calls("OpenSession") == 1 && env.gw.calls("PinyinKey") == 1, "the request reached the Gateway");
}

/// 2a. First-instance claim: when a pipe with the same name already has a listener, a second `PipeListener::create` must fail (FILE_FLAG_FIRST_PIPE_INSTANCE).
/// After the first is released, creating the same name succeeds, showing the failure was because the name was taken and not something else.
#[test]
fn second_listener_on_same_name_is_refused() {
    let _w = Watchdog::new("second_listener_on_same_name_is_refused", 30);
    let name = unique_pipe_name();
    let first = PipeListener::create(&name).unwrap_or_else(|e| panic!("first create failed: {e}"));
    match PipeListener::create(&name) {
        Ok(_) => panic!("CHECK FAILED: a second listener was created on a name that is already served"),
        Err(e) => check(e.contains("error 5"), &format!("the refusal is ERROR_ACCESS_DENIED (5), got: {e}")),
    }
    drop(first);
    check(PipeListener::create(&name).is_ok(), "after the first listener is gone the name can be served again");
}

/// 2b. Another program took the name first (impersonating the proxy): `PipeListener::create` must also fail and must not silently join a pipe created by someone else.
#[test]
fn name_squatted_by_another_pipe_is_refused() {
    let _w = Watchdog::new("name_squatted_by_another_pipe_is_refused", 30);
    let name = unique_pipe_name();
    let w = wide(&name);
    let squatter = unsafe { CreateNamedPipeW(PCWSTR(w.as_ptr()), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, 255, 4096, 4096, 0, None) };
    check(squatter != INVALID_HANDLE_VALUE && !squatter.is_invalid(), "the test could create its own squatter pipe");
    match PipeListener::create(&name) {
        Ok(_) => panic!("CHECK FAILED: the proxy listener joined a pipe name that someone else had created first"),
        Err(e) => check(e.contains("error 5"), &format!("the refusal is ERROR_ACCESS_DENIED (5), got: {e}")),
    }
    unsafe {
        let _ = CloseHandle(squatter);
    }
    check(PipeListener::create(&name).is_ok(), "once the squatter is gone the name can be served");
}

/// 3. The pipe's DACL: only allow entries for the current user and app containers (AC); no Everyone, Anonymous, Authenticated Users, Users, Network and so on.
#[test]
fn pipe_dacl_allows_only_current_user_and_app_containers() {
    let env = WinEnv::new("pipe_dacl");
    let c = Client::connect(&env.name);
    let sddl = sddl_of(c.0.h, DACL_SECURITY_INFORMATION);
    eprintln!("pipe SDDL (DACL): {sddl}");
    let aces = parse_aces(&sddl, "D:");
    check(!aces.is_empty(), &format!("the DACL has ACEs (a NULL or empty DACL is wrong): {sddl}"));

    let user = current_user_sid();
    // SDDL abbreviates built-in accounts: the RID 500 local administrator is written "LA" and the RID 501 guest "LG" (GitHub's Windows runner runs as RID 500).
    // The ACE itself is correct, only the string is not a full SID, so accept the abbreviation too.
    let is_user = |s: &str| s == user || (s == "LA" && user.ends_with("-500")) || (s == "LG" && user.ends_with("-501"));
    let is_ac = |s: &str| s == "AC" || s == "S-1-15-2-1";
    let allows: Vec<&Ace> = aces.iter().filter(|a| a.kind == "A").collect();

    let forbidden = ["WD", "S-1-1-0", "AN", "S-1-5-7", "AU", "S-1-5-11", "BU", "S-1-5-32-545", "IU", "S-1-5-4", "NU", "S-1-5-2", "BG", "S-1-5-32-546"];
    for a in &allows {
        check(!forbidden.contains(&a.sid.as_str()), &format!("no allow ACE for a broad group, found {a:?} in {sddl}"));
    }
    let user_ace = allows.iter().find(|a| is_user(&a.sid));
    check(user_ace.is_some(), &format!("an allow ACE for the current user {user} exists: {sddl}"));
    check(user_ace.is_some_and(|a| a.rights == "GA" || a.rights == "FA"), &format!("the current user has full access (GA/FA): {sddl}"));
    let ac_ace = allows.iter().find(|a| is_ac(&a.sid));
    check(ac_ace.is_some(), &format!("an allow ACE for app containers (AC) exists: {sddl}"));
    check(ac_ace.is_some_and(|a| a.rights != "GA" && a.rights != "FA"), &format!("app containers get less than full access: {sddl}"));
    check(allows.iter().all(|a| is_user(&a.sid) || is_ac(&a.sid)), &format!("nobody except the current user and AC is allowed: {sddl}"));
    check(allows.len() == 2, &format!("exactly two allow ACEs: {sddl}"));
}

/// 3b. Low integrity label: low-integrity processes (sandboxed TSF threads) can also write to the pipe; without this label they are blocked by "no write up".
#[test]
fn pipe_has_low_integrity_label() {
    let env = WinEnv::new("pipe_label");
    let c = Client::connect(&env.name);
    let sddl = sddl_of(c.0.h, LABEL_SECURITY_INFORMATION);
    eprintln!("pipe SDDL (label): {sddl}");
    let aces = parse_aces(&sddl, "S:");
    check(aces.iter().any(|a| a.kind == "ML" && a.sid == "LW"), &format!("a mandatory-label ACE for Low integrity exists: {sddl}"));
}

/// 4. Remote clients are rejected (PIPE_REJECT_REMOTE_CLIENTS). No API reads this flag from the client side (GetNamedPipeInfo does not include it),
/// so it can only be verified indirectly: open `\\<computer name>\pipe\...` through the SMB loopback. There are two outcomes:
///   - the control pipe (same open path, without the flag) opens through the loopback but the proxy's pipe does not → rejection confirmed;
///   - the control pipe does not open either (SMB service off, loopback disabled by policy, etc.) → **inconclusive**; the test prints a note and returns (not evidence of a pass).
/// If the proxy's pipe opens through the loopback, the test fails.
#[test]
fn remote_loopback_open_is_refused_best_effort() {
    let env = WinEnv::new("remote_loopback");
    let host = std::env::var("COMPUTERNAME").unwrap_or_default();
    if host.is_empty() {
        eprintln!("INCONCLUSIVE: COMPUTERNAME is not set; cannot build a \\\\host\\pipe path");
        return;
    }
    let local_tail = |n: &str| n.trim_start_matches(r"\\.\pipe\").to_string();

    // control: can a pipe without PIPE_REJECT_REMOTE_CLIENTS be opened through the same path?
    let control_name = unique_pipe_name();
    let cw = wide(&control_name);
    let control = unsafe { CreateNamedPipeW(PCWSTR(cw.as_ptr()), PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED, PIPE_TYPE_BYTE | PIPE_WAIT, 4, 4096, 4096, 0, None) };
    check(!control.is_invalid(), "the test could create its control pipe");
    let control_remote = format!(r"\\{}\pipe\{}", host, local_tail(&control_name));
    let control_open = open_raw(&control_remote, true);
    unsafe {
        let _ = CloseHandle(control);
    }
    match control_open {
        Ok(h) => unsafe {
            let _ = CloseHandle(h);
        },
        Err(e) => {
            eprintln!("INCONCLUSIVE: a pipe WITHOUT the reject flag cannot be opened through {control_remote} either (Win32 error {e}); the SMB loopback is unavailable here, so the rejection cannot be verified");
            return;
        }
    }

    let proxy_remote = format!(r"\\{}\pipe\{}", host, local_tail(&env.name));
    match open_raw(&proxy_remote, true) {
        Ok(h) => {
            unsafe {
                let _ = CloseHandle(h);
            }
            panic!("CHECK FAILED: the proxy pipe was reachable through the network path {proxy_remote} (PIPE_REJECT_REMOTE_CLIENTS is not in effect)");
        }
        Err(e) => eprintln!("confirmed: the proxy pipe is refused through {proxy_remote} (Win32 error {e}) while the control pipe was reachable"),
    }
}

/// 5. Protocol defenses: a bad frame drops only that connection; the proxy keeps serving the next one.
#[test]
fn malformed_input_closes_only_that_connection() {
    let env = WinEnv::new("malformed_input");
    let raw = |bytes: &[u8]| -> Pipe {
        let p = Pipe::connect(&env.name, true).expect("connect");
        check(p.write_all(bytes), "write malformed bytes");
        p
    };

    // length over the limit
    let p = raw(&(MAX_FRAME_PAYLOAD + 1).to_le_bytes());
    check(p.closed_within(3000), "a frame length above MAX_FRAME_PAYLOAD closes the connection");
    env.assert_still_serving("an oversize frame length");

    // length 0
    let p = raw(&0u32.to_le_bytes());
    check(p.closed_within(3000), "a zero frame length closes the connection");
    env.assert_still_serving("a zero frame length");

    // unknown message type
    let p = raw(&[1, 0, 0, 0, 0x7f]);
    check(p.closed_within(3000), "an unknown message type closes the connection");
    env.assert_still_serving("an unknown message type");

    // a proxy-direction message type sent from the DLL side
    let p = raw(&FromProxy::HelloAck { version: PROTOCOL_VERSION, gateway_ok: true }.encode());
    check(p.closed_within(3000), "a proxy-to-DLL message type sent by the client closes the connection");
    env.assert_still_serving("a wrong-direction message");

    // Hello with the wrong protocol version
    let p = raw(&ToProxy::Hello { version: PROTOCOL_VERSION + 1, instance: 1, pid: 1 }.encode());
    check(p.closed_within(3000), "a Hello with another protocol version closes the connection");
    env.assert_still_serving("a Hello with a wrong version");

    // truncated frame: declares 100 bytes, sends 10, then disconnects
    let mut half = 100u32.to_le_bytes().to_vec();
    half.extend_from_slice(&[0x02; 10]);
    let p = raw(&half);
    drop(p);
    env.assert_still_serving("a half frame followed by a disconnect");

    check(env.gw.calls("OpenSession") == 0, "none of the malformed connections opened a Gateway session");
}

/// 6. Client disconnects abruptly (no Bye): Reset, then CloseSession; the listener keeps working.
#[test]
fn abrupt_disconnect_cleans_up_and_listener_survives() {
    let env = WinEnv::new("abrupt_disconnect");
    let gw = &env.gw;
    {
        let c = env.client();
        let r = c.key(KEY_N, false);
        check(r.is_some_and(|r| r.eaten), "a composition is open");
        check(gw.session_count() == 1, "the connection holds one Gateway session");
        // no Bye: dropping the handle is the disconnect
    }
    check(wait_for(5, || gw.session_count() == 0), "the proxy closes the session after the pipe is dropped");
    check(gw.calls("PinyinReset") == 1 && gw.calls("CloseSession") == 1, "the open composition is reset, then the session is closed");
    env.assert_still_serving("an abrupt disconnect");
}

/// 7. Two concurrent connections do not interfere; one disconnecting does not affect the other.
#[test]
fn two_concurrent_connections_do_not_interfere() {
    let env = WinEnv::new("two_connections");
    let gw = &env.gw;
    let a = env.client();
    let b = env.client();
    let ra = a.key('n' as u32, false).expect("reply A");
    let rb = b.key('h' as u32, false).expect("reply B");
    check(ra.renders.last().is_some_and(|s| s.preedit == "n"), "connection A sees its own preedit");
    check(rb.renders.last().is_some_and(|s| s.preedit == "h"), "connection B sees its own preedit");
    check(gw.session_count() == 2, "two sessions are opened");

    drop(a);
    check(wait_for(5, || gw.session_count() == 1), "dropping A closes A's session only");
    let rb2 = b.key(' ' as u32, true);
    check(rb2.is_some_and(|r| r.eaten), "B is unaffected: it is still composing, so a probe of space is eaten");
}

/// 9. Opened with SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION like the DLL, a full key round-trip still works.
/// (Clients in the other tests open this way by default too; here it is the subject under test, and a plain open without SQOS is confirmed to work as well.)
#[test]
fn identification_level_client_works() {
    let env = WinEnv::new("identification_level");
    let c = Client::connect_with(&env.name, true);
    let r = c.key(KEY_N, false).expect("reply");
    check(r.eaten && r.renders.last().is_some_and(|s| s.preedit == "n"), "a full key round trip works at SECURITY_IDENTIFICATION");
    let plain = Client::connect_with(&env.name, false);
    check(plain.key(KEY_N, true).is_some_and(|r| r.eaten), "a client opened without SQOS flags also works");
}

/// 10. After the server stops, the pipe name is released: new clients cannot connect and the same name can be listened on again.
#[test]
fn stopping_the_server_releases_the_pipe_name() {
    let _w = Watchdog::new("stopping_the_server", 30);
    let gw = FakeGateway::start(0);
    let name = unique_pipe_name();
    let mut server = Server::start(PipeListener::create(&name).expect("create"), &gw.address).expect("start");
    {
        let c = Client::connect(&name);
        check(c.key(KEY_N, true).is_some_and(|r| r.eaten), "the server answers before stop");
    }
    server.stop();
    drop(server);
    check(wait_for(3, || Pipe::connect(&name, true).is_err()), "after stop nobody serves the pipe name any more");
    check(PipeListener::create(&name).is_ok(), "the name can be listened on again after stop");
}

/// 8. Single-instance mutex: a second `acquire` in the same process returns `None`; after release it can be acquired again.
///
/// **Not isolated**: the mutex name `Local\pinshuo-mini-tsf-proxy-<SID>` is hard-coded in `SingleInstance::acquire`, so this test holds the real mutex.
/// While the real proxy is running, `acquire` returns `None` anyway, and if the real proxy starts while the test holds it, it exits silently. So it is ignored by default;
/// to run it: make sure no pinshuo-mini-proxy is running, then `winpipe-tests.exe --ignored single_instance`.
#[test]
#[ignore = "uses the hard-coded real mutex name; run explicitly with --ignored when no proxy is running"]
fn single_instance_mutex_is_exclusive() {
    let first = match SingleInstance::acquire() {
        Some(g) => g,
        None => {
            eprintln!("INCONCLUSIVE: the mutex is already held (a real proxy is running?); nothing was changed");
            return;
        }
    };
    check(SingleInstance::acquire().is_none(), "a second acquire in the same session is refused while the first guard lives");
    drop(first);
    let again = SingleInstance::acquire();
    check(again.is_some(), "after the guard is dropped the mutex can be acquired again");
}

// ------------------------------------------------------------------ parser self-checks (strings only; make sure the assertions above read SDDL correctly)

#[test]
fn sddl_parser_reads_the_expected_shape() {
    let aces = parse_aces("D:(A;;FA;;;S-1-5-21-1-2-3-1001)(A;;GRGW;;;AC)S:(ML;;NW;;;LW)", "D:");
    assert_eq!(
        aces,
        vec![
            Ace { kind: "A".into(), rights: "FA".into(), sid: "S-1-5-21-1-2-3-1001".into() },
            Ace { kind: "A".into(), rights: "GRGW".into(), sid: "AC".into() }
        ]
    );
    let label = parse_aces("D:(A;;FA;;;S-1-5-21-1-2-3-1001)S:(ML;;NW;;;LW)", "S:");
    assert_eq!(label, vec![Ace { kind: "ML".into(), rights: "NW".into(), sid: "LW".into() }]);
    let wide_open = parse_aces("D:(A;;GA;;;WD)", "D:");
    assert_eq!(wide_open[0].sid, "WD");
    assert!(parse_aces("D:", "D:").is_empty());
}
