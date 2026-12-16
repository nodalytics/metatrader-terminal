//! The terminal's response structures.
//!
//! Each layout was recovered by capturing a real response and aligning its
//! bytes against the values the Python package parsed from them. Two rules
//! hold throughout and neither is guessable from the request encoding:
//!
//! - Strings inside a structure are FIXED-WIDTH, NUL-padded UTF-16LE buffers
//!   with no length prefix, unlike the length-prefixed strings in requests.
//! - The wire order is not the package's field order. `TerminalInfo` sends
//!   `build` first although the package declares it tenth.
//!
//! Offsets are therefore asserted by test against captured byte patterns
//! rather than derived from any declaration order.

use crate::codec::CodecError;

type Result<T> = std::result::Result<T, CodecError>;

pub const ACCOUNT_INFO_LEN: usize = 851;
pub const TERMINAL_INFO_LEN: usize = 3162;
pub const ORDER_RECORD_LEN: usize = 340;
pub const POSITION_RECORD_LEN: usize = 320;
pub const DEAL_RECORD_LEN: usize = 300;

fn u32_at(b: &[u8], off: usize) -> Result<u32> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes(s.try_into().unwrap()))
        .ok_or(CodecError::Truncated)
}

fn i64_at(b: &[u8], off: usize) -> Result<i64> {
    b.get(off..off + 8)
        .map(|s| i64::from_le_bytes(s.try_into().unwrap()))
        .ok_or(CodecError::Truncated)
}

fn u64_at(b: &[u8], off: usize) -> Result<u64> {
    b.get(off..off + 8)
        .map(|s| u64::from_le_bytes(s.try_into().unwrap()))
        .ok_or(CodecError::Truncated)
}

fn f64_at(b: &[u8], off: usize) -> Result<f64> {
    b.get(off..off + 8)
        .map(|s| f64::from_le_bytes(s.try_into().unwrap()))
        .ok_or(CodecError::Truncated)
}

fn bool_at(b: &[u8], off: usize) -> Result<bool> {
    b.get(off).map(|&v| v != 0).ok_or(CodecError::Truncated)
}

/// A fixed-width UTF-16LE buffer, cut at the first NUL.
///
/// An odd `width` or a lone surrogate would both come from a corrupt frame;
/// the lossy decode keeps one from aborting an otherwise good response.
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

/// Splits an array response into its fixed-size records.
fn records(payload: &[u8], record_len: usize) -> Result<Vec<&[u8]>> {
    let count = u32_at(payload, 0)? as usize;
    let body = &payload[4..];
    let needed = count
        .checked_mul(record_len)
        .ok_or(CodecError::TooLarge(count))?;
    if body.len() < needed {
        return Err(CodecError::Truncated);
    }
    Ok(body[..needed].chunks_exact(record_len).collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct AccountInfo {
    pub login: i64,
    pub trade_mode: u32,
    pub leverage: u32,
    pub limit_orders: u32,
    pub margin_so_mode: u32,
    pub trade_allowed: bool,
    pub trade_expert: bool,
    pub margin_mode: u32,
    pub currency_digits: u32,
    pub fifo_close: bool,
    pub balance: f64,
    pub credit: f64,
    pub profit: f64,
    pub equity: f64,
    pub margin: f64,
    pub margin_free: f64,
    pub margin_level: f64,
    pub margin_so_call: f64,
    pub margin_so_so: f64,
    pub margin_initial: f64,
    pub margin_maintenance: f64,
    pub assets: f64,
    pub liabilities: f64,
    pub commission_blocked: f64,
    pub name: String,
    pub server: String,
    pub currency: String,
    pub company: String,
}

pub fn decode_account_info(p: &[u8]) -> Result<AccountInfo> {
    if p.len() < ACCOUNT_INFO_LEN {
        return Err(CodecError::Truncated);
    }
    let d = |i: usize| f64_at(p, 35 + i * 8);
    Ok(AccountInfo {
        login: i64_at(p, 0)?,
        trade_mode: u32_at(p, 8)?,
        leverage: u32_at(p, 12)?,
        limit_orders: u32_at(p, 16)?,
        margin_so_mode: u32_at(p, 20)?,
        trade_allowed: bool_at(p, 24)?,
        trade_expert: bool_at(p, 25)?,
        margin_mode: u32_at(p, 26)?,
        currency_digits: u32_at(p, 30)?,
        fifo_close: bool_at(p, 34)?,
        balance: d(0)?,
        credit: d(1)?,
        profit: d(2)?,
        equity: d(3)?,
        margin: d(4)?,
        margin_free: d(5)?,
        margin_level: d(6)?,
        margin_so_call: d(7)?,
        margin_so_so: d(8)?,
        margin_initial: d(9)?,
        margin_maintenance: d(10)?,
        assets: d(11)?,
        liabilities: d(12)?,
        commission_blocked: d(13)?,
        name: str_at(p, 147, 256)?,
        server: str_at(p, 403, 128)?,
        currency: str_at(p, 531, 64)?,
        company: str_at(p, 595, 256)?,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct TerminalInfo {
    pub build: u32,
    pub community_account: bool,
    pub community_connection: bool,
    pub connected: bool,
    pub dlls_allowed: bool,
    pub trade_allowed: bool,
    pub tradeapi_disabled: bool,
    pub email_enabled: bool,
    pub ftp_enabled: bool,
    pub notifications_enabled: bool,
    pub mqid: bool,
    pub maxbars: u32,
    pub codepage: u32,
    pub ping_last: u32,
    pub community_balance: f64,
    pub retransmission: f64,
    pub company: String,
    pub name: String,
    pub language: String,
    pub path: String,
    pub data_path: String,
    pub commondata_path: String,
}

pub fn decode_terminal_info(p: &[u8]) -> Result<TerminalInfo> {
    if p.len() < TERMINAL_INFO_LEN {
        return Err(CodecError::Truncated);
    }
    // Six 520-byte buffers from 41. The last byte of the payload carries the
    // tenth boolean, which is why the structure is 3162 and not 3161.
    let s = |i: usize| str_at(p, 41 + i * 520, 520);
    Ok(TerminalInfo {
        build: u32_at(p, 0)?,
        community_account: bool_at(p, 4)?,
        community_connection: bool_at(p, 5)?,
        connected: bool_at(p, 6)?,
        dlls_allowed: bool_at(p, 7)?,
        trade_allowed: bool_at(p, 8)?,
        tradeapi_disabled: bool_at(p, 9)?,
        email_enabled: bool_at(p, 10)?,
        ftp_enabled: bool_at(p, 11)?,
        mqid: bool_at(p, 16)?,
        maxbars: u32_at(p, 12)?,
        codepage: u32_at(p, 17)?,
        ping_last: u32_at(p, 21)?,
        community_balance: f64_at(p, 25)?,
        retransmission: f64_at(p, 33)?,
        company: s(0)?,
        name: s(1)?,
        language: s(2)?,
        path: s(3)?,
        data_path: s(4)?,
        commondata_path: s(5)?,
        notifications_enabled: bool_at(p, 3161)?,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct TradeOrder {
    pub ticket: u64,
    pub time_setup: i64,
    pub time_setup_msc: i64,
    pub time_expiration: i64,
    pub time_done: i64,
    pub time_done_msc: i64,
    pub order_type: u32,
    pub type_time: u32,
    pub type_filling: u32,
    pub state: u32,
    pub magic: u64,
    pub position_id: u64,
    pub position_by_id: u64,
    pub reason: u32,
    pub volume_initial: f64,
    pub volume_current: f64,
    pub price_open: f64,
    pub sl: f64,
    pub tp: f64,
    pub price_current: f64,
    pub price_stoplimit: f64,
    pub symbol: String,
    pub comment: String,
    pub external_id: String,
}

fn decode_order(r: &[u8]) -> Result<TradeOrder> {
    Ok(TradeOrder {
        ticket: u64_at(r, 0)?,
        time_setup: i64_at(r, 8)?,
        time_setup_msc: i64_at(r, 16)?,
        time_expiration: i64_at(r, 24)?,
        time_done: i64_at(r, 32)?,
        time_done_msc: i64_at(r, 40)?,
        order_type: u32_at(r, 48)?,
        type_time: u32_at(r, 52)?,
        type_filling: u32_at(r, 56)?,
        state: u32_at(r, 60)?,
        magic: u64_at(r, 64)?,
        position_id: u64_at(r, 72)?,
        position_by_id: u64_at(r, 80)?,
        reason: u32_at(r, 88)?,
        volume_initial: f64_at(r, 92)?,
        volume_current: f64_at(r, 100)?,
        price_open: f64_at(r, 108)?,
        sl: f64_at(r, 116)?,
        tp: f64_at(r, 124)?,
        price_current: f64_at(r, 132)?,
        price_stoplimit: f64_at(r, 140)?,
        symbol: str_at(r, 148, 64)?,
        comment: str_at(r, 212, 64)?,
        external_id: str_at(r, 276, 64)?,
    })
}

pub fn decode_orders(p: &[u8]) -> Result<Vec<TradeOrder>> {
    records(p, ORDER_RECORD_LEN)?
        .into_iter()
        .map(decode_order)
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct TradePosition {
    pub ticket: u64,
    pub time: i64,
    pub time_msc: i64,
    pub time_update: i64,
    pub time_update_msc: i64,
    pub position_type: u32,
    pub magic: u64,
    pub identifier: u64,
    pub reason: u32,
    pub volume: f64,
    pub price_open: f64,
    pub sl: f64,
    pub tp: f64,
    pub price_current: f64,
    pub swap: f64,
    pub profit: f64,
    pub symbol: String,
    pub comment: String,
    pub external_id: String,
}

fn decode_position(r: &[u8]) -> Result<TradePosition> {
    // The record has one more 8-byte numeric slot than the package exposes
    // fields for: offsets 104 and 112 both held zero in every capture, so
    // which of them is `swap` is not settled. Declaration order puts swap
    // first, and a position carrying a rollover charge would decide it.
    Ok(TradePosition {
        ticket: u64_at(r, 0)?,
        time: i64_at(r, 8)?,
        time_msc: i64_at(r, 16)?,
        time_update: i64_at(r, 24)?,
        time_update_msc: i64_at(r, 32)?,
        position_type: u32_at(r, 40)?,
        magic: u64_at(r, 44)?,
        identifier: u64_at(r, 52)?,
        reason: u32_at(r, 60)?,
        volume: f64_at(r, 64)?,
        price_open: f64_at(r, 72)?,
        sl: f64_at(r, 80)?,
        tp: f64_at(r, 88)?,
        price_current: f64_at(r, 96)?,
        swap: f64_at(r, 104)?,
        profit: f64_at(r, 120)?,
        symbol: str_at(r, 128, 64)?,
        comment: str_at(r, 192, 64)?,
        external_id: str_at(r, 256, 64)?,
    })
}

pub fn decode_positions(p: &[u8]) -> Result<Vec<TradePosition>> {
    records(p, POSITION_RECORD_LEN)?
        .into_iter()
        .map(decode_position)
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct TradeDeal {
    pub ticket: u64,
    pub order: u64,
    pub time: i64,
    pub time_msc: i64,
    pub deal_type: u32,
    pub entry: u32,
    pub magic: u64,
    pub position_id: u64,
    pub reason: u32,
    pub volume: f64,
    pub price: f64,
    pub commission: f64,
    pub swap: f64,
    pub profit: f64,
    pub fee: f64,
    pub symbol: String,
    pub comment: String,
    pub external_id: String,
}

fn decode_deal(r: &[u8]) -> Result<TradeDeal> {
    Ok(TradeDeal {
        ticket: u64_at(r, 0)?,
        order: u64_at(r, 8)?,
        time: i64_at(r, 16)?,
        time_msc: i64_at(r, 24)?,
        deal_type: u32_at(r, 32)?,
        entry: u32_at(r, 36)?,
        magic: u64_at(r, 40)?,
        position_id: u64_at(r, 48)?,
        reason: u32_at(r, 56)?,
        volume: f64_at(r, 60)?,
        price: f64_at(r, 68)?,
        commission: f64_at(r, 76)?,
        swap: f64_at(r, 84)?,
        profit: f64_at(r, 92)?,
        fee: f64_at(r, 100)?,
        symbol: str_at(r, 108, 64)?,
        comment: str_at(r, 172, 64)?,
        external_id: str_at(r, 236, 64)?,
    })
}

pub fn decode_deals(p: &[u8]) -> Result<Vec<TradeDeal>> {
    records(p, DEAL_RECORD_LEN)?
        .into_iter()
        .map(decode_deal)
        .collect()
}
