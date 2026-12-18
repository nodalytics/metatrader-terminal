//! A client for the MetaTrader 5 terminal's named-pipe protocol.
//!
//! The codec, the record types and the client's protocol logic are
//! platform-independent; only the transport is Windows-only, because the
//! terminal's IPC exists nowhere else.

pub mod client;
pub mod codec;
pub mod constants;
pub mod naming;
pub mod stream;
pub mod structs;
pub mod trade;
pub mod types;

#[cfg(windows)]
pub mod pipe;

#[cfg(windows)]
pub mod terminals;

/// Everything a strategy needs, in one import.
///
/// The examples each imported from four modules; a caller writing their own
/// has no reason to learn that layout before their first quote.
///
/// ```no_run
/// use metatrader5::prelude::*;
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// # #[cfg(windows)] {
/// let mut mt5 = Client::connect_auto(Duration::from_secs(5))?;
/// let bars = mt5.copy_rates_from_pos("EURUSD", Timeframe::M5, 0, 100)?;
/// println!("{} bars, {:?} apart", bars.len(), Timeframe::M5.duration());
/// # }
/// # Ok(())
/// # }
/// ```
pub mod prelude {
    pub use crate::client::{Client, ClientError};
    pub use crate::codec::CodecError;
    pub use crate::constants::{OrderFilling, OrderTime, OrderType, Timeframe, TradeAction};
    pub use crate::stream::TickStream;
    pub use crate::structs::{
        AccountInfo, SymbolInfo, TerminalInfo, TradeDeal, TradeOrder, TradePosition,
    };
    pub use crate::trade::{TradeCheckResult, TradeRequest, TradeResult};
    pub use crate::types::{BookType, MqlBookInfo, MqlRates, MqlTick};
    pub use std::time::Duration;

    #[cfg(windows)]
    pub use crate::pipe::PipeTransport;
    #[cfg(windows)]
    pub use crate::terminals::{find_running_terminals, Terminal};
}
