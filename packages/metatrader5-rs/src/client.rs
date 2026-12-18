//! A request/response client over one terminal connection.
//!
//! Generic over the transport so the protocol logic is testable without a
//! terminal; `connect`/`connect_auto` supply the Windows pipe.

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use crate::codec::{encode_request, read_response, Arg, CodecError, Response};
use crate::constants::{OrderType, Timeframe};
use crate::structs::{
    decode_account_info, decode_deals, decode_orders, decode_positions, decode_symbol_info,
    decode_symbols, decode_terminal_info, AccountInfo, SymbolInfo, TerminalInfo, TradeDeal,
    TradeOrder, TradePosition,
};
use crate::trade::{
    decode_trade_check_result, decode_trade_result, TradeCheckResult, TradeRequest, TradeResult,
    TRADE_CHECK_RESULT_LEN,
};
use crate::types::{decode_book, decode_rates, MqlBookInfo, MqlRates, MqlTick, RECORD_LEN};

/// How long to wait for the terminal to settle before trusting `connected`.
/// A refusal was measured dropping the link within about 60ms; this leaves
/// room above that without making a successful login feel slow.
const LOGIN_SETTLE: Duration = Duration::from_millis(250);

/// How long a login may take to come back, measured at about 1.2s.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10);

/// How often to re-read `connected` while waiting.
const LOGIN_POLL: Duration = Duration::from_millis(50);

/// `market_book_add` refuses a symbol that serves no depth with this status.
const NO_BOOK_FOR_SYMBOL: u32 = 0xffff_ffff;

/// `market_book_get` reports "no depth right now" with this status.
const BOOK_EMPTY: u32 = 0xffff_fffe;

/// Command ids, as observed on the wire.
pub mod cmd {
    pub const HANDSHAKE: u32 = 4;
    pub const COPY_RATES_FROM_POS: u32 = 108;
    pub const SYMBOL_INFO_TICK: u32 = 172;
    pub const COPY_TICKS_FROM: u32 = 104;
    pub const COPY_TICKS_RANGE: u32 = 105;
    pub const LOGIN: u32 = 5;
    pub const POSITIONS_GET: u32 = 121;
    pub const ORDERS_GET: u32 = 131;
    pub const HISTORY_DEALS: u32 = 151;
    pub const ORDER_CHECK: u32 = 160;
    pub const ORDER_SEND: u32 = 161;
    pub const SYMBOL_INFO: u32 = 170;
    pub const TERMINAL_INFO: u32 = 180;
    pub const ACCOUNT_INFO: u32 = 190;
    pub const MARKET_BOOK_ADD: u32 = 191;
    pub const MARKET_BOOK_RELEASE: u32 = 192;
    pub const VERSION: u32 = 1;
    pub const COPY_RATES_FROM: u32 = 106;
    pub const COPY_RATES_RANGE: u32 = 107;
    pub const POSITIONS_TOTAL: u32 = 120;
    pub const ORDERS_TOTAL: u32 = 130;
    pub const HISTORY_ORDERS_TOTAL: u32 = 140;
    pub const HISTORY_ORDERS_GET: u32 = 141;
    pub const HISTORY_DEALS_TOTAL: u32 = 150;
    pub const ORDER_CALC_MARGIN: u32 = 162;
    pub const ORDER_CALC_PROFIT: u32 = 163;
    pub const SYMBOL_SELECT: u32 = 171;
    pub const SYMBOLS_TOTAL: u32 = 173;
    pub const SYMBOLS_GET: u32 = 174;
    pub const MARKET_BOOK_GET: u32 = 193;
}

/// What can go wrong talking to the terminal.
#[derive(Debug)]
#[non_exhaustive]
pub enum ClientError {
    /// No terminal pipe was found, or more than one was.
    Discovery(usize),
    /// Pipe enumeration is not available here, so a name must be supplied.
    /// Wine is the case that matters: it answers with an OS error rather than
    /// an empty list, and the terminal may be perfectly healthy.
    EnumerationUnavailable(std::io::Error),
    /// The terminal answered a different command than was asked.
    Mismatch {
        sent: u32,
        got: u32,
    },
    /// `reconnect` was called on a client wrapped around a caller's own
    /// transport, which this crate has no way to rebuild.
    Unreconnectable,
    /// The terminal refused a command, naming which one.
    ///
    /// The same status means different things per command - a symbol with no
    /// depth and a symbol that does not exist both answer `market_book_add`
    /// with -1 - so the command is part of the diagnosis, not decoration.
    Refused {
        cmd: u32,
        status: u32,
    },
    /// A reply carried a payload of the wrong size for its type, which means
    /// the record layout changed and decoding it would invent plausible data.
    PayloadSize {
        cmd: u32,
        expected: usize,
        got: usize,
    },
    /// The process serving the pipe is not the terminal that was asked for.
    ///
    /// The pipe name is derived from a path by a published rule, so another
    /// local process can create that name first. Credentials are never sent
    /// to a server whose identity has not been confirmed.
    ImpostorServer {
        expected: String,
        actual: String,
    },

    /// Credentials were offered on a connection whose server was never
    /// identified. Connect by terminal path, which verifies it.
    ServerNotVerified,
    /// An earlier error left unread bytes in the pipe. Every later reply would
    /// be offset by a frame, and a same-command reply would decode cleanly as
    /// the wrong symbol's data, so the connection refuses further use.
    Poisoned,
    Codec(CodecError),
    Io(std::io::Error),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Discovery(0) => write!(f, "no terminal pipe found"),
            Self::Discovery(n) => write!(f, "{n} terminal pipes found, expected one"),
            Self::EnumerationUnavailable(e) => {
                write!(f, "cannot list pipes here ({e}); supply a pipe name")
            }
            Self::Mismatch { sent, got } => write!(f, "sent command {sent}, got {got}"),
            Self::Unreconnectable => write!(
                f,
                "this client wraps a transport it did not open, so it cannot reopen it"
            ),
            Self::Refused { cmd, status } => {
                let call = cmd_name(*cmd).unwrap_or("an unknown command");
                match crate::codec::status_name(*status) {
                    Some(name) => write!(
                        f,
                        "the terminal refused {call} (cmd {cmd}) with {} ({name})",
                        *status as i32
                    ),
                    None => write!(
                        f,
                        "the terminal refused {call} (cmd {cmd}) with status {}",
                        *status as i32
                    ),
                }
            }
            Self::PayloadSize { cmd, expected, got } => {
                write!(f, "command {cmd} returned {got} bytes, expected {expected}")
            }
            Self::ImpostorServer { expected, actual } => write!(
                f,
                "the pipe is served by {actual}, not the expected {expected}"
            ),
            Self::ServerNotVerified => write!(
                f,
                "refusing to send credentials to an unidentified pipe server"
            ),
            Self::Poisoned => write!(
                f,
                "connection desynchronised by an earlier error; reconnect"
            ),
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
pub struct Client<T: Read + Write> {
    transport: T,
    poisoned: bool,
    /// The terminal whose identity was confirmed, where one was. Cleared
    /// whenever the connection is replaced, and set again only by a check that
    /// passed on the new one.
    verified_exe: Option<String>,
    /// The terminal this connection is required to be served by, kept separate
    /// from the result of checking it. A failed check must not erase what was
    /// expected, or the next reconnect has nothing to compare against and
    /// silently accepts whatever answers.
    expected_exe: Option<String>,
    /// How to open this connection again, for clients that opened it
    /// themselves. A caller who supplied their own transport keeps the job of
    /// rebuilding it, because only they know how.
    reopen: Option<(String, Duration)>,
}

impl<T: Read + Write> Client<T> {
    /// Wrap an already-open transport.
    pub fn with_transport(transport: T) -> Self {
        Self {
            transport,
            poisoned: false,
            verified_exe: None,
            expected_exe: None,
            reopen: None,
        }
    }

    /// Whether this connection knows how to reopen itself.
    ///
    /// True for one opened by `connect`, `connect_auto`, `launch` or
    /// `connect_to_terminal`; false for one wrapped around a caller's own
    /// transport, which only they can rebuild.
    pub fn can_reconnect(&self) -> bool {
        self.reopen.is_some()
    }

    /// The terminal whose identity was confirmed, if any.
    ///
    /// `login` refuses an unverified connection, so a caller can ask before
    /// risking credentials rather than learning from the refusal.
    pub fn verified_terminal(&self) -> Option<&str> {
        self.verified_exe.as_deref()
    }

    /// The terminal this connection is required to be served by, if one was
    /// named.
    ///
    /// Deliberately separate from `verified_terminal`: this is what was asked
    /// for, that is what was proven. They differ exactly when a check failed,
    /// which is the case worth being able to inspect - a reconnect that hits
    /// an impostor leaves the requirement standing and the confirmation gone.
    pub fn required_terminal(&self) -> Option<&str> {
        self.expected_exe.as_deref()
    }

    /// Whether an earlier error left the stream misaligned.
    pub fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    #[doc(hidden)]
    pub fn call(&mut self, cmd: u32, args: &[Arg]) -> Result<Response> {
        if self.poisoned {
            return Err(ClientError::Poisoned);
        }
        // Anything that fails from here until a whole frame has been read may
        // leave bytes in the pipe. Only a venue status is safe to continue
        // from, because the frame was fully consumed before it was rejected.
        match self.exchange(cmd, args) {
            Ok(r) => Ok(r),
            // A venue status is the one error safe to continue from, because
            // the frame was fully consumed before it was rejected. Attach the
            // command on the way out: this is the only place that knows it.
            Err(ClientError::Codec(CodecError::Status(status))) => {
                Err(ClientError::Refused { cmd, status })
            }
            Err(e) => {
                self.poisoned = true;
                Err(e)
            }
        }
    }

    fn exchange(&mut self, cmd: u32, args: &[Arg]) -> Result<Response> {
        self.transport.write_all(&encode_request(cmd, args))?;
        self.transport.flush()?;
        let r = read_response(&mut self.transport)?;
        if r.cmd != cmd {
            return Err(ClientError::Mismatch {
                sent: cmd,
                got: r.cmd,
            });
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
        if r.payload.len() != RECORD_LEN {
            return Err(ClientError::PayloadSize {
                cmd: cmd::SYMBOL_INFO_TICK,
                expected: RECORD_LEN,
                got: r.payload.len(),
            });
        }
        Ok(MqlTick::from_bytes(&r.payload)?)
    }

    /// Log the terminal into an account.
    ///
    /// Returns whether the terminal accepted the credentials. Note this
    /// changes which account the *terminal* is attached to, affecting every
    /// other client of it, so it is not something to call speculatively.
    ///
    /// The argument shape comes from a captured frame. It is deliberately not
    /// exercised against a live terminal: a login displaces whatever session
    /// that terminal already holds, and the terminals available to test
    /// against are ones real strategies are attached to.
    pub fn login(&mut self, account: i64, password: &str, server: &str) -> Result<bool> {
        self.login_within(account, password, server, LOGIN_TIMEOUT)
    }

    /// `login`, with a limit on how long to wait for the terminal to settle.
    ///
    /// The command's own reply says nothing. Measured against a live terminal,
    /// a correct and a deliberately wrong password both answer `cmd=5`,
    /// `status=1`, zero-length payload - so a client that reads the reply
    /// reports success for any password at all.
    ///
    /// What actually moves is `terminal_info().connected`:
    ///
    /// - a refused password drops it within about 60ms,
    /// - an accepted one, from a disconnected state, restores it in about 1.2s,
    /// - an accepted one for the account already logged in never drops it.
    ///
    /// Hence the settle wait. Reading `connected` straight away would see the
    /// link a refusal has not yet dropped and call that success. The account
    /// number is no help either: it keeps reporting the requested account while
    /// disconnected.
    pub fn login_within(
        &mut self,
        account: i64,
        password: &str,
        server: &str,
        timeout: Duration,
    ) -> Result<bool> {
        if self.verified_exe.is_none() {
            return Err(ClientError::ServerNotVerified);
        }
        self.call(
            cmd::LOGIN,
            &[
                Arg::U32(0),
                Arg::I64(account),
                Arg::Str(password),
                Arg::Str(server),
            ],
        )?;

        std::thread::sleep(LOGIN_SETTLE);
        let deadline = Instant::now() + timeout;
        loop {
            if self.terminal_info()?.connected {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            std::thread::sleep(LOGIN_POLL);
        }
    }

    /// The terminal's version, build and build date, as `version` reports it.
    ///
    /// The reply is a u32 version, a u32 build, then a length-prefixed string -
    /// 34 bytes for build 6411.
    pub fn version(&mut self) -> Result<(u32, u32, String)> {
        let r = self.call(cmd::VERSION, &[Arg::U32(0)])?;
        if r.payload.len() < 12 {
            return Err(ClientError::PayloadSize {
                cmd: cmd::VERSION,
                expected: 12,
                got: r.payload.len(),
            });
        }
        let version = u32::from_le_bytes(r.payload[0..4].try_into().unwrap());
        let build = u32::from_le_bytes(r.payload[4..8].try_into().unwrap());
        let chars = u32::from_le_bytes(r.payload[8..12].try_into().unwrap()) as usize;
        // The terminal states this length; checked, so a bad one cannot wrap
        // the slice bound on a 32-bit target.
        let end = chars
            .checked_mul(2)
            .and_then(|n| n.checked_add(12))
            .unwrap_or(usize::MAX);
        let date = if r.payload.len() >= end {
            String::from_utf16_lossy(
                &r.payload[12..end]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&c| u16::from_le_bytes(c))
                    .collect::<Vec<u16>>(),
            )
        } else {
            String::new()
        };
        Ok((version, build, date))
    }

    /// How many positions are open. Cheaper than `positions_get` when only the
    /// count is wanted, since that returns 320 bytes per position.
    pub fn positions_total(&mut self) -> Result<u32> {
        self.count(cmd::POSITIONS_TOTAL, &[])
    }

    /// How many orders are working.
    pub fn orders_total(&mut self) -> Result<u32> {
        self.count(cmd::ORDERS_TOTAL, &[])
    }

    /// How many symbols the terminal carries.
    pub fn symbols_total(&mut self) -> Result<u32> {
        self.count(cmd::SYMBOLS_TOTAL, &[])
    }

    /// How many historical orders fall in the interval, in seconds.
    pub fn history_orders_total(&mut self, from: i64, to: i64) -> Result<u32> {
        self.count(cmd::HISTORY_ORDERS_TOTAL, &[Arg::I64(from), Arg::I64(to)])
    }

    /// How many historical deals fall in the interval, in seconds.
    pub fn history_deals_total(&mut self, from: i64, to: i64) -> Result<u32> {
        self.count(cmd::HISTORY_DEALS_TOTAL, &[Arg::I64(from), Arg::I64(to)])
    }

    /// A reply that is one `u32`, as every `*_total` command sends.
    fn count(&mut self, cmd: u32, args: &[Arg]) -> Result<u32> {
        let r = self.call(cmd, args)?;
        if r.payload.len() < 4 {
            return Err(ClientError::PayloadSize {
                cmd,
                expected: 4,
                got: r.payload.len(),
            });
        }
        Ok(u32::from_le_bytes(r.payload[0..4].try_into().unwrap()))
    }

    /// Historical orders in the interval, as `TradeOrder` records.
    ///
    /// The same 340-byte record `orders_get` returns: a reply of 175 orders
    /// measured 59,504 bytes, which is 4 + 175 * 340 exactly.
    pub fn history_orders_get(&mut self, from: i64, to: i64) -> Result<Vec<TradeOrder>> {
        let r = self.call(cmd::HISTORY_ORDERS_GET, &[Arg::I64(from), Arg::I64(to)])?;
        decode_orders(&r.payload).map_err(ClientError::Codec)
    }

    /// Add a symbol to Market Watch, or remove it.
    ///
    /// The reply carries no payload, so success is the status alone.
    pub fn symbol_select(&mut self, symbol: &str, enable: bool) -> Result<()> {
        self.call(
            cmd::SYMBOL_SELECT,
            &[Arg::Str(symbol), Arg::U8(u8::from(enable))],
        )?;
        Ok(())
    }

    /// Margin a position of this size would require.
    ///
    /// Cross-checked against `order_check`, which reported the same 1.07 for
    /// the same request.
    pub fn order_calc_margin(
        &mut self,
        order_type: OrderType,
        symbol: &str,
        volume: f64,
        price: f64,
    ) -> Result<f64> {
        self.one_f64(
            cmd::ORDER_CALC_MARGIN,
            &[
                Arg::U32(order_type as u32),
                Arg::Str(symbol),
                Arg::F64(volume),
                Arg::F64(price),
            ],
        )
    }

    /// Profit a position of this size would make between two prices.
    pub fn order_calc_profit(
        &mut self,
        order_type: OrderType,
        symbol: &str,
        volume: f64,
        open: f64,
        close: f64,
    ) -> Result<f64> {
        self.one_f64(
            cmd::ORDER_CALC_PROFIT,
            &[
                Arg::U32(order_type as u32),
                Arg::Str(symbol),
                Arg::F64(volume),
                Arg::F64(open),
                Arg::F64(close),
            ],
        )
    }

    /// A reply that is one `f64`, as both `order_calc_*` commands send.
    fn one_f64(&mut self, cmd: u32, args: &[Arg]) -> Result<f64> {
        let r = self.call(cmd, args)?;
        if r.payload.len() < 8 {
            return Err(ClientError::PayloadSize {
                cmd,
                expected: 8,
                got: r.payload.len(),
            });
        }
        Ok(f64::from_le_bytes(r.payload[0..8].try_into().unwrap()))
    }

    /// Every symbol the terminal carries, with its full `SymbolInfo`.
    ///
    /// This is the heaviest call in the protocol: 730 symbols at 2,993 bytes
    /// each is over two megabytes in one reply. Use `symbols_total` for a
    /// count, or `symbol_info` for one symbol.
    pub fn symbols_get(&mut self) -> Result<Vec<SymbolInfo>> {
        let r = self.call(cmd::SYMBOLS_GET, &[])?;
        decode_symbols(&r.payload).map_err(ClientError::Codec)
    }

    /// Bars ending `count` back from a start time, rather than from a position.
    pub fn copy_rates_from(
        &mut self,
        symbol: &str,
        timeframe: Timeframe,
        from: i64,
        count: u32,
    ) -> Result<Vec<MqlRates>> {
        let r = self.call(
            cmd::COPY_RATES_FROM,
            &[
                Arg::Str(symbol),
                Arg::U32(timeframe as u32),
                Arg::I64(from),
                Arg::U32(count),
            ],
        )?;
        decode_rates(&r.payload).map_err(ClientError::Codec)
    }

    /// Bars between two times, in seconds.
    pub fn copy_rates_range(
        &mut self,
        symbol: &str,
        timeframe: Timeframe,
        from: i64,
        to: i64,
    ) -> Result<Vec<MqlRates>> {
        let r = self.call(
            cmd::COPY_RATES_RANGE,
            &[
                Arg::Str(symbol),
                Arg::U32(timeframe as u32),
                Arg::I64(from),
                Arg::I64(to),
            ],
        )?;
        decode_rates(&r.payload).map_err(ClientError::Codec)
    }

    /// Place an order.
    ///
    /// A non-success `retcode` is a venue decision, not a transport failure,
    /// so it comes back as an `Ok` result to inspect rather than an error.
    /// `TradeResult::is_done` is the check worth making; 10030 in particular
    /// means the filling mode was refused, which varies by venue.
    pub fn order_send(&mut self, req: &TradeRequest) -> Result<TradeResult> {
        let r = self.call(cmd::ORDER_SEND, &[Arg::Raw(&req.encode())])?;
        Ok(decode_trade_result(&r.payload)?)
    }

    /// Validate an order without placing it.
    ///
    /// Returns the terminal's return code and its comment. The rest of
    /// `MqlTradeCheckResult` carries margin figures whose layout is not
    /// decoded, so it is not surfaced rather than guessed at.
    pub fn order_check(&mut self, req: &TradeRequest) -> Result<TradeCheckResult> {
        let r = self.call(cmd::ORDER_CHECK, &[Arg::Raw(&req.encode())])?;
        decode_trade_check_result(&r.payload).map_err(|e| match e {
            CodecError::Truncated => ClientError::PayloadSize {
                cmd: cmd::ORDER_CHECK,
                expected: TRADE_CHECK_RESULT_LEN,
                got: r.payload.len(),
            },
            other => ClientError::Codec(other),
        })
    }

    /// Everything the terminal knows about a symbol.
    pub fn symbol_info(&mut self, symbol: &str) -> Result<SymbolInfo> {
        let r = self.call(cmd::SYMBOL_INFO, &[Arg::Str(symbol)])?;
        Ok(decode_symbol_info(&r.payload)?)
    }

    /// The account's state.
    pub fn account_info(&mut self) -> Result<AccountInfo> {
        let r = self.call(cmd::ACCOUNT_INFO, &[])?;
        Ok(decode_account_info(&r.payload)?)
    }

    /// The terminal's own state, including its build.
    pub fn terminal_info(&mut self) -> Result<TerminalInfo> {
        let r = self.call(cmd::TERMINAL_INFO, &[])?;
        Ok(decode_terminal_info(&r.payload)?)
    }

    /// Every pending order.
    pub fn orders_get(&mut self) -> Result<Vec<TradeOrder>> {
        let r = self.call(cmd::ORDERS_GET, &[])?;
        Ok(decode_orders(&r.payload)?)
    }

    /// Every open position.
    pub fn positions_get(&mut self) -> Result<Vec<TradePosition>> {
        let r = self.call(cmd::POSITIONS_GET, &[])?;
        Ok(decode_positions(&r.payload)?)
    }

    /// Deals between two instants, as seconds since the epoch.
    ///
    /// The argument shape is the one the package sends. A terminal that
    /// disagrees answers with a non-success status rather than bad data.
    pub fn history_deals(&mut self, from: i64, to: i64) -> Result<Vec<TradeDeal>> {
        let r = self.call(cmd::HISTORY_DEALS, &[Arg::I64(from), Arg::I64(to)])?;
        Ok(decode_deals(&r.payload)?)
    }

    /// Subscribe to a symbol's depth of market.
    ///
    /// Returns whether the terminal accepted the subscription. Acceptance is
    /// `status = 1` **with no payload**, and a symbol that serves no book is
    /// refused with status `0xffff_ffff`, which is not an error.
    ///
    /// Most venues publish depth on few symbols or none. Where this was
    /// measured, 35 of 730 served a book - all of them crypto - and every
    /// forex, metal, commodity, index and synthetic symbol refused.
    /// `SymbolInfo::ticks_bookdepth` says which before you ask: it reads 10 on
    /// exactly those 35 and 0 on the rest.
    ///
    /// Select the symbol first. A subscription for a symbol that is not in
    /// Market Watch fails for that reason rather than for want of a book.
    pub fn market_book_add(&mut self, symbol: &str) -> Result<bool> {
        self.book_subscription(cmd::MARKET_BOOK_ADD, symbol)
    }

    /// Drop a depth-of-market subscription.
    pub fn market_book_release(&mut self, symbol: &str) -> Result<bool> {
        self.book_subscription(cmd::MARKET_BOOK_RELEASE, symbol)
    }

    /// Both subscription commands answer with a status and no payload.
    fn book_subscription(&mut self, cmd: u32, symbol: &str) -> Result<bool> {
        match self.call(cmd, &[Arg::Str(symbol)]) {
            Ok(_) => Ok(true),
            Err(ClientError::Refused {
                status: NO_BOOK_FOR_SYMBOL,
                ..
            }) => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Read the current book, or an empty one where there is no depth.
    ///
    /// The terminal reports "no book right now" as status `0xffff_fffe`
    /// rather than as a zero-length array, and that arrives whenever the
    /// symbol is unsubscribed *or* simply has no live depth, so it is reported
    /// here as an empty book rather than as a transport failure.
    pub fn market_book_get(&mut self, symbol: &str) -> Result<Vec<MqlBookInfo>> {
        match self.call(cmd::MARKET_BOOK_GET, &[Arg::Str(symbol)]) {
            Ok(r) => Ok(decode_book(&r.payload)?),
            Err(ClientError::Refused {
                status: BOOK_EMPTY, ..
            }) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// Ticks from a point in time, up to `count`.
    ///
    /// `from_msc` is in **milliseconds**, as the captured frames show. Passing
    /// seconds asks for everything since 1970 and the terminal stops
    /// answering, which reads as a dead venue rather than a bad argument.
    pub fn copy_ticks_from(
        &mut self,
        symbol: &str,
        from_msc: i64,
        count: u32,
    ) -> Result<Vec<MqlTick>> {
        let r = self.call(
            cmd::COPY_TICKS_FROM,
            &[
                Arg::Str(symbol),
                Arg::I64(from_msc),
                Arg::U32(count),
                Arg::U32(u32::MAX),
            ],
        )?;
        decode_ticks(&r.payload).map_err(Into::into)
    }

    /// Every tick in a time range, both bounds in milliseconds.
    pub fn copy_ticks_range(
        &mut self,
        symbol: &str,
        from_msc: i64,
        to_msc: i64,
    ) -> Result<Vec<MqlTick>> {
        let r = self.call(
            cmd::COPY_TICKS_RANGE,
            &[
                Arg::Str(symbol),
                Arg::I64(from_msc),
                Arg::I64(to_msc),
                Arg::U32(u32::MAX),
            ],
        )?;
        decode_ticks(&r.payload).map_err(Into::into)
    }

    /// Bars counted back from a position on the chart.
    pub fn copy_rates_from_pos(
        &mut self,
        symbol: &str,
        timeframe: Timeframe,
        start_pos: u32,
        count: u32,
    ) -> Result<Vec<MqlRates>> {
        let r = self.call(
            cmd::COPY_RATES_FROM_POS,
            &[
                Arg::Str(symbol),
                Arg::U32(timeframe.as_u32()),
                Arg::U32(start_pos),
                Arg::U32(count),
            ],
        )?;
        Ok(decode_rates(&r.payload)?)
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::{Client, ClientError, Result};
    use crate::pipe::{find_terminal_pipes, PipeTransport};
    use std::time::{Duration, Instant};

    impl Client<PipeTransport> {
        /// Connect to the only terminal pipe published.
        ///
        /// This cannot work inside a Wine prefix: listing the pipe directory
        /// there fails outright, so use [`Client::connect`] with a name. The
        /// error says which case it is.
        pub fn connect_auto(timeout: Duration) -> Result<Self> {
            // Processes first: this is the only discovery that works inside a
            // Wine prefix, where the pipe namespace cannot be listed.
            let running = crate::terminals::find_running_terminals()
                .map_err(ClientError::EnumerationUnavailable)?;
            match running.len() {
                // Deliberately NOT connect_to_terminal: verifying a
                // discovered path against itself is circular, and would mark
                // anything named terminal64.exe as verified. A caller that
                // intends to send credentials passes the path it trusts.
                1 => return Self::connect(&running[0].pipe_name, timeout),
                n if n > 1 => return Err(ClientError::Discovery(n)),
                _ => {}
            }
            // Nothing in the process list: fall back to the pipe namespace, in
            // case a terminal is running as another user.
            let pipes = find_terminal_pipes().map_err(ClientError::EnumerationUnavailable)?;
            match pipes.len() {
                1 => Self::connect(&pipes[0], timeout),
                n => Err(ClientError::Discovery(n)),
            }
        }

        /// Connect to a named pipe.
        pub fn connect(name: &str, timeout: Duration) -> Result<Self> {
            let mut c = Self::with_transport(PipeTransport::connect(name, timeout)?);
            c.reopen = Some((name.to_string(), timeout));
            Ok(c)
        }

        /// Launch the terminal at `exe_path` if needed, then connect.
        ///
        /// This is what the Python package's `initialize(path=...)` does, and
        /// launching is a local process spawn rather than a protocol
        /// operation: a terminal already running issues no command at all.
        ///
        /// The pipe name is derived from the path, so it is known before the
        /// process exists and the wait is a plain connect retry.
        pub fn launch(exe_path: &str, timeout: Duration) -> Result<Self> {
            if let Ok(c) = Self::connect_to_terminal(exe_path, timeout) {
                return Ok(c);
            }
            std::process::Command::new(exe_path)
                .spawn()
                .map_err(ClientError::Io)?;
            // The terminal opens its pipe some seconds after the process
            // starts; a connect before then fails rather than waiting.
            let deadline = Instant::now() + timeout;
            let mut last = None;
            while Instant::now() < deadline {
                match Self::connect_to_terminal(exe_path, Duration::from_millis(500)) {
                    Ok(c) => return Ok(c),
                    Err(e) => last = Some(e),
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Err(last.unwrap_or(ClientError::Discovery(0)))
        }

        /// Connect to the terminal installed at `exe_path`.
        ///
        /// Derives the pipe name instead of looking for it, which is the only
        /// way that works inside a Wine prefix: the pipe namespace cannot be
        /// listed there at all. `exe_path` is the Windows-side path to
        /// `terminal64.exe`, extension included.
        pub fn connect_to_terminal(exe_path: &str, timeout: Duration) -> Result<Self> {
            let mut c = Self::connect(&crate::naming::pipe_name_for_terminal(exe_path), timeout)?;
            c.expected_exe = Some(exe_path.to_string());
            c.verify_server(exe_path)?;
            Ok(c)
        }

        /// Open the connection again, after the terminal restarted or the
        /// stream was left misaligned.
        ///
        /// A long-running strategy needs this: a broken pipe is ordinary over
        /// hours, and before this the only error message telling a caller to
        /// "reconnect" gave them no way to do it - the process had to exit.
        ///
        /// The identity check is repeated, so a terminal replaced by another
        /// process at the same pipe name is refused exactly as it would be on
        /// a first connection. Returns `Unreconnectable` for a client built
        /// from a caller's own transport, since only they know how to rebuild
        /// one.
        ///
        /// On success the connection is fresh and unpoisoned, but it is a NEW
        /// session: anything session-scoped must be redone. In particular a
        /// market-depth subscription does not survive, and a `login` does not
        /// either.
        pub fn reconnect(&mut self) -> Result<()> {
            let Some((name, timeout)) = self.reopen.clone() else {
                return Err(ClientError::Unreconnectable);
            };
            let fresh = PipeTransport::connect(&name, timeout)?;

            // The new pipe is unproven until checked, so the client stays
            // poisoned across the swap and the old verification is dropped.
            // Order matters: clearing `poisoned` first would leave a caller who
            // ignores the error holding a client that looks healthy on a pipe
            // nobody identified.
            self.transport = fresh;
            self.poisoned = true;
            self.verified_exe = None;

            // `expected_exe` is read, never taken. A failed check leaves it in
            // place so the next attempt still has something to compare
            // against; taking it would make a second reconnect skip the check
            // and accept whatever now answers at this name.
            if let Some(exe) = self.expected_exe.clone() {
                // server_process_id asks the OS about the handle rather than
                // sending a command, so it works while poisoned.
                self.verify_server(&exe)?;
            }

            self.poisoned = false;
            Ok(())
        }

        /// Confirm the pipe is served by the terminal at `exe_path`.
        ///
        /// The name is derived by a published rule, so another local process
        /// can create it first and collect whatever is sent. Comparing the
        /// serving process's own image path closes that: an impostor would
        /// have to be running from the same path, which is the terminal.
        fn verify_server(&mut self, exe_path: &str) -> Result<()> {
            let pid = self
                .transport
                .server_process_id()
                .map_err(ClientError::Io)?;
            let actual = crate::terminals::image_path(pid)
                .unwrap_or_else(|| format!("pid {pid}, image unreadable"));
            if actual.eq_ignore_ascii_case(exe_path) && crate::terminals::runs_as_same_user(pid) {
                self.verified_exe = Some(actual);
                Ok(())
            } else {
                Err(ClientError::ImpostorServer {
                    expected: exe_path.to_string(),
                    actual,
                })
            }
        }
    }
}

/// The method name behind a command number, so an error can say what failed.
///
/// Without this a refusal reads as a bare status with no indication of which
/// call produced it, which is most of the difficulty in diagnosing one: the
/// same code means different things per command, and several calls in a row
/// can fail for unrelated reasons.
pub fn cmd_name(cmd: u32) -> Option<&'static str> {
    Some(match cmd {
        1 => "version",
        4 => "handshake",
        5 => "login",
        104 => "copy_ticks_from",
        105 => "copy_ticks_range",
        106 => "copy_rates_from",
        107 => "copy_rates_range",
        108 => "copy_rates_from_pos",
        120 => "positions_total",
        121 => "positions_get",
        130 => "orders_total",
        131 => "orders_get",
        140 => "history_orders_total",
        141 => "history_orders_get",
        150 => "history_deals_total",
        151 => "history_deals",
        160 => "order_check",
        161 => "order_send",
        162 => "order_calc_margin",
        163 => "order_calc_profit",
        170 => "symbol_info",
        171 => "symbol_select",
        172 => "symbol_info_tick",
        173 => "symbols_total",
        174 => "symbols_get",
        180 => "terminal_info",
        190 => "account_info",
        191 => "market_book_add",
        192 => "market_book_release",
        193 => "market_book_get",
        _ => return None,
    })
}

/// Decode a `[u32 count][count x MqlTick]` payload.
fn decode_ticks(payload: &[u8]) -> std::result::Result<Vec<MqlTick>, CodecError> {
    // A payload too short to hold even the count is malformed, not empty. An
    // empty answer is a count of zero, which is four bytes. Reporting Ok here
    // would tell a strategy the market went quiet, which is the one reading a
    // corrupt reply must never produce - and every sibling decoder returns
    // Truncated for the same input.
    if payload.len() < 4 {
        return Err(CodecError::Truncated);
    }
    let count = u32::from_le_bytes(payload[..4].try_into().unwrap()) as usize;
    let body = &payload[4..];
    let needed = count.checked_mul(RECORD_LEN).ok_or(CodecError::Truncated)?;
    // Exactly, for the reason records() gives: a grown record leaves the count
    // agreeing and reads every tick after the first from a stale offset.
    if body.len() != needed {
        return Err(CodecError::Truncated);
    }
    (0..count)
        .map(|i| MqlTick::from_bytes(&body[i * RECORD_LEN..(i + 1) * RECORD_LEN]))
        .collect()
}
