//! The TSF text service of Pinshuo mini. The DLL is loaded into every application that uses TSF,
//! so: the runtime is statically linked, there is no dependency on gRPC or protobuf, no background threads, and panics do not cross the COM boundary.
#![cfg_attr(not(windows), allow(dead_code))]

pub mod keys;
pub mod text;

#[cfg(windows)]
mod client;
#[cfg(windows)]
mod com;
#[cfg(windows)]
mod service;
#[cfg(windows)]
mod window;
