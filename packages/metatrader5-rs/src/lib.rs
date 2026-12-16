//! A client for the MetaTrader 5 terminal's named-pipe protocol.
//!
//! The codec, the record types and the client's protocol logic are
//! platform-independent; only the transport is Windows-only, because the
//! terminal's IPC exists nowhere else.

pub mod client;
pub mod codec;
pub mod stream;
pub mod types;

#[cfg(windows)]
pub mod pipe;
