//! Placing and validating orders.
//!
//! `MqlTradeRequest` is a packed 232-byte record rather than a list of
//! arguments, and `MqlTradeResult` is a 124-byte record. Both layouts were
//! recovered by sending a request whose every field held a distinctive value
//! and reading the frame back — no field rests on a zero, and the one
//! genuinely ambiguous pair (`type_filling` against `type_time`, which a first
//! capture gave the same value) was resolved by a second capture that gave
//! them different ones.

use crate::codec::CodecError;
use crate::constants::{OrderFilling, OrderTime, OrderType, TradeAction};
use crate::structs::{f64_at, u32_at};

type Result<T> = std::result::Result<T, CodecError>;

pub const TRADE_REQUEST_LEN: usize = 232;
pub const TRADE_RESULT_LEN: usize = 124;
const STR_BUF: usize = 64;

/// The terminal accepted and executed the request.
pub const RETCODE_DONE: u32 = 10009;

/// What to ask the terminal to do.
///
/// `Default` gives a market-order shape: fill-or-kill, good till cancelled,
/// zero stops. Set what differs and leave the rest.
#[derive(Debug, Clone, PartialEq)]
pub struct TradeRequest {
    pub action: TradeAction,
    pub magic: u64,
    pub order: u64,
    pub symbol: String,
    pub volume: f64,
    pub price: f64,
    pub stoplimit: f64,
    pub sl: f64,
    pub tp: f64,
    pub deviation: u64,
    pub order_type: OrderType,
    pub type_filling: OrderFilling,
    pub type_time: OrderTime,
    pub expiration: i64,
    pub comment: String,
    pub position: u64,
    pub position_by: u64,
}

impl Default for TradeRequest {
    fn default() -> Self {
        Self {
            action: TradeAction::Deal,
            magic: 0,
            order: 0,
            symbol: String::new(),
            volume: 0.0,
            price: 0.0,
            stoplimit: 0.0,
            sl: 0.0,
            tp: 0.0,
            deviation: 20,
            order_type: OrderType::Buy,
            type_filling: OrderFilling::Fok,
            type_time: OrderTime::Gtc,
            expiration: 0,
            comment: String::new(),
            position: 0,
            position_by: 0,
        }
    }
}

fn put_str(buf: &mut [u8], off: usize, s: &str) {
    for (i, u) in s.encode_utf16().take(STR_BUF / 2 - 1).enumerate() {
        buf[off + i * 2..off + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
    }
}

impl TradeRequest {
    /// The 232-byte record the terminal expects.
    ///
    /// A symbol or comment longer than 31 characters is truncated rather than
    /// overflowing into the next field, which is what a fixed-width buffer
    /// means on the wire.
    pub fn encode(&self) -> Vec<u8> {
        let mut b = vec![0u8; TRADE_REQUEST_LEN];
        b[0..4].copy_from_slice(&self.action.as_u32().to_le_bytes());
        b[4..12].copy_from_slice(&self.magic.to_le_bytes());
        b[12..20].copy_from_slice(&self.order.to_le_bytes());
        put_str(&mut b, 20, &self.symbol);
        b[84..92].copy_from_slice(&self.volume.to_le_bytes());
        b[92..100].copy_from_slice(&self.price.to_le_bytes());
        b[100..108].copy_from_slice(&self.stoplimit.to_le_bytes());
        b[108..116].copy_from_slice(&self.sl.to_le_bytes());
        b[116..124].copy_from_slice(&self.tp.to_le_bytes());
        b[124..132].copy_from_slice(&self.deviation.to_le_bytes());
        b[132..136].copy_from_slice(&self.order_type.as_u32().to_le_bytes());
        b[136..140].copy_from_slice(&self.type_filling.as_u32().to_le_bytes());
        b[140..144].copy_from_slice(&self.type_time.as_u32().to_le_bytes());
        b[144..152].copy_from_slice(&self.expiration.to_le_bytes());
        put_str(&mut b, 152, &self.comment);
        b[216..224].copy_from_slice(&self.position.to_le_bytes());
        b[224..232].copy_from_slice(&self.position_by.to_le_bytes());
        b
    }

    /// A market order for `volume` lots at `price`.
    pub fn market(symbol: &str, order_type: OrderType, volume: f64, price: f64) -> Self {
        Self {
            symbol: symbol.to_string(),
            order_type,
            volume,
            price,
            ..Default::default()
        }
    }

    /// An order that closes `position` by dealing the opposite way.
    ///
    /// A hedging account opens a second position from an opposite order
    /// instead of closing the first, so a close names the ticket.
    pub fn close(
        symbol: &str,
        position: u64,
        order_type: OrderType,
        volume: f64,
        price: f64,
    ) -> Self {
        Self {
            position,
            ..Self::market(symbol, order_type, volume, price)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TradeResult {
    pub retcode: u32,
    pub deal: u64,
    pub order: u64,
    pub volume: f64,
    pub price: f64,
    pub bid: f64,
    pub ask: f64,
    pub comment: String,
    pub request_id: u32,
    pub retcode_external: u32,
}

impl TradeResult {
    /// Whether the terminal executed the request.
    pub fn is_done(&self) -> bool {
        self.retcode == RETCODE_DONE
    }
}

fn str_at(b: &[u8], off: usize, width: usize) -> Result<String> {
    let raw = b.get(off..off + width).ok_or(CodecError::Truncated)?;
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    Ok(String::from_utf16_lossy(&units))
}

pub fn decode_trade_result(p: &[u8]) -> Result<TradeResult> {
    if p.len() < TRADE_RESULT_LEN {
        return Err(CodecError::Truncated);
    }
    let u32_at = |o: usize| u32::from_le_bytes(p[o..o + 4].try_into().unwrap());
    let u64_at = |o: usize| u64::from_le_bytes(p[o..o + 8].try_into().unwrap());
    let f64_at = |o: usize| f64::from_le_bytes(p[o..o + 8].try_into().unwrap());
    Ok(TradeResult {
        retcode: u32_at(0),
        deal: u64_at(4),
        order: u64_at(12),
        volume: f64_at(20),
        price: f64_at(28),
        bid: f64_at(36),
        ask: f64_at(44),
        comment: str_at(p, 52, STR_BUF)?,
        request_id: u32_at(116),
        retcode_external: u32_at(120),
    })
}

/// Bytes of an `MqlTradeCheckResult` up to the end of its comment.
///
/// The reply is 252 bytes, of which the last 136 were zero in every capture.
pub const TRADE_CHECK_RESULT_LEN: usize = 116;

/// What `order_check` reports: whether the request is valid, and the account
/// state it *would* leave behind.
///
/// The margin figures are projections, not the current account. That is the
/// point of the call: `margin_free` here is what remains after the trade, so it
/// differs from `AccountInfo::margin_free` by the margin the trade would take.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TradeCheckResult {
    /// 0 when the request is valid. Otherwise a `TRADE_RETCODE_*` value.
    pub retcode: u32,
    pub balance: f64,
    pub equity: f64,
    pub profit: f64,
    /// Margin the request would require.
    pub margin: f64,
    /// Free margin remaining after it.
    pub margin_free: f64,
    /// Margin level after it, as a percentage.
    pub margin_level: f64,
    pub comment: String,
}

impl TradeCheckResult {
    /// Whether the terminal considers the request valid.
    pub fn is_valid(&self) -> bool {
        self.retcode == 0
    }
}

/// Decode an `order_check` reply.
///
/// The offsets were fixed by two internal identities rather than by matching
/// single fields: `margin_free == balance - margin`, and
/// `margin_level == equity / margin * 100`. A wrong offset cannot satisfy
/// either, where one field agreeing with a stated value could be luck.
pub fn decode_trade_check_result(p: &[u8]) -> Result<TradeCheckResult> {
    if p.len() < TRADE_CHECK_RESULT_LEN {
        return Err(CodecError::Truncated);
    }
    Ok(TradeCheckResult {
        retcode: u32_at(p, 0)?,
        balance: f64_at(p, 4)?,
        equity: f64_at(p, 12)?,
        profit: f64_at(p, 20)?,
        margin: f64_at(p, 28)?,
        margin_free: f64_at(p, 36)?,
        margin_level: f64_at(p, 44)?,
        comment: str_at(p, 52, 64)?,
    })
}
