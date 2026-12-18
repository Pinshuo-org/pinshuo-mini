//! The library part of pinshuo-mini-proxy: everything except the transport is platform-independent, so the tests run on Linux.
//!
//! Layers:
//! - `addr`:Gateway address sources (environment variable, config file).
//! - `host`:the proxy's implementation of the frontend core's `PinyinHost`: it collects the core's "draw" and "commit" calls into frames to send to the DLL.
//! - `conn`:protocol handling for one pipe connection (`Connection::handle`), one pinyin controller per connection.
//! - `server`:main loop: all work for all connections runs in order on one thread (the core's controller is not `Send`).
//! - `transport`:the frame read/write abstraction; loopback TCP for tests, named pipes (`winpipe`) on Windows.
pub mod addr;
pub mod conn;
pub mod host;
pub mod log;
pub mod server;
pub mod transport;
#[cfg(windows)]
pub mod winpipe;
