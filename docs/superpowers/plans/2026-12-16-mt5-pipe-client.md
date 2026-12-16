# MT5 Pipe Client Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A standalone Rust crate that speaks the MT5 terminal's named-pipe
protocol directly, proven by a live handshake that returns build 6411.

**Architecture:** A dependency-light crate split into a pure codec (framing,
argument encoding, struct decoding) that compiles and tests on any platform, and
a Windows-only transport (`windows-sys`) that owns the pipe handle. The client
composes the two. No async: the terminal answers one call at a time, so the
bridge layers concurrency above this crate rather than inside it.

**Tech Stack:** Rust 2021, `windows-sys` for the pipe, no runtime dependencies in
the codec. Target `x86_64-pc-windows-gnu`.

**Spec:** `docs/specs/2026-12-16-websocket-bridge-design.md`

**Protocol reference:** quant-research `research/specs/2026-12-16-mt5-core-pyd-protocol.md`

> **The spec is superseded on two points.** It records the pipe wire format as
> undecoded and pipe-name discovery as an open problem. Both were answered on
> 2026-12-16: the framing is documented in the protocol reference, and the pipe
> name is a function of the terminal's data path, discoverable on Windows by
> enumerating `\\.\pipe\`. Everything else in the spec stands.

## Global Constraints

- The crate **must know nothing about till_infinity**, its desks or its
  configuration — it is intended for release under `github.com/ojies`.
- It is a **Windows** binary; on Linux it runs inside the terminal's own Wine
  prefix, the only place the IPC is reachable.
- The terminal is **one-at-a-time**; this crate does not try to make it
  concurrent.
- All integers on the wire are **little-endian**.
- A string argument's count is **characters, not bytes**.
- Tests share three helpers in `packages/metatrader5-rs/tests/common/mod.rs`: `hex(&[u8])
  -> String`, `unhex(&str) -> Vec<u8>`, and `OneByteAtATime`, a `Read` that
  yields a single byte per call. Task 1 creates them.

## Review Focus

Failure modes the spec implies that no happy-path test would catch:

1. **A short read.** A single read may return fewer bytes than the length
   header promises; the reader must loop until the body is complete. (Task 2)
2. **A non-success status.** `status != 1` must surface as an error, never be
   decoded as a payload. (Task 2)
3. **A truncated payload.** A body shorter than the struct it claims to hold
   must return an error, not panic on a slice. (Task 3)
4. **A symbol name that is not plain ASCII.** Encoding must go through
   `encode_utf16`, and the character count must not be taken from `.len()`. (Task 1)
5. **A pipe that exists but never answers** — the terminal is up with no broker
   session, which is a real state we have measured. The client must time out
   rather than block forever. (Task 4)

---

### Task 1: Request encoding

**Files:**
- Create: `packages/metatrader5-rs/Cargo.toml`, `packages/metatrader5-rs/src/lib.rs`, `packages/metatrader5-rs/src/codec.rs`
- Test: `packages/metatrader5-rs/tests/encode.rs`

**Interfaces:**
- Produces: `pub enum Arg<'a> { U32(u32), Str(&'a str) }` and
  `pub fn encode_request(cmd: u32, args: &[Arg]) -> Vec<u8>`

- [ ] **Step 1: Write the failing tests** against the captured frames

```rust
#[test]
fn encodes_the_handshake() {
    let got = encode_request(4, &[Arg::U32(3), Arg::Str("Python")]);
    assert_eq!(hex(&got), "1800000004000000030000000600000050007900740068006f006e00");
}

#[test]
fn encodes_a_tick_request() {
    let got = encode_request(172, &[Arg::Str("EURUSD")]);
    assert_eq!(hex(&got), "14000000ac00000006000000450055005200550053004400");
}

#[test]
fn encodes_a_rates_request() {
    let got = encode_request(108, &[Arg::Str("EURUSD"), Arg::U32(1), Arg::U32(0), Arg::U32(2)]);
    assert_eq!(hex(&got), "200000006c00000006000000450055005200550053004400010000000000000002000000");
}

#[test]
fn counts_characters_not_bytes() {
    // 'é' is one UTF-16 code unit but two UTF-8 bytes.
    let got = encode_request(172, &[Arg::Str("é")]);
    assert_eq!(&hex(&got)[8..24], "ac00000001000000");
}
```

- [ ] **Step 2: Run them and watch them fail**

Run: `cargo test -p mt5-pipe --test encode`
Expected: FAIL — the crate does not exist yet.

- [ ] **Step 3: Implement `encode_request` in `src/codec.rs`**

The leading `u32` is the length of everything after it. A `Str` encodes as its
UTF-16LE code-unit count followed by those code units.

- [ ] **Step 4: Run them and watch them pass**

Run: `cargo test -p mt5-pipe --test encode`
Expected: PASS (4 tests)

- [ ] **Step 5: Commit**

```bash
git add packages/metatrader5-rs
git commit -m "feat: encode pipe requests"
```

---

### Task 2: Response framing and parsing

**Files:**
- Modify: `packages/metatrader5-rs/src/codec.rs`
- Test: `packages/metatrader5-rs/tests/decode.rs`

**Interfaces:**
- Consumes: Task 1's module.
- Produces: `pub struct Response { pub cmd: u32, pub status: u32, pub payload: Vec<u8> }`,
  `pub fn parse_response(body: &[u8]) -> Result<Response, CodecError>`,
  `pub fn read_response<R: Read>(r: &mut R) -> Result<Response, CodecError>`, and
  `pub enum CodecError { Short, Status(u32), Truncated, Io(std::io::Error) }`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn parses_the_handshake_reply() {
    let r = parse_response(&unhex("04000000010000000b190000")).unwrap();
    assert_eq!((r.cmd, r.status), (4, 1));
    assert_eq!(u32::from_le_bytes(r.payload[..4].try_into().unwrap()), 6411);
}

#[test]
fn reads_a_length_prefixed_body_across_short_reads() {
    // One byte at a time: the reader must loop, not assume one read suffices.
    let wire = unhex("0c00000004000000010000000b190000");
    let mut r = OneByteAtATime::new(&wire);
    assert_eq!(read_response(&mut r).unwrap().cmd, 4);
}

#[test]
fn a_failing_status_is_an_error() {
    let err = parse_response(&unhex("ac00000000000000")).unwrap_err();
    assert!(matches!(err, CodecError::Status(0)));
}
```

- [ ] **Step 2: Run them and watch them fail**

Run: `cargo test -p mt5-pipe --test decode`
Expected: FAIL — `parse_response` not found.

- [ ] **Step 3: Implement both functions in `src/codec.rs`**

`read_response` reads the 4-byte length, then loops `read` until the body is
complete. A `status` other than 1 returns `CodecError::Status`.

- [ ] **Step 4: Run them and watch them pass**

Run: `cargo test -p mt5-pipe --test decode`
Expected: PASS (3 tests)

- [ ] **Step 5: Commit**

```bash
git add packages/metatrader5-rs
git commit -m "feat: parse pipe responses, looping on short reads"
```

---

### Task 3: MqlTick and MqlRates

**Files:**
- Create: `packages/metatrader5-rs/src/types.rs`
- Test: `packages/metatrader5-rs/tests/types.rs`

**Interfaces:**
- Produces: `pub struct MqlTick { time: i64, bid: f64, ask: f64, last: f64, volume: u64, time_msc: i64, flags: u32, volume_real: f64 }`
  and `pub struct MqlRates { time: i64, open: f64, high: f64, low: f64, close: f64, tick_volume: u64, spread: u32, real_volume: u64 }`,
  each with `from_bytes(&[u8]) -> Result<Self, CodecError>` (60 bytes each), plus
  `pub fn decode_rates(payload: &[u8]) -> Result<Vec<MqlRates>, CodecError>`
  for the `[u32 count][count x 60]` shape.

- [ ] **Step 1: Write the failing tests** against captured bytes

```rust
const TICK: &str = "7481226b00000000cdafe600c11cf13f5ad3bce3141df13f000000000000000000000000000000\
0004b1c97ea2010000060000000000000000000000";

#[test]
fn decodes_a_captured_tick() {
    let t = MqlTick::from_bytes(&unhex(TICK)).unwrap();
    assert_eq!(t.time, 1797423476);
    assert!((t.bid - 1.07016).abs() < 1e-9);
    assert!((t.ask - 1.07024).abs() < 1e-9);
    assert_eq!(t.flags, 6);
}

#[test]
fn decodes_two_captured_m1_bars() {
    let payload = unhex("020000003c81226b00000000904946cec21ef13fe6965643e21ef13feb56cf49ef1bf13f\
22fdf675e01cf13fa9000000000000000200000000000000000000007881226b0000000094c151f2ea1cf13f5abbed4273\
1df13f94c151f2ea1cf13f21e527d53e1df13f420000000000000003000000000000000000000000");
    let bars = decode_rates(&payload).unwrap();
    assert_eq!(bars.len(), 2);
    assert_eq!(bars[1].time - bars[0].time, 60);      // consecutive M1 bars
    assert_eq!((bars[0].tick_volume, bars[0].spread), (169, 2));
    assert_eq!((bars[1].tick_volume, bars[1].spread), (66, 3));
}

#[test]
fn a_truncated_tick_errors_rather_than_panicking() {
    assert!(matches!(MqlTick::from_bytes(&unhex("7481226b")), Err(CodecError::Truncated)));
}
```

- [ ] **Step 2: Run them and watch them fail**

Run: `cargo test -p mt5-pipe --test types`
Expected: FAIL — `MqlTick` not found.

- [ ] **Step 3: Implement both structs and `decode_rates` in `src/types.rs`**

Both records are 60 bytes with no padding; read fields in declaration order and
return `Truncated` when the slice is short.

- [ ] **Step 4: Run them and watch them pass**

Run: `cargo test -p mt5-pipe --test types`
Expected: PASS (3 tests)

- [ ] **Step 5: Commit**

```bash
git add packages/metatrader5-rs
git commit -m "feat: decode MqlTick and MqlRates"
```

---

### Task 4: Pipe transport and discovery

**Files:**
- Create: `packages/metatrader5-rs/src/pipe.rs`
- Test: `packages/metatrader5-rs/tests/pipe.rs`

**Interfaces:**
- Produces: `pub fn find_terminal_pipes() -> std::io::Result<Vec<String>>` returning
  full `\\.\pipe\MT5.Terminal.<hex>` names, and
  `pub struct PipeTransport` with
  `pub fn connect(name: &str, timeout: Duration) -> io::Result<PipeTransport>`
  implementing `Read + Write`.

All of this file is `#[cfg(windows)]`; on other platforms the crate still builds
with the codec and types, so Tasks 1-3 keep testing anywhere.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
#[cfg(windows)]
fn discovery_returns_only_terminal_pipes() {
    for name in find_terminal_pipes().unwrap() {
        assert!(name.starts_with(r"\\.\pipe\MT5.Terminal."));
    }
}

#[test]
#[cfg(windows)]
fn connecting_to_a_missing_pipe_fails_fast() {
    let start = std::time::Instant::now();
    let err = PipeTransport::connect(r"\\.\pipe\MT5.Terminal.0", Duration::from_millis(500));
    assert!(err.is_err());
    assert!(start.elapsed() < Duration::from_secs(3));   // must not hang
}
```

- [ ] **Step 2: Run them and watch them fail**

Run: `cargo test -p mt5-pipe --test pipe --target x86_64-pc-windows-gnu`
Expected: FAIL — `find_terminal_pipes` not found.

- [ ] **Step 3: Implement discovery and the transport in `src/pipe.rs`**

Discovery lists the pipe directory and keeps names with the `MT5.Terminal.`
prefix. `connect` uses `WaitNamedPipeW` with the supplied timeout before
`CreateFileW`, so a pipe that exists but never answers fails instead of hanging.

- [ ] **Step 4: Run them and watch them pass** on the lab's Windows VM

Run: `cargo test -p mt5-pipe --test pipe` (in the guest)
Expected: PASS (2 tests)

- [ ] **Step 5: Commit**

```bash
git add packages/metatrader5-rs
git commit -m "feat: discover and open the terminal pipe"
```

---

### Task 5: The client, and the live handshake

**Files:**
- Create: `packages/metatrader5-rs/src/client.rs`, `packages/metatrader5-rs/src/bin/mt5-probe.rs`
- Test: `packages/metatrader5-rs/tests/live.rs`

**Interfaces:**
- Consumes: all earlier tasks.
- Produces: `pub struct Client` with `connect_auto(timeout) -> Result<Client>`,
  `handshake() -> Result<u32>` (the terminal build),
  `symbol_info_tick(&str) -> Result<MqlTick>` and
  `copy_rates_from_pos(&str, u32, u32, u32) -> Result<Vec<MqlRates>>`.

- [ ] **Step 1: Write the failing live test**

Marked `#[ignore]` so it never runs in an ordinary suite — it needs a terminal.

```rust
#[test]
#[ignore = "needs a running MT5 terminal"]
fn handshake_reports_the_terminal_build() {
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    assert_eq!(c.handshake().unwrap(), 6411);
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn a_live_tick_is_plausible() {
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();
    let t = c.symbol_info_tick("EURUSD").unwrap();
    assert!(t.ask >= t.bid && t.bid > 0.0 && t.time > 1_700_000_000);
}
```

- [ ] **Step 2: Run them and watch them fail**

Run: `cargo test -p mt5-pipe --test live -- --ignored`
Expected: FAIL — `Client` not found.

- [ ] **Step 3: Implement `Client` in `src/client.rs`**

`connect_auto` takes the single discovered pipe, or errors when there is none or
more than one. Each call writes one request and reads one response, checking the
reply's `cmd` matches the request's.

- [ ] **Step 4: Implement `mt5-probe`**

Prints the discovered pipe name, the build from the handshake, and one EURUSD
tick. This is the artifact that demonstrates the milestone.

- [ ] **Step 5: Run the live tests in the guest and watch them pass**

Run: `cargo test -p mt5-pipe --test live -- --ignored`
Expected: PASS (2 tests), with the build asserting 6411.

- [ ] **Step 6: Commit**

```bash
git add packages/metatrader5-rs
git commit -m "feat: client and probe, handshake proven against the terminal"
```
