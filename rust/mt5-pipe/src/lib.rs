//! A client for the MetaTrader 5 terminal's named-pipe protocol.
//!
//! The codec and the record types are platform-independent; the transport is
//! Windows-only, because the terminal's IPC exists nowhere else.

pub mod codec;
pub mod types;

#[cfg(windows)]
pub mod client;

#[cfg(windows)]
pub mod pipe;
