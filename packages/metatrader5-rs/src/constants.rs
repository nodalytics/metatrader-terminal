//! Constants and enumerations the terminal uses.
//!
//! Values are taken from the terminal itself, by reading them out of a
//! running `MetaTrader5` package rather than transcribing a table. The
//! numbers are facts about the protocol; the names and docs here are ours.
//!
//! Generated once and committed, so the crate has no build-time dependency
//! on the Python package.

/// A chart period.
///
/// Not a plain index: H1 is 1 | 0x4000 and W1 is 1 | 0x8000.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Timeframe {
    /// `TIMEFRAME_M1`
    M1 = 1,
    /// `TIMEFRAME_M2`
    M2 = 2,
    /// `TIMEFRAME_M3`
    M3 = 3,
    /// `TIMEFRAME_M4`
    M4 = 4,
    /// `TIMEFRAME_M5`
    M5 = 5,
    /// `TIMEFRAME_M6`
    M6 = 6,
    /// `TIMEFRAME_M10`
    M10 = 10,
    /// `TIMEFRAME_M12`
    M12 = 12,
    /// `TIMEFRAME_M15`
    M15 = 15,
    /// `TIMEFRAME_M20`
    M20 = 20,
    /// `TIMEFRAME_M30`
    M30 = 30,
    /// `TIMEFRAME_H1`
    H1 = 16385,
    /// `TIMEFRAME_H2`
    H2 = 16386,
    /// `TIMEFRAME_H3`
    H3 = 16387,
    /// `TIMEFRAME_H4`
    H4 = 16388,
    /// `TIMEFRAME_H6`
    H6 = 16390,
    /// `TIMEFRAME_H8`
    H8 = 16392,
    /// `TIMEFRAME_H12`
    H12 = 16396,
    /// `TIMEFRAME_D1`
    D1 = 16408,
    /// `TIMEFRAME_W1`
    W1 = 32769,
    /// `TIMEFRAME_MN1`
    Mn1 = 49153,
}

impl Timeframe {
    /// The value the wire carries.
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    /// How long one bar of this timeframe spans.
    ///
    /// Nominal for `W1` and `Mn1`: a calendar month is not a fixed length, and
    /// a live terminal put 31 days between consecutive `Mn1` bars at the time
    /// of measuring. Treat those two as the scale, not as arithmetic.
    ///
    /// Worth having because the encoding does not read as a duration: `D1`
    /// carries 16408, which is `16384 + 24`, so taking the value for minutes
    /// makes a daily bar eleven days long.
    pub fn duration(self) -> std::time::Duration {
        let v = self as u32;
        let secs = if v < 16384 {
            u64::from(v) * 60
        } else if v < 32768 {
            u64::from(v - 16384) * 3600
        } else if v < 49152 {
            u64::from(v - 32768) * 7 * 86400
        } else {
            u64::from(v - 49152) * 31 * 86400
        };
        std::time::Duration::from_secs(secs)
    }

    /// Recover a variant, or `None` for a value this crate does not know.
    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            1 => Some(Self::M1),
            2 => Some(Self::M2),
            3 => Some(Self::M3),
            4 => Some(Self::M4),
            5 => Some(Self::M5),
            6 => Some(Self::M6),
            10 => Some(Self::M10),
            12 => Some(Self::M12),
            15 => Some(Self::M15),
            20 => Some(Self::M20),
            30 => Some(Self::M30),
            16385 => Some(Self::H1),
            16386 => Some(Self::H2),
            16387 => Some(Self::H3),
            16388 => Some(Self::H4),
            16390 => Some(Self::H6),
            16392 => Some(Self::H8),
            16396 => Some(Self::H12),
            16408 => Some(Self::D1),
            32769 => Some(Self::W1),
            49153 => Some(Self::Mn1),
            _ => None,
        }
    }
}

/// What a trade request asks the venue to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TradeAction {
    /// `TRADE_ACTION_DEAL`
    Deal = 1,
    /// `TRADE_ACTION_PENDING`
    Pending = 5,
    /// `TRADE_ACTION_SLTP`
    Sltp = 6,
    /// `TRADE_ACTION_MODIFY`
    Modify = 7,
    /// `TRADE_ACTION_REMOVE`
    Remove = 8,
    /// `TRADE_ACTION_CLOSE_BY`
    CloseBy = 10,
}

impl TradeAction {
    /// The value the wire carries.
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    /// Recover a variant, or `None` for a value this crate does not know.
    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            1 => Some(Self::Deal),
            5 => Some(Self::Pending),
            6 => Some(Self::Sltp),
            7 => Some(Self::Modify),
            8 => Some(Self::Remove),
            10 => Some(Self::CloseBy),
            _ => None,
        }
    }
}

/// The kind of order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OrderType {
    /// `ORDER_TYPE_BUY`
    Buy = 0,
    /// `ORDER_TYPE_SELL`
    Sell = 1,
    /// `ORDER_TYPE_BUY_LIMIT`
    BuyLimit = 2,
    /// `ORDER_TYPE_SELL_LIMIT`
    SellLimit = 3,
    /// `ORDER_TYPE_BUY_STOP`
    BuyStop = 4,
    /// `ORDER_TYPE_SELL_STOP`
    SellStop = 5,
    /// `ORDER_TYPE_BUY_STOP_LIMIT`
    BuyStopLimit = 6,
    /// `ORDER_TYPE_SELL_STOP_LIMIT`
    SellStopLimit = 7,
    /// `ORDER_TYPE_CLOSE_BY`
    CloseBy = 8,
}

impl OrderType {
    /// The value the wire carries.
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    /// Recover a variant, or `None` for a value this crate does not know.
    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Buy),
            1 => Some(Self::Sell),
            2 => Some(Self::BuyLimit),
            3 => Some(Self::SellLimit),
            4 => Some(Self::BuyStop),
            5 => Some(Self::SellStop),
            6 => Some(Self::BuyStopLimit),
            7 => Some(Self::SellStopLimit),
            8 => Some(Self::CloseBy),
            _ => None,
        }
    }
}

/// How much partial fill is acceptable.
///
/// A venue that rejects one of these answers retcode 10030.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OrderFilling {
    /// `ORDER_FILLING_FOK`
    Fok = 0,
    /// `ORDER_FILLING_IOC`
    Ioc = 1,
    /// `ORDER_FILLING_RETURN`
    Return = 2,
    /// `ORDER_FILLING_BOC`
    Boc = 3,
}

impl OrderFilling {
    /// The value the wire carries.
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    /// Recover a variant, or `None` for a value this crate does not know.
    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Fok),
            1 => Some(Self::Ioc),
            2 => Some(Self::Return),
            3 => Some(Self::Boc),
            _ => None,
        }
    }
}

/// How long an order stays live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum OrderTime {
    /// `ORDER_TIME_GTC`
    Gtc = 0,
    /// `ORDER_TIME_DAY`
    Day = 1,
    /// `ORDER_TIME_SPECIFIED`
    Specified = 2,
    /// `ORDER_TIME_SPECIFIED_DAY`
    SpecifiedDay = 3,
}

impl OrderTime {
    /// The value the wire carries.
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    /// Recover a variant, or `None` for a value this crate does not know.
    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Gtc),
            1 => Some(Self::Day),
            2 => Some(Self::Specified),
            3 => Some(Self::SpecifiedDay),
            _ => None,
        }
    }
}

/// What a deal did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum DealType {
    /// `DEAL_TYPE_BUY`
    Buy = 0,
    /// `DEAL_TYPE_SELL`
    Sell = 1,
    /// `DEAL_TYPE_BALANCE`
    Balance = 2,
    /// `DEAL_TYPE_CREDIT`
    Credit = 3,
    /// `DEAL_TYPE_CHARGE`
    Charge = 4,
    /// `DEAL_TYPE_CORRECTION`
    Correction = 5,
    /// `DEAL_TYPE_BONUS`
    Bonus = 6,
    /// `DEAL_TYPE_COMMISSION`
    Commission = 7,
    /// `DEAL_TYPE_COMMISSION_DAILY`
    CommissionDaily = 8,
    /// `DEAL_TYPE_COMMISSION_MONTHLY`
    CommissionMonthly = 9,
    /// `DEAL_TYPE_COMMISSION_AGENT_DAILY`
    CommissionAgentDaily = 10,
    /// `DEAL_TYPE_COMMISSION_AGENT_MONTHLY`
    CommissionAgentMonthly = 11,
    /// `DEAL_TYPE_INTEREST`
    Interest = 12,
    /// `DEAL_TYPE_BUY_CANCELED`
    BuyCanceled = 13,
    /// `DEAL_TYPE_SELL_CANCELED`
    SellCanceled = 14,
}

impl DealType {
    /// The value the wire carries.
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    /// Recover a variant, or `None` for a value this crate does not know.
    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Buy),
            1 => Some(Self::Sell),
            2 => Some(Self::Balance),
            3 => Some(Self::Credit),
            4 => Some(Self::Charge),
            5 => Some(Self::Correction),
            6 => Some(Self::Bonus),
            7 => Some(Self::Commission),
            8 => Some(Self::CommissionDaily),
            9 => Some(Self::CommissionMonthly),
            10 => Some(Self::CommissionAgentDaily),
            11 => Some(Self::CommissionAgentMonthly),
            12 => Some(Self::Interest),
            13 => Some(Self::BuyCanceled),
            14 => Some(Self::SellCanceled),
            _ => None,
        }
    }
}

/// Which way a position faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PositionType {
    /// `POSITION_TYPE_BUY`
    Buy = 0,
    /// `POSITION_TYPE_SELL`
    Sell = 1,
}

impl PositionType {
    /// The value the wire carries.
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    /// Recover a variant, or `None` for a value this crate does not know.
    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            0 => Some(Self::Buy),
            1 => Some(Self::Sell),
            _ => None,
        }
    }
}

/// A depth-of-market level's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BookTypeRaw {
    /// `BOOK_TYPE_SELL`
    Sell = 1,
    /// `BOOK_TYPE_BUY`
    Buy = 2,
    /// `BOOK_TYPE_SELL_MARKET`
    SellMarket = 3,
    /// `BOOK_TYPE_BUY_MARKET`
    BuyMarket = 4,
}

impl BookTypeRaw {
    /// The value the wire carries.
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    /// Recover a variant, or `None` for a value this crate does not know.
    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            1 => Some(Self::Sell),
            2 => Some(Self::Buy),
            3 => Some(Self::SellMarket),
            4 => Some(Self::BuyMarket),
            _ => None,
        }
    }
}

/// Every other constant the terminal defines, by its own name.
///
/// Kept flat rather than grouped: these are looked up against the
/// terminal's documentation, so matching its spelling matters more than
/// a tidy taxonomy.
pub mod raw {
    pub const ACCOUNT_MARGIN_MODE_EXCHANGE: i64 = 1;
    pub const ACCOUNT_MARGIN_MODE_RETAIL_HEDGING: i64 = 2;
    pub const ACCOUNT_MARGIN_MODE_RETAIL_NETTING: i64 = 0;
    pub const ACCOUNT_STOPOUT_MODE_MONEY: i64 = 1;
    pub const ACCOUNT_STOPOUT_MODE_PERCENT: i64 = 0;
    pub const ACCOUNT_TRADE_MODE_CONTEST: i64 = 1;
    pub const ACCOUNT_TRADE_MODE_DEMO: i64 = 0;
    pub const ACCOUNT_TRADE_MODE_REAL: i64 = 2;
    pub const COPY_TICKS_ALL: i64 = -1;
    pub const COPY_TICKS_INFO: i64 = 1;
    pub const COPY_TICKS_TRADE: i64 = 2;
    pub const DAY_OF_WEEK_FRIDAY: i64 = 5;
    pub const DAY_OF_WEEK_MONDAY: i64 = 1;
    pub const DAY_OF_WEEK_SATURDAY: i64 = 6;
    pub const DAY_OF_WEEK_SUNDAY: i64 = 0;
    pub const DAY_OF_WEEK_THURSDAY: i64 = 4;
    pub const DAY_OF_WEEK_TUESDAY: i64 = 2;
    pub const DAY_OF_WEEK_WEDNESDAY: i64 = 3;
    pub const DEAL_DIVIDEND: i64 = 15;
    pub const DEAL_DIVIDEND_FRANKED: i64 = 16;
    pub const DEAL_ENTRY_IN: i64 = 0;
    pub const DEAL_ENTRY_INOUT: i64 = 2;
    pub const DEAL_ENTRY_OUT: i64 = 1;
    pub const DEAL_ENTRY_OUT_BY: i64 = 3;
    pub const DEAL_REASON_CLIENT: i64 = 0;
    pub const DEAL_REASON_EXPERT: i64 = 3;
    pub const DEAL_REASON_MOBILE: i64 = 1;
    pub const DEAL_REASON_ROLLOVER: i64 = 7;
    pub const DEAL_REASON_SL: i64 = 4;
    pub const DEAL_REASON_SO: i64 = 6;
    pub const DEAL_REASON_SPLIT: i64 = 9;
    pub const DEAL_REASON_TP: i64 = 5;
    pub const DEAL_REASON_VMARGIN: i64 = 8;
    pub const DEAL_REASON_WEB: i64 = 2;
    pub const DEAL_TAX: i64 = 17;
    pub const ORDER_REASON_CLIENT: i64 = 0;
    pub const ORDER_REASON_EXPERT: i64 = 3;
    pub const ORDER_REASON_MOBILE: i64 = 1;
    pub const ORDER_REASON_SL: i64 = 4;
    pub const ORDER_REASON_SO: i64 = 6;
    pub const ORDER_REASON_TP: i64 = 5;
    pub const ORDER_REASON_WEB: i64 = 2;
    pub const ORDER_STATE_CANCELED: i64 = 2;
    pub const ORDER_STATE_EXPIRED: i64 = 6;
    pub const ORDER_STATE_FILLED: i64 = 4;
    pub const ORDER_STATE_PARTIAL: i64 = 3;
    pub const ORDER_STATE_PLACED: i64 = 1;
    pub const ORDER_STATE_REJECTED: i64 = 5;
    pub const ORDER_STATE_REQUEST_ADD: i64 = 7;
    pub const ORDER_STATE_REQUEST_CANCEL: i64 = 9;
    pub const ORDER_STATE_REQUEST_MODIFY: i64 = 8;
    pub const ORDER_STATE_STARTED: i64 = 0;
    pub const POSITION_REASON_CLIENT: i64 = 0;
    pub const POSITION_REASON_EXPERT: i64 = 3;
    pub const POSITION_REASON_MOBILE: i64 = 1;
    pub const POSITION_REASON_WEB: i64 = 2;
    pub const RES_E_AUTH_FAILED: i64 = -6;
    pub const RES_E_AUTO_TRADING_DISABLED: i64 = -8;
    pub const RES_E_FAIL: i64 = -1;
    pub const RES_E_INTERNAL_FAIL: i64 = -10000;
    pub const RES_E_INTERNAL_FAIL_CONNECT: i64 = -10004;
    pub const RES_E_INTERNAL_FAIL_INIT: i64 = -10003;
    pub const RES_E_INTERNAL_FAIL_RECEIVE: i64 = -10002;
    pub const RES_E_INTERNAL_FAIL_SEND: i64 = -10001;
    pub const RES_E_INTERNAL_FAIL_TIMEOUT: i64 = -10005;
    pub const RES_E_INVALID_PARAMS: i64 = -2;
    pub const RES_E_INVALID_VERSION: i64 = -5;
    pub const RES_E_NOT_FOUND: i64 = -4;
    pub const RES_E_NO_MEMORY: i64 = -3;
    pub const RES_E_UNSUPPORTED: i64 = -7;
    pub const RES_S_OK: i64 = 1;
    pub const SYMBOL_CALC_MODE_CFD: i64 = 2;
    pub const SYMBOL_CALC_MODE_CFDINDEX: i64 = 3;
    pub const SYMBOL_CALC_MODE_CFDLEVERAGE: i64 = 4;
    pub const SYMBOL_CALC_MODE_EXCH_BONDS: i64 = 37;
    pub const SYMBOL_CALC_MODE_EXCH_BONDS_MOEX: i64 = 39;
    pub const SYMBOL_CALC_MODE_EXCH_FUTURES: i64 = 33;
    pub const SYMBOL_CALC_MODE_EXCH_OPTIONS: i64 = 34;
    pub const SYMBOL_CALC_MODE_EXCH_OPTIONS_MARGIN: i64 = 36;
    pub const SYMBOL_CALC_MODE_EXCH_STOCKS: i64 = 32;
    pub const SYMBOL_CALC_MODE_EXCH_STOCKS_MOEX: i64 = 38;
    pub const SYMBOL_CALC_MODE_FOREX: i64 = 0;
    pub const SYMBOL_CALC_MODE_FOREX_NO_LEVERAGE: i64 = 5;
    pub const SYMBOL_CALC_MODE_FUTURES: i64 = 1;
    pub const SYMBOL_CALC_MODE_SERV_COLLATERAL: i64 = 64;
    pub const SYMBOL_CHART_MODE_BID: i64 = 0;
    pub const SYMBOL_CHART_MODE_LAST: i64 = 1;
    pub const SYMBOL_OPTION_MODE_AMERICAN: i64 = 1;
    pub const SYMBOL_OPTION_MODE_EUROPEAN: i64 = 0;
    pub const SYMBOL_OPTION_RIGHT_CALL: i64 = 0;
    pub const SYMBOL_OPTION_RIGHT_PUT: i64 = 1;
    pub const SYMBOL_ORDERS_DAILY: i64 = 1;
    pub const SYMBOL_ORDERS_DAILY_NO_STOPS: i64 = 2;
    pub const SYMBOL_ORDERS_GTC: i64 = 0;
    pub const SYMBOL_SWAP_MODE_CURRENCY_DEPOSIT: i64 = 4;
    pub const SYMBOL_SWAP_MODE_CURRENCY_MARGIN: i64 = 3;
    pub const SYMBOL_SWAP_MODE_CURRENCY_SYMBOL: i64 = 2;
    pub const SYMBOL_SWAP_MODE_DISABLED: i64 = 0;
    pub const SYMBOL_SWAP_MODE_INTEREST_CURRENT: i64 = 5;
    pub const SYMBOL_SWAP_MODE_INTEREST_OPEN: i64 = 6;
    pub const SYMBOL_SWAP_MODE_POINTS: i64 = 1;
    pub const SYMBOL_SWAP_MODE_REOPEN_BID: i64 = 8;
    pub const SYMBOL_SWAP_MODE_REOPEN_CURRENT: i64 = 7;
    pub const SYMBOL_TRADE_EXECUTION_EXCHANGE: i64 = 3;
    pub const SYMBOL_TRADE_EXECUTION_INSTANT: i64 = 1;
    pub const SYMBOL_TRADE_EXECUTION_MARKET: i64 = 2;
    pub const SYMBOL_TRADE_EXECUTION_REQUEST: i64 = 0;
    pub const SYMBOL_TRADE_MODE_CLOSEONLY: i64 = 3;
    pub const SYMBOL_TRADE_MODE_DISABLED: i64 = 0;
    pub const SYMBOL_TRADE_MODE_FULL: i64 = 4;
    pub const SYMBOL_TRADE_MODE_LONGONLY: i64 = 1;
    pub const SYMBOL_TRADE_MODE_SHORTONLY: i64 = 2;
    pub const TICK_FLAG_ASK: i64 = 4;
    pub const TICK_FLAG_BID: i64 = 2;
    pub const TICK_FLAG_BUY: i64 = 32;
    pub const TICK_FLAG_LAST: i64 = 8;
    pub const TICK_FLAG_SELL: i64 = 64;
    pub const TICK_FLAG_VOLUME: i64 = 16;
    pub const TRADE_RETCODE_CANCEL: i64 = 10007;
    pub const TRADE_RETCODE_CLIENT_DISABLES_AT: i64 = 10027;
    pub const TRADE_RETCODE_CLOSE_ONLY: i64 = 10044;
    pub const TRADE_RETCODE_CLOSE_ORDER_EXIST: i64 = 10039;
    pub const TRADE_RETCODE_CONNECTION: i64 = 10031;
    pub const TRADE_RETCODE_DONE: i64 = 10009;
    pub const TRADE_RETCODE_DONE_PARTIAL: i64 = 10010;
    pub const TRADE_RETCODE_ERROR: i64 = 10011;
    pub const TRADE_RETCODE_FIFO_CLOSE: i64 = 10045;
    pub const TRADE_RETCODE_FROZEN: i64 = 10029;
    pub const TRADE_RETCODE_INVALID: i64 = 10013;
    pub const TRADE_RETCODE_INVALID_CLOSE_VOLUME: i64 = 10038;
    pub const TRADE_RETCODE_INVALID_EXPIRATION: i64 = 10022;
    pub const TRADE_RETCODE_INVALID_FILL: i64 = 10030;
    pub const TRADE_RETCODE_INVALID_ORDER: i64 = 10035;
    pub const TRADE_RETCODE_INVALID_PRICE: i64 = 10015;
    pub const TRADE_RETCODE_INVALID_STOPS: i64 = 10016;
    pub const TRADE_RETCODE_INVALID_VOLUME: i64 = 10014;
    pub const TRADE_RETCODE_LIMIT_ORDERS: i64 = 10033;
    pub const TRADE_RETCODE_LIMIT_POSITIONS: i64 = 10040;
    pub const TRADE_RETCODE_LIMIT_VOLUME: i64 = 10034;
    pub const TRADE_RETCODE_LOCKED: i64 = 10028;
    pub const TRADE_RETCODE_LONG_ONLY: i64 = 10042;
    pub const TRADE_RETCODE_MARKET_CLOSED: i64 = 10018;
    pub const TRADE_RETCODE_NO_CHANGES: i64 = 10025;
    pub const TRADE_RETCODE_NO_MONEY: i64 = 10019;
    pub const TRADE_RETCODE_ONLY_REAL: i64 = 10032;
    pub const TRADE_RETCODE_ORDER_CHANGED: i64 = 10023;
    pub const TRADE_RETCODE_PLACED: i64 = 10008;
    pub const TRADE_RETCODE_POSITION_CLOSED: i64 = 10036;
    pub const TRADE_RETCODE_PRICE_CHANGED: i64 = 10020;
    pub const TRADE_RETCODE_PRICE_OFF: i64 = 10021;
    pub const TRADE_RETCODE_REJECT: i64 = 10006;
    pub const TRADE_RETCODE_REJECT_CANCEL: i64 = 10041;
    pub const TRADE_RETCODE_REQUOTE: i64 = 10004;
    pub const TRADE_RETCODE_SERVER_DISABLES_AT: i64 = 10026;
    pub const TRADE_RETCODE_SHORT_ONLY: i64 = 10043;
    pub const TRADE_RETCODE_TIMEOUT: i64 = 10012;
    pub const TRADE_RETCODE_TOO_MANY_REQUESTS: i64 = 10024;
    pub const TRADE_RETCODE_TRADE_DISABLED: i64 = 10017;
}
