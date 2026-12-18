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

pub(crate) fn u32_at(b: &[u8], off: usize) -> Result<u32> {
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

pub(crate) fn f64_at(b: &[u8], off: usize) -> Result<f64> {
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
    // Exactly, not at least. A build that adds a field to the record leaves the
    // count agreeing and only the stride moved, so a `<` check decodes every
    // record after the first from a stale offset and returns Ok - a position
    // whose ticket, volume and profit all read zero. ClientError::PayloadSize
    // states the principle for single structures ("decoding it would invent
    // plausible data"); an array of them is the case where it costs most.
    // Measured against a real reply: 175 orders arrived as 4 + 175 x 340 bytes
    // exactly, so the terminal does not pad.
    if body.len() != needed {
        return Err(CodecError::Truncated);
    }
    Ok(body[..needed].chunks_exact(record_len).collect())
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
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
#[non_exhaustive]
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
#[non_exhaustive]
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
#[non_exhaustive]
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
    // fields for. A position held across a rollover settled which: charged
    // -0.11, offset 112 read -0.11 and offset 104 read zero. So 104 is the
    // spare slot, not swap - reading it there reports every position as
    // swap-free.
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
        swap: f64_at(r, 112)?,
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
#[non_exhaustive]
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

pub const SYMBOL_INFO_LEN: usize = 2993;

/// Everything the terminal knows about a symbol.
///
/// 96 fields in three blocks: integers and single-byte booleans to 144,
/// 52 doubles to 560, then 13 fixed-width string buffers. The layout tiles
/// the payload exactly, which is itself a check on it.
///
/// Four string fields - `basis`, `category`, `formula` and `isin` - were
/// empty in every capture, so their buffer boundaries are inferred from the
/// region they share and the power-of-two widths every other buffer uses.
/// A symbol that populates one of them would confirm the split.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SymbolInfo {
    pub custom: bool,
    pub chart_mode: u32,
    pub select: bool,
    pub visible: bool,
    pub session_deals: i64,
    pub session_buy_orders: i64,
    pub session_sell_orders: i64,
    pub volume: i64,
    pub volumehigh: i64,
    pub volumelow: i64,
    pub time: i64,
    pub digits: u32,
    pub spread: u32,
    pub spread_float: bool,
    pub ticks_bookdepth: u32,
    pub trade_calc_mode: u32,
    pub trade_mode: u32,
    pub start_time: i64,
    pub expiration_time: i64,
    pub trade_stops_level: u32,
    pub trade_freeze_level: u32,
    pub trade_exemode: u32,
    pub swap_mode: u32,
    pub swap_rollover3days: u32,
    pub margin_hedged_use_leg: bool,
    pub expiration_mode: u32,
    pub filling_mode: u32,
    pub order_mode: u32,
    pub order_gtc_mode: u32,
    pub option_mode: u32,
    pub option_right: u32,
    pub bid: f64,
    pub bidhigh: f64,
    pub bidlow: f64,
    pub ask: f64,
    pub askhigh: f64,
    pub asklow: f64,
    pub last: f64,
    pub lasthigh: f64,
    pub lastlow: f64,
    pub volume_real: f64,
    pub volumehigh_real: f64,
    pub volumelow_real: f64,
    pub option_strike: f64,
    pub point: f64,
    pub trade_tick_value: f64,
    pub trade_tick_value_profit: f64,
    pub trade_tick_value_loss: f64,
    pub trade_tick_size: f64,
    pub trade_contract_size: f64,
    pub trade_accrued_interest: f64,
    pub trade_face_value: f64,
    pub trade_liquidity_rate: f64,
    pub volume_min: f64,
    pub volume_max: f64,
    pub volume_step: f64,
    pub volume_limit: f64,
    pub swap_long: f64,
    pub swap_short: f64,
    pub margin_initial: f64,
    pub margin_maintenance: f64,
    pub session_volume: f64,
    pub session_turnover: f64,
    pub session_interest: f64,
    pub session_buy_orders_volume: f64,
    pub session_sell_orders_volume: f64,
    pub session_open: f64,
    pub session_close: f64,
    pub session_aw: f64,
    pub session_price_settlement: f64,
    pub session_price_limit_min: f64,
    pub session_price_limit_max: f64,
    pub margin_hedged: f64,
    pub price_change: f64,
    pub price_volatility: f64,
    pub price_theoretical: f64,
    pub price_greeks_delta: f64,
    pub price_greeks_theta: f64,
    pub price_greeks_gamma: f64,
    pub price_greeks_vega: f64,
    pub price_greeks_rho: f64,
    pub price_greeks_omega: f64,
    pub price_sensitivity: f64,
    pub basis: String,
    pub category: String,
    pub currency_base: String,
    pub currency_profit: String,
    pub currency_margin: String,
    pub bank: String,
    pub description: String,
    pub exchange: String,
    pub formula: String,
    pub isin: String,
    pub page: String,
    pub path: String,
    pub name: String,
}

pub fn decode_symbol_info(p: &[u8]) -> Result<SymbolInfo> {
    if p.len() < SYMBOL_INFO_LEN {
        return Err(CodecError::Truncated);
    }
    Ok(SymbolInfo {
        custom: bool_at(p, 0)?,
        chart_mode: u32_at(p, 1)?,
        select: bool_at(p, 5)?,
        visible: bool_at(p, 6)?,
        session_deals: i64_at(p, 7)?,
        session_buy_orders: i64_at(p, 15)?,
        session_sell_orders: i64_at(p, 23)?,
        volume: i64_at(p, 31)?,
        volumehigh: i64_at(p, 39)?,
        volumelow: i64_at(p, 47)?,
        time: i64_at(p, 55)?,
        digits: u32_at(p, 63)?,
        spread: u32_at(p, 67)?,
        spread_float: bool_at(p, 71)?,
        ticks_bookdepth: u32_at(p, 72)?,
        trade_calc_mode: u32_at(p, 76)?,
        trade_mode: u32_at(p, 80)?,
        start_time: i64_at(p, 84)?,
        expiration_time: i64_at(p, 92)?,
        trade_stops_level: u32_at(p, 100)?,
        trade_freeze_level: u32_at(p, 104)?,
        trade_exemode: u32_at(p, 108)?,
        swap_mode: u32_at(p, 112)?,
        swap_rollover3days: u32_at(p, 116)?,
        margin_hedged_use_leg: bool_at(p, 120)?,
        expiration_mode: u32_at(p, 121)?,
        filling_mode: u32_at(p, 125)?,
        order_mode: u32_at(p, 129)?,
        order_gtc_mode: u32_at(p, 133)?,
        option_mode: u32_at(p, 137)?,
        option_right: u32_at(p, 141)?,
        bid: f64_at(p, 145)?,
        bidhigh: f64_at(p, 153)?,
        bidlow: f64_at(p, 161)?,
        ask: f64_at(p, 169)?,
        askhigh: f64_at(p, 177)?,
        asklow: f64_at(p, 185)?,
        last: f64_at(p, 193)?,
        lasthigh: f64_at(p, 201)?,
        lastlow: f64_at(p, 209)?,
        volume_real: f64_at(p, 217)?,
        volumehigh_real: f64_at(p, 225)?,
        volumelow_real: f64_at(p, 233)?,
        option_strike: f64_at(p, 241)?,
        point: f64_at(p, 249)?,
        trade_tick_value: f64_at(p, 257)?,
        trade_tick_value_profit: f64_at(p, 265)?,
        trade_tick_value_loss: f64_at(p, 273)?,
        trade_tick_size: f64_at(p, 281)?,
        trade_contract_size: f64_at(p, 289)?,
        trade_accrued_interest: f64_at(p, 297)?,
        trade_face_value: f64_at(p, 305)?,
        trade_liquidity_rate: f64_at(p, 313)?,
        volume_min: f64_at(p, 321)?,
        volume_max: f64_at(p, 329)?,
        volume_step: f64_at(p, 337)?,
        volume_limit: f64_at(p, 345)?,
        swap_long: f64_at(p, 353)?,
        swap_short: f64_at(p, 361)?,
        margin_initial: f64_at(p, 369)?,
        margin_maintenance: f64_at(p, 377)?,
        session_volume: f64_at(p, 385)?,
        session_turnover: f64_at(p, 393)?,
        session_interest: f64_at(p, 401)?,
        session_buy_orders_volume: f64_at(p, 409)?,
        session_sell_orders_volume: f64_at(p, 417)?,
        session_open: f64_at(p, 425)?,
        session_close: f64_at(p, 433)?,
        session_aw: f64_at(p, 441)?,
        session_price_settlement: f64_at(p, 449)?,
        session_price_limit_min: f64_at(p, 457)?,
        session_price_limit_max: f64_at(p, 465)?,
        margin_hedged: f64_at(p, 473)?,
        price_change: f64_at(p, 481)?,
        price_volatility: f64_at(p, 489)?,
        price_theoretical: f64_at(p, 497)?,
        price_greeks_delta: f64_at(p, 505)?,
        price_greeks_theta: f64_at(p, 513)?,
        price_greeks_gamma: f64_at(p, 521)?,
        price_greeks_vega: f64_at(p, 529)?,
        price_greeks_rho: f64_at(p, 537)?,
        price_greeks_omega: f64_at(p, 545)?,
        price_sensitivity: f64_at(p, 553)?,
        basis: str_at(p, 561, 64)?,
        category: str_at(p, 625, 128)?,
        currency_base: str_at(p, 753, 32)?,
        currency_profit: str_at(p, 785, 32)?,
        currency_margin: str_at(p, 817, 32)?,
        bank: str_at(p, 849, 512)?,
        description: str_at(p, 1361, 128)?,
        exchange: str_at(p, 1489, 128)?,
        formula: str_at(p, 1617, 512)?,
        isin: str_at(p, 2129, 32)?,
        page: str_at(p, 2161, 512)?,
        path: str_at(p, 2673, 256)?,
        name: str_at(p, 2929, 64)?,
    })
}

/// Decode a `symbols_get` reply: a count, then one `SymbolInfo` per symbol.
///
/// This is the largest reply the protocol sends - 730 symbols at 2,993 bytes
/// each is over two megabytes - so prefer `symbols_total` when only the count
/// is wanted.
pub fn decode_symbols(p: &[u8]) -> Result<Vec<SymbolInfo>> {
    records(p, SYMBOL_INFO_LEN)?
        .into_iter()
        .map(decode_symbol_info)
        .collect()
}
