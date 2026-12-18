//! Server: accepts connections and posts all work from all connections to one main loop thread, which runs it in order.
//!
//! The frontend core's controller and client use `Rc` and require "all calls on one thread": the pipe read threads only read frames and post them,
//! and the loop thread here is the only thread that touches `Connection`, the controller and the Gateway client.

use std::collections::HashMap;
use std::io::Read;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use pinshuo_frontend_core::host::MainPoster;
use pinshuo_frontend_core::{Client, Connection as GatewayConnection, GatewayAddress, DEFAULT_CALL_TIMEOUT};
use pinshuo_mini_tsf_ipc::read_frame;

use crate::conn::Connection;
use crate::host::EffectHost;
use crate::log;
use crate::transport::{FrameWriter, Listener};

/// Frontend identifier, used only in the Gateway's log.
pub const FRONTEND_ID: &str = "tsf";

pub enum Job {
    New(u64, Box<dyn FrameWriter>),
    Frame(u64, Vec<u8>),
    Closed(u64),
    /// Closures posted through `UiHost::main_thread_poster`: run on the main loop thread.
    Call(Box<dyn FnOnce() + Send>),
    Quit,
}

pub struct Server {
    tx: Sender<Job>,
    stop_accept: Box<dyn Fn() + Send + Sync>,
    stopping: Arc<AtomicBool>,
    acceptor: Option<JoinHandle<()>>,
    looper: Option<JoinHandle<()>>,
}

fn run_loop(rx: Receiver<Job>, tx: Sender<Job>, gateway: GatewayConnection) {
    let client = Rc::new(Client::new(gateway, DEFAULT_CALL_TIMEOUT, FRONTEND_ID));
    let poster_tx = tx.clone();
    let poster: MainPoster = Arc::new(move |f| {
        let _ = poster_tx.send(Job::Call(f));
    });
    let mut conns: HashMap<u64, Connection> = HashMap::new();
    while let Ok(job) = rx.recv() {
        match job {
            Job::New(id, writer) => {
                let host = Rc::new(EffectHost::new(poster.clone()));
                conns.insert(id, Connection::new(writer, client.clone(), host));
            }
            Job::Frame(id, payload) => {
                if let Some(c) = conns.get_mut(&id) {
                    c.handle(&payload);
                    if c.is_closed() {
                        conns.remove(&id);
                    }
                }
            }
            Job::Call(f) => f(),
            // connection dropped: Connection's Drop runs Reset, then CloseSession
            Job::Closed(id) => {
                conns.remove(&id);
            }
            Job::Quit => break,
        }
    }
    // before exiting, clean up any connections still open (Drop)
    conns.clear();
}

fn spawn_reader(id: u64, mut reader: Box<dyn Read + Send>, tx: Sender<Job>) {
    let spawned = std::thread::Builder::new().name(format!("pinshuo-conn-{id}")).spawn(move || {
        while let Ok(payload) = read_frame(&mut reader) {
            if tx.send(Job::Frame(id, payload)).is_err() {
                return;
            }
        }
        let _ = tx.send(Job::Closed(id));
    });
    if let Err(e) = spawned {
        log::warn(&format!("cannot start a reader thread: {e}"));
    }
}

impl Server {
    /// Returns an error if the address is wrong; the Gateway not running is not an error (connections are lazy and are made only on key press).
    pub fn start(mut listener: impl Listener, address: &GatewayAddress) -> Result<Server, String> {
        let gateway = GatewayConnection::new(address)?;
        let (tx, rx) = channel::<Job>();
        let stopping = Arc::new(AtomicBool::new(false));
        let stop_accept = listener.stopper();

        let loop_tx = tx.clone();
        let looper = std::thread::Builder::new()
            .name("pinshuo-main".into())
            .spawn(move || run_loop(rx, loop_tx, gateway))
            .map_err(|e| format!("cannot start the main loop: {e}"))?;

        let acc_tx = tx.clone();
        let acc_stopping = stopping.clone();
        let acceptor = std::thread::Builder::new()
            .name("pinshuo-accept".into())
            .spawn(move || {
                let mut next_id = 1u64;
                while !acc_stopping.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok(Some(acc)) => {
                            let id = next_id;
                            next_id += 1;
                            // register the connection first, then start its read thread: on the same channel, New is always queued before this connection's Frame
                            if acc_tx.send(Job::New(id, acc.writer)).is_err() {
                                break;
                            }
                            spawn_reader(id, acc.reader, acc_tx.clone());
                        }
                        Ok(None) => break,
                        Err(e) => {
                            log::warn(&format!("accept failed: {e}"));
                            std::thread::sleep(Duration::from_millis(500));
                        }
                    }
                }
            })
            .map_err(|e| format!("cannot start the acceptor: {e}"))?;

        Ok(Server { tx, stop_accept, stopping, acceptor: Some(acceptor), looper: Some(looper) })
    }

    /// Lets the main loop exit from another thread (for example, a console event callback).
    pub fn quit_handle(&self) -> Sender<Job> {
        self.tx.clone()
    }

    /// Blocks until the main loop exits (on `Job::Quit`).
    pub fn wait(&mut self) {
        if let Some(h) = self.looper.take() {
            let _ = h.join();
        }
    }

    pub fn stop(&mut self) {
        if self.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        (self.stop_accept)();
        if let Some(h) = self.acceptor.take() {
            let _ = h.join();
        }
        let _ = self.tx.send(Job::Quit);
        self.wait();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}
