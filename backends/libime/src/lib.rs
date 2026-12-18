//! Library of the Pinshuo libime backend: connects libime (fcitx5's pinyin library) to the [`Ime`](pinshuo_backend_wanxiang::Ime) interface of the Wanxiang backend library.
//! The protocol layer (gRPC service, sessions, candidate snapshots) is the Wanxiang backend library; this crate only handles the libime wiring.

pub mod ffi;
pub mod ime;
