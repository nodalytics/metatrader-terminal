//! A request/response client over one terminal pipe.

use std::io::Write;
use std::time::Duration;

use crate::codec::{encode_request, read_response, Arg, CodecError, Response};
use crate::pipe::{find_terminal_pipes, PipeTransport};
use crate::types::{decode_rates, MqlRates, MqlTick};

/// Command ids, as observed on the wire.
pub mod cmd {
    pub const HANDSHAKE: u32 = 4;
    pub const COPY_RATES_FROM_POS: u32 = 108;
    pub const SYMBOL_INFO_TICK: u32 = 172;
}

/// What can go wrong talking to the terminal.
#[derive(Debug)]
pub enum ClientError {
    /// No terminal pipe was found, or more than one was.
    Discovery(usize),
    /// The terminal answered a different command than was asked.
    Mismatch { sent: u32, got: u32 },
    Codec(CodecError),
    Io(std::io::Error),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Discovery(0) => write!(f, "no terminal pipe found"),
            Self::Discovery(n) => write!(f, "{n} terminal pipes found, expected one"),
            Self::Mismatch { sent, got } => write!(f, "sent command {sent}, got {got}"),
            Self::Codec(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<CodecError> for ClientError {
    fn from(e: CodecError) -> Self {
        Self::Codec(e)
    }
}

impl From<std::io::Error> for ClientError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

type Result<T> = std::result::Result<T, ClientError>;

/// A connection to one terminal.
pub struct Client {
    transport: PipeTransport,
}

impl Client {
    /// Connect to the only terminal pipe published, erroring when there is
    /// none or more than one — picking arbitrarily would hide a second
    /// terminal from the caller.
    pub fn connect_auto(timeout: Duration) -> Result<Self> {
        let pipes = find_terminal_pipes()?;
        match pipes.len() {
            1 => Self::connect(&pipes[0], timeout),
            n => Err(ClientError::Discovery(n)),
        }
    }

    /// Connect to a named pipe.
    pub fn connect(name: &str, timeout: Duration) -> Result<Self> {
        Ok(Self { transport: PipeTransport::connect(name, timeout)? })
    }

    fn call(&mut self, cmd: u32, args: &[Arg]) -> Result<Response> {
        self.transport.write_all(&encode_request(cmd, args))?;
        self.transport.flush()?;
        let r = read_response(&mut self.transport)?;
        if r.cmd != cmd {
            return Err(ClientError::Mismatch { sent: cmd, got: r.cmd });
        }
        Ok(r)
    }

    /// Introduce this client and learn the terminal's build number.
    pub fn handshake(&mut self) -> Result<u32> {
        let r = self.call(cmd::HANDSHAKE, &[Arg::U32(3), Arg::Str("Python")])?;
        if r.payload.len() < 4 {
            return Err(CodecError::Truncated.into());
        }
        Ok(u32::from_le_bytes(r.payload[..4].try_into().unwrap()))
    }

    /// The latest tick for a symbol.
    pub fn symbol_info_tick(&mut self, symbol: &str) -> Result<MqlTick> {
        let r = self.call(cmd::SYMBOL_INFO_TICK, &[Arg::Str(symbol)])?;
        Ok(MqlTick::from_bytes(&r.payload)?)
    }

    /// Bars counted back from a position on the chart.
    pub fn copy_rates_from_pos(
        &mut self,
        symbol: &str,
        timeframe: u32,
        start_pos: u32,
        count: u32,
    ) -> Result<Vec<MqlRates>> {
        let r = self.call(
            cmd::COPY_RATES_FROM_POS,
            &[Arg::Str(symbol), Arg::U32(timeframe), Arg::U32(start_pos), Arg::U32(count)],
        )?;
        Ok(decode_rates(&r.payload)?)
    }
}
