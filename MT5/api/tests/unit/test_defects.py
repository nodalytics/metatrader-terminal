"""Three defects found while writing a client against this API.

Each of these is written to fail against the code as it was, so that the fix
is demonstrated rather than asserted.
"""

from __future__ import annotations

import fake_mt5


def test_the_deal_history_window_is_applied_whichever_spelling_asks_for_it(
    app_client, terminal
):
    """A dropped range parameter silently became 30 days of history.

    `/history/deals` declared `from_date`/`to_date` while
    `/symbols/ticks/{s}/range` and `/symbols/rates/from` declare
    `date_from`/`date_to`. FastAPI drops an unrecognised query parameter
    without complaint, and `HistoryService` then substitutes
    `now - timedelta(days=30)` - so a client using the symbols spelling asked
    for an hour and received a month, with a 200 and no warning.

    Measured against a live terminal on 2026-11-04: `from_date` gave **0**
    deals for the last hour, which was right, and `date_from` gave **4,013**
    over 30 days.

    **A status code cannot catch this.** The existing integration tests assert
    `200`, which both spellings returned. So this asserts the dates that
    reached `history_deals_get`, which is the only place the truth is.
    """
    asked = {"date_from": "2026-03-01T00:00:00", "date_to": "2026-03-02T00:00:00"}
    assert app_client.get("/api/v1/history/deals", params=asked).status_code == 200

    sent = [call for call in terminal.calls if call[0] == "history_deals_get"]
    assert sent, f"the route answered without asking the terminal: {terminal.calls}"
    start, end = sent[-1][1][0], sent[-1][1][1]
    assert (start.year, start.month, start.day) == (2026, 3, 1), (
        f"asked from 2026-03-01 and the terminal was asked from {start} - an "
        f"unrecognised parameter was dropped and the 30-day default used"
    )
    assert (end.year, end.month, end.day) == (2026, 3, 2), end
    assert (end - start).days == 1, f"a one-day window arrived as {end - start}"


def test_the_documented_spelling_still_works_and_wins(app_client, terminal):
    """**The control.** Without it, "both spellings work" is indistinguishable
    from "the alias replaced the documented name"."""
    asked = {
        "from_date": "2026-05-01T00:00:00",
        "to_date": "2026-05-02T00:00:00",
        # Sent together on purpose: an explicit `from_date` is the documented
        # name and has to win rather than race.
        "date_from": "2020-01-01T00:00:00",
    }
    assert app_client.get("/api/v1/history/deals", params=asked).status_code == 200

    start = [c for c in terminal.calls if c[0] == "history_deals_get"][-1][1][0]
    assert start.year == 2026, f"the alias overrode the documented name: {start}"


def test_an_omitted_window_is_thirty_days_and_not_all_history(app_client, terminal):
    """What the default actually is, asserted rather than assumed.

    `tests/test_history.py` described this case as "defaults to all history",
    which is wrong by a factor of however long the account has existed. A
    caller relying on that reads a truncated book and cannot tell.
    """
    from datetime import datetime

    assert app_client.get("/api/v1/history/deals").status_code == 200

    start, end = [c for c in terminal.calls if c[0] == "history_deals_get"][-1][1][:2]
    assert 29 <= (end - start).days <= 30, (
        f"the undocumented default window is {(end - start).days} days; if this "
        f"changes, every caller that omits a range changes with it"
    )
    assert (datetime.now() - end).total_seconds() < 300, "the window should end about now"


def test_positions_can_be_filtered_by_magic(app_client, terminal):
    """`positions_get` does not take a `magic` keyword, and never has.

    It filters by `symbol`, `group` or `ticket`. Passing `magic` to the real
    package raises, so `GET /positions/?magic=...` — the call any bot makes to
    find *its own* trades — failed outright. The fake refuses the same keyword,
    which is what makes this test able to catch it.
    """
    terminal.positions = [
        fake_mt5.position(ticket=1, magic=777701),
        fake_mt5.position(ticket=2, magic=0),
        fake_mt5.position(ticket=3, magic=777701),
    ]
    response = app_client.get("/api/v1/positions/", params={"magic": 777701})
    assert response.status_code == 200
    tickets = sorted(row["ticket"] for row in response.json())
    assert tickets == [1, 3]


def test_positions_without_a_magic_returns_everything(app_client, terminal):
    terminal.positions = [
        fake_mt5.position(ticket=1, magic=777701),
        fake_mt5.position(ticket=2, magic=0),
    ]
    response = app_client.get("/api/v1/positions/")
    assert response.status_code == 200
    assert len(response.json()) == 2


def test_a_stop_can_be_moved_by_ticket(app_client, terminal):
    """Trailing a stop needs the position's ticket and nothing else.

    The only route for this took a `trade_id` — a row in this service's own
    database — and looked the ticket up from it. A position opened by anything
    other than this service therefore could not have its stop moved at all,
    which is every position after a redeploy, and every one placed by a bot
    that talks to `/trading/order` without recording the row it got back.
    """
    terminal.positions = [fake_mt5.position(ticket=42, magic=777701)]
    response = app_client.post(
        "/api/v1/positions/modify",
        json={"ticket": 42, "sl": 4398.0, "tp": 4410.0},
    )
    assert response.status_code == 200
    assert response.json()["success"] is True

    sent = [call for call in terminal.calls if call[0] == "order_send"]
    assert sent, "no order was sent to the terminal"
    request = sent[-1][1][0]
    assert request["action"] == fake_mt5.TRADE_ACTION_SLTP
    assert request["position"] == 42
    assert request["sl"] == 4398.0
    assert request["tp"] == 4410.0


def test_moving_a_stop_on_an_unknown_ticket_is_a_404(app_client, terminal):
    terminal.positions = []
    response = app_client.post(
        "/api/v1/positions/modify", json={"ticket": 999, "sl": 1.0}
    )
    assert response.status_code in (400, 404)


def test_the_recorded_leverage_is_the_accounts_not_a_constant(app_client, terminal):
    """It was hardcoded to 500, so every stored trade's capital was wrong.

    `capital` is `notional / leverage`, and it is what the row reports as the
    money the trade tied up. On this account — leverage 200 — the constant
    understated it by a factor of two and a half, silently, in the table
    somebody would later use to work out what the strategy cost to run.
    """
    response = app_client.post(
        "/api/v1/trading/order",
        json={"symbol": "XAUUSD", "volume": 0.05, "order_type": "BUY", "sl": 4395.0},
    )
    assert response.status_code == 201
    trade = response.json()["trade"]
    assert trade["leverage"] == fake_mt5.account().leverage


def test_an_order_returns_the_tickets_and_the_retcode(app_client, terminal):
    """The response has to carry what the terminal said, and it did not.

    `POST /trading/order` returned `{"success": true, "trade": <row>}` and threw
    the MT5 result away — no ticket, no retcode, no fill price — so a client had
    to infer the position it had just opened from the database row's
    `transaction_broker_id`.

    Worse, the row itself serialised to `{}`. The route declares no
    `response_model`, and a SQLModel table instance encoded without one comes
    back empty on the versions this project installs (nothing here is pinned).
    So the response was `{"success": true, "trade": {}}` and a caller learned
    nothing at all about the order it had just placed.
    """
    terminal.next_result = fake_mt5.order_result(order=98765, price=4400.75)
    response = app_client.post(
        "/api/v1/trading/order",
        json={"symbol": "XAUUSD", "volume": 0.05, "order_type": "BUY", "sl": 4395.0},
    )
    assert response.status_code == 201
    body = response.json()

    assert body["result"]["order"] == 98765
    assert body["result"]["retcode"] == fake_mt5.TRADE_RETCODE_DONE
    assert body["result"]["price"] == 4400.75

    assert body["trade"], "the trade row serialised to nothing"
    assert body["trade"]["symbol"] == "XAUUSD"
    assert body["trade"]["transaction_broker_id"] == "98765"


def test_a_rejected_login_does_not_restart_the_server():
    """Found against a live Deriv demo, and it cost an hour to see.

    MT5's own log said `'6258778': authorization on Deriv-Demo failed (Invalid
    account)` — a precise, actionable answer. What the HTTP client got was
    `connection reset by peer` on every MT5-backed route, because the connector
    treated *any* initialisation failure as a wedged IPC pipe, called
    `os._exit(1)` mid-response, and let supervisor restart it. Round and round,
    with the real reason only ever written to a file inside the container.

    A restart cures a broken pipe. It cannot cure a wrong password.
    """
    from app.services.connector import restart_helps

    # Worth restarting for: the pipe really may be wedged.
    assert restart_helps(-10005)  # RES_E_INTERNAL_FAIL_CONNECT
    assert restart_helps(-10006)  # RES_E_INTERNAL_FAIL_TIMEOUT
    assert restart_helps(-1)      # generic failure

    # Not worth restarting for: identical outcome next time round.
    assert not restart_helps(-6)  # authorization failed
    assert not restart_helps(-8)  # algo trading disabled
    assert not restart_helps(-5)  # invalid version
    assert not restart_helps(-2)  # invalid params


def test_the_terminals_refusal_reaches_the_caller(app_client, terminal, monkeypatch):
    """A 503 naming the reason beats a socket that closes."""
    from app.services import connector

    import time as clock

    monkeypatch.setattr(connector.mt5_connector, "_initialized", False)
    monkeypatch.setattr(
        connector.mt5_connector, "_last_error", (-6, "Terminal: Authorization failed")
    )
    # A refusal is only quoted back while it is fresh — see
    # `test_a_refusal_is_not_believed_forever`.
    monkeypatch.setattr(connector.mt5_connector, "_last_error_at", clock.monotonic())
    response = app_client.get("/api/v1/positions/")
    assert response.status_code == 503
    detail = response.json().get("detail") or response.text
    assert "Authorization failed" in str(detail)
    assert "MT5_LOGIN" in str(detail)


def test_the_filling_mode_comes_from_the_symbol_not_the_caller():
    """Deriv allows FOK only, and a caller asking for IOC had every order refused.

    `Unsupported filling mode` (10030) reads like a bad order and is really a
    bad constant. Measured against a live Deriv demo: BTCUSD, XAUUSD and EURUSD
    all report `filling_mode=1` — FOK only — while the obvious default to send
    is IOC.
    """
    from app.services.trade import resolve_filling

    FOK, IOC, RETURN = fake_mt5.ORDER_FILLING_FOK, fake_mt5.ORDER_FILLING_IOC, fake_mt5.ORDER_FILLING_RETURN

    # FOK-only, as Deriv reports: the request is overridden.
    assert resolve_filling("IOC", 1) == FOK
    assert resolve_filling("FOK", 1) == FOK

    # IOC-only: likewise the other way.
    assert resolve_filling("FOK", 2) == IOC
    assert resolve_filling("IOC", 2) == IOC

    # Both allowed: the request is honoured.
    assert resolve_filling("IOC", 3) == IOC
    assert resolve_filling("FOK", 3) == FOK

    # Neither flagged: RETURN is the only thing left to try.
    assert resolve_filling("IOC", 4) == RETURN

    # The terminal said nothing, so do not second-guess the caller.
    assert resolve_filling("IOC", 0) == IOC


def test_an_order_uses_the_resolved_filling_mode(app_client, terminal):
    """End to end: the request that reaches the terminal carries FOK."""
    terminal.symbols["XAUUSD"] = fake_mt5.symbol("XAUUSD", filling_mode=1)
    response = app_client.post(
        "/api/v1/trading/order",
        json={"symbol": "XAUUSD", "volume": 0.01, "order_type": "BUY",
              "sl": 4395.0, "type_filling": "IOC"},
    )
    assert response.status_code == 201
    sent = [c for c in terminal.calls if c[0] == "order_send"][-1][1][0]
    assert sent["type_filling"] == fake_mt5.ORDER_FILLING_FOK


def test_a_refusal_is_not_believed_forever(monkeypatch):
    """Otherwise fixing the login in the GUI needs a container restart to notice.

    The first version of this fix latched: once a fatal error was recorded the
    connector reported it on every request for the life of the process. That
    replaced one unrecoverable state (a restart loop) with another (a permanent
    refusal), and the operator's obvious next move — fixing the credentials in
    the terminal — would have appeared to do nothing.
    """
    import time as clock

    from app.services import connector
    from app.utils.exceptions import MT5ConnectionError

    conn = connector.MT5Connector()
    monkeypatch.setattr(conn, "_login_ready", lambda: True)
    conn._last_error = (-6, "Terminal: Authorization failed")
    conn._last_error_at = clock.monotonic()

    # Straight after the refusal, it is quoted back.
    try:
        conn.initialize()
    except MT5ConnectionError as exc:
        assert "Authorization failed" in str(exc)
    else:
        raise AssertionError("expected the refusal to be reported")

    # A minute later the terminal is asked again rather than assumed broken.
    conn._last_error_at = clock.monotonic() - connector.FATAL_RETRY_AFTER - 1
    monkeypatch.setattr(conn, "_start_init", lambda: None)
    try:
        conn.initialize()
    except MT5ConnectionError as exc:
        assert "Authorization failed" not in str(exc)
        assert conn._last_error is None


# --------------------------------------------- the 2026-09-12 nine-hour outage


def test_an_unknown_algo_state_is_never_toggled_on():
    """Ctrl+E is a toggle, so pressing it without knowing the state is a coin
    flip - and pressing it three times, which the loop used to do whenever the
    log said nothing, guarantees a net change from wherever you started.

    On 2026-09-12 the terminal was in a restart loop, so Ctrl+E never reached a
    window that lived long enough to log anything. The state read `None` three
    times, the routine toggled three times, and every order for the next nine
    hours was refused with `AutoTrading disabled by client`.
    """
    import sys
    import types
    from pathlib import Path

    source = Path(__file__).resolve().parents[3] / "assets" / "auto_login.py"
    text = source.read_text()

    # The guard, as source: an unknown state must reach `continue`, not a toggle.
    body = text.split("def enable_algo_trading")[1].split("\n    @staticmethod")[0]
    assert "if state is None:" in body, "unknown state must be handled explicitly"
    unknown = body.split("if state is None:")[1].split("print(")[0]
    assert "toggle_algo_trading" not in body.split("if state is None:")[1].split("continue")[0], (
        "an unknown state must not be toggled"
    )
    assert "continue" in body.split("if state is None:")[1][:400]
    del sys, types, unknown


def test_the_algo_state_is_read_from_the_terminal_not_its_log():
    """`terminal_info().trade_allowed` is what the terminal answers an order
    with. The log records a *transition*, so a terminal that has never toggled
    says nothing at all - on 2026-09-12 it held 20,998 lines with not one
    mention of trading while AutoTrading was off."""
    from pathlib import Path

    source = Path(__file__).resolve().parents[3] / "assets" / "auto_login.py"
    text = source.read_text()
    assert "def algo_trading_state" in text
    state = text.split("def algo_trading_state")[1].split("@staticmethod")[0]
    assert "terminal_info" in state
    assert "trade_allowed" in state
    # And the log survives as a fallback rather than the authority.
    assert "algo_trading_log()" in state


def test_the_launcher_does_not_spawn_a_second_terminal():
    """MT5 refuses a second instance on the same portable data directory and
    exits 0 at once, which the loop read as a clean shutdown: **11,945 restarts
    over eighteen hours**, about eleven a minute, replacing the GUI the VNC
    auto-login types into every five seconds."""
    from pathlib import Path

    source = Path(__file__).resolve().parents[3] / "assets" / "run-mt5.sh"
    text = source.read_text()
    assert "terminal_running()" in text, "the launcher must be able to see an existing terminal"
    assert "pgrep -f 'terminal64.exe'" in text
    # The guard has to come before the launch, not only after it.
    before = text.split("echo \"Launching MetaTrader 5...\"")[0]
    assert "if terminal_running; then" in before


def test_the_launcher_can_actually_see_a_running_terminal():
    """`terminal_running()` is `pgrep -f`, and `procps` was not in the image -
    so it returned false forever, the loop relaunched a terminal that was
    already up, and **16 concurrent terminal64.exe** were found on the box.
    The test above asserts the call exists; this asserts it can run."""
    from pathlib import Path

    dockerfile = Path(__file__).resolve().parents[3] / "Dockerfile"
    assert "procps" in dockerfile.read_text(), "pgrep must exist for the guard to guard"


def test_the_pin_promotes_the_snapshot_not_the_file_left_behind():
    """A self-update replaces `terminal64.exe` and *then* exits, so reading the
    binary back after wine returns pins the build that broke - the 2026-12-08
    sequence, five days down. Promotion has to use the pre-launch copy."""
    from pathlib import Path

    text = (Path(__file__).resolve().parents[3] / "assets" / "run-mt5.sh").read_text()
    before = text.split('echo "Launching MetaTrader 5..."')[0]
    # Restore first, then snapshot what is actually about to run.
    assert before.rindex("restore_proven_terminal") < before.rindex("snapshot_candidate")
    # The pin is written from the snapshot, never from the binary on disk: an
    # update rewrites that one before the terminal exits.
    assert 'cp -pf "$MT5_CANDIDATE" "$MT5_PINNED.tmp"' in text
    assert 'cp -pf "$MT5_EXE" "$MT5_PINNED' not in text


def test_promotion_needs_proof_the_binding_answered():
    """Uptime does not prove the IPC works: build 6204 broke the binding while
    the GUI ran for hours. The launcher reads `/health`, which reports `build`
    out of `terminal_info()`, and pins only on a number."""
    from pathlib import Path

    launcher = (Path(__file__).resolve().parents[3] / "assets" / "run-mt5.sh").read_text()
    assert "ipc_probe()" in launcher and "/health" in launcher
    probe = launcher.split("ipc_probe() {")[1].split("\n}")[0]
    assert '"build"' in probe, "the proof is the build number, not a 200"
    assert "pin_if_proven" in launcher


def test_the_pin_does_not_wait_for_the_terminal_to_exit():
    """Promotion used to need a terminal that had exited after 300s, so a
    container healthy for a month never pinned at all - and its first exit is
    the self-update that broke it. It promotes while the terminal runs."""
    from pathlib import Path

    launcher = (Path(__file__).resolve().parents[3] / "assets" / "run-mt5.sh").read_text()
    running = launcher.split("if terminal_running; then")[1].split("fi")[0]
    assert "watch_running_terminal" in running, "pin while it is up, not on exit"
    after_exit = launcher.split("RAN_FOR=$(( $(date +%s) - LAUNCHED_AT ))")[1]
    assert "pin_if_proven" not in after_exit.split("while true")[0]


def test_a_live_terminal_that_answers_nothing_is_restarted():
    """Making `pgrep` work means the loop can now see a wedged-but-alive
    terminal and sleep against it for ever - the outage's own shape. It is
    given a grace period and then taken down, but only if the API answered."""
    from pathlib import Path

    launcher = (Path(__file__).resolve().parents[3] / "assets" / "run-mt5.sh").read_text()
    watch = launcher.split("watch_running_terminal() {")[1].split("\n}")[0]
    assert "MT5_IPC_GRACE" in watch and "pkill" in watch
    # An unreachable API is not the terminal's fault.
    assert "if ! build=$(ipc_probe); then" in watch and "return 0" in watch


def test_an_install_that_produced_no_terminal_fails():
    """Neither installer's exit status says whether it worked - `mt5setup.exe`
    returns 1 on success - so without a size check the build published a prefix
    with no terminal in it, which is how the live image came to have none."""
    from pathlib import Path

    text = (Path(__file__).resolve().parents[3] / "assets" / "run-mt5.sh").read_text()
    assert "MT5_MIN_BYTES" in text, "a size floor, because a stub is not an install"
    assert "wait_for_install" in text, "a name appearing is not an install finishing"
    assert text.count("exit 1") >= 1
    # The already-installed guard must use the same floor, or a stub reads as installed.
    assert '-lt "$MT5_MIN_BYTES"' in text


def test_a_quiet_market_is_an_empty_list_not_a_crash(app_client, terminal):
    """`copy_rates_*` returning an empty array is normal - a closed session, a
    window with no bars in it - and the routes turned it into a 500.

    `pd.DataFrame([])` has no `time` column, so `df['time'] = ...` raises
    `KeyError` two lines later. The integration tests never caught it because
    they run against a live terminal that always has bars.
    """
    terminal.rates = []
    for route, params in (
        ("/api/v1/symbols/rates/pos", {"symbol": "XAUUSD", "timeframe": "H1", "num_bars": 10}),
        (
            "/api/v1/symbols/rates/from",
            {"symbol": "XAUUSD", "timeframe": "H1", "date_from": "2026-01-01T00:00:00", "count": 10},
        ),
        (
            "/api/v1/symbols/rates/range",
            {
                "symbol": "XAUUSD",
                "timeframe": "H1",
                "start": "2026-01-01T00:00:00",
                "end": "2026-01-02T00:00:00",
            },
        ),
    ):
        response = app_client.get(route, params=params)
        assert response.status_code == 200, (route, response.status_code, response.text[:200])
        assert response.json() == [], route


def test_a_terminal_failure_does_not_masquerade_as_a_missing_symbol(app_client, terminal):
    """**The defect that cost the most.** When MT5 fails, `copy_rates_*` returns
    `None`, and every route turned that into `404 "No rate data found"` - the same
    answer a symbol that does not exist gets.

    A client asking for more bars than the terminal can marshal therefore reads
    "this symbol has no data". That is exactly what happened: a request for
    400,000 bars 404d, and the client reported all 722 symbols as absent.

    The status must say the request failed, and the body must carry MT5's own
    error so the cause is visible.
    """
    terminal.rates = None
    terminal.error = (-10004, "IPC recv failed")
    response = app_client.get(
        "/api/v1/symbols/rates/pos",
        params={"symbol": "XAUUSD", "timeframe": "H1", "num_bars": 400_000},
    )
    assert response.status_code != 404, "an MT5 failure is not a missing symbol"
    assert response.status_code >= 500
    detail = str(response.json())
    assert "IPC recv failed" in detail or "-10004" in detail, detail


def test_the_count_reaches_the_terminal_unchanged(app_client, terminal):
    """`rates/from` was accused here of ignoring its `count`. It does not.

    It counts *backward* from `date_from`, mirroring MQL5's `CopyRates`, so
    asking from the very start of history correctly yields one bar - which reads
    like a broken count and is not one. This pins the pass-through so the
    accusation cannot be made again without evidence.
    """
    terminal.rates = [fake_mt5.bar(when=1_700_000_000 + i * 3600) for i in range(5)]
    response = app_client.get(
        "/api/v1/symbols/rates/from",
        params={
            "symbol": "XAUUSD",
            "timeframe": "H1",
            "date_from": "2026-01-01T00:00:00",
            "count": 3000,
        },
    )
    assert response.status_code == 200, response.text[:200]
    sent = [c for c in terminal.calls if c[0] == "copy_rates_from"]
    assert sent, terminal.calls
    assert sent[-1][1][-1] == 3000, f"count arrived as {sent[-1][1][-1]}"


def test_a_refused_order_is_not_a_server_fault(app_client, terminal):
    """**`order_send` returns `None` when the terminal refuses outright.**

    A malformed field, a symbol that is not selected, a wedged IPC pipe - the
    request never becomes an order and there is no result to read. Every call
    site read `result.retcode` immediately, so that `None` became
    `'NoneType' object has no attribute 'retcode'` and the middleware turned
    it into a **500**, which is what the live desk saw on 2026-11-05.

    A refused order is the caller's business, not a server fault: an automated
    caller cannot tell "the bridge is broken" from "your order was rejected",
    and those are opposite instructions.
    """
    import fake_mt5

    def refuse(request):
        fake_mt5._record("order_send", request)
        return None

    terminal.error = (10013, "Invalid request")
    original, fake_mt5.order_send = fake_mt5.order_send, refuse
    try:
        r = app_client.post(
            "/api/v1/trading/order",
            json={"symbol": "XAUUSD", "order_type": "BUY", "volume": 0.01, "sl": 0.0},
        )
    finally:
        fake_mt5.order_send = original

    assert r.status_code != 500, r.text
    body = r.json()
    assert "refused by the terminal" in str(body), body
    assert "NoneType" not in str(body), "the caller was shown a Python error"


def test_a_stop_limit_carries_the_price_it_rests_at(app_client, terminal):
    """**MT5 carries a stop-limit's two prices separately.**

    `price` is the trigger and `stoplimit` is where the order then rests. The
    route accepted `BUY_STOP_LIMIT` and `SELL_STOP_LIMIT` in its pattern and
    sent only `price`, so the type was offered and could never be fully
    specified - the terminal received an incomplete request for an order the
    caller believed it had placed.
    """
    r = app_client.post(
        "/api/v1/orders/pending",
        json={
            "symbol": "XAUUSD", "volume": 0.01, "order_type": "BUY_STOP_LIMIT",
            "price": 4410.0, "stoplimit": 4405.0,
        },
    )

    assert r.status_code in (200, 201), r.text
    sent = [c for c in terminal.calls if c[0] == "order_send"][-1][1][0]
    assert sent["price"] == 4410.0, "the trigger"
    assert sent["stoplimit"] == 4405.0, "the price it rests at"


def test_a_stop_limit_without_its_resting_price_is_refused(app_client, terminal):
    """Refused rather than sent incomplete. A stop-limit missing `stoplimit`
    is a request the terminal cannot honour as asked, and silently dropping
    the field put an order on the book that was not the one requested."""
    r = app_client.post(
        "/api/v1/orders/pending",
        json={"symbol": "XAUUSD", "volume": 0.01, "order_type": "SELL_STOP_LIMIT", "price": 4400.0},
    )

    assert r.status_code not in (200, 201), r.text
    assert "stoplimit" in r.text

def test_a_path_filter_names_something_that_exists():
    # **A filter pointing at a moved directory is invisible.** The workflow does
    # not fail - it stops running, and the pull request reads green because no
    # check reported. Moving the two packages under `packages/` did this to both
    # lists. Parsed by hand: `pyyaml` is not in this service's requirements, and
    # a test that skips when an import is missing protects nothing.
    import re
    from pathlib import Path

    repo = Path(__file__).resolve().parents[4]
    for name in ("docker", "packages"):
        text = (repo / ".github" / "workflows" / f"{name}.yml").read_text()
        globs = [
            g
            for block in re.findall(r"^ +paths:\n((?: +- '[^']+'\n)+)", text, re.M)
            for g in re.findall(r"- '([^']+)'", block)
        ]
        assert globs, f"{name}.yml declares no path filter"
        for glob in globs:
            root = glob.split("*")[0].rstrip("/")
            assert (repo / root).exists(), f"{name}.yml: {glob} matches nothing"

def test_only_the_gate_writes_the_login_marker():
    # **The marker is what starts the API, so whatever writes it decides.**
    # `auto_login.py` wrote it just before printing the line the wrapper waits
    # on, so the API came up, took the only MT5 binding, and `toggle_algo.py`
    # could never read `terminal_info()`. The AutoTrading assert then failed
    # on every boot while a marker existed anyway.
    from pathlib import Path

    assets = Path(__file__).resolve().parents[3] / "assets"
    login = (assets / "auto_login.py").read_text()
    assert "login_complete" not in login, "auto_login.py must not write the marker"

    wrapper = (assets / "auto_login_wrapper.sh").read_text()
    writes = wrapper.count('echo "1" > "$LOGIN_MARKER"')
    assert writes == 1, f"the wrapper should write the marker exactly once, not {writes}"
    # And it must write it only after the confirmation, never before.
    assert wrapper.index("confirm_autotrading") < wrapper.index('echo "1" > "$LOGIN_MARKER"')
