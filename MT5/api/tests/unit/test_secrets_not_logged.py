"""The API key never reaches the log, because `docker logs` is readable by anyone on the host.

Startup printed the derived key in full, and a refused request printed the key it was sent,
which for a typo is most of the real one. Each test has a control that the line it is
looking at was logged at all, so a silent logger cannot pass them.
"""

from __future__ import annotations

import hashlib
import logging


def test_startup_does_not_log_the_derived_key(monkeypatch, caplog):
    from fastapi.testclient import TestClient

    from app.main import create_app
    from app.utils import config

    monkeypatch.setattr(config.settings.env, "API_KEY_SEED", "ci-seed-not-a-secret")
    derived = hashlib.sha256(b"ci-seed-not-a-secret").hexdigest()
    assert config.settings.api_key == derived

    with caplog.at_level(logging.INFO):
        with TestClient(create_app()):
            pass

    assert "authentication is on" in caplog.text, "the startup branch with a seed never ran"
    assert derived not in caplog.text


def test_a_refused_key_is_not_logged(app_client, monkeypatch, caplog):
    from app.utils import config

    monkeypatch.setattr(type(config.settings), "api_key", property(lambda self: "real-key-0123"))
    with caplog.at_level(logging.WARNING):
        answer = app_client.get("/api/v1/account/last_error", headers={"X-API-Key": "real-key-0124"})

    assert answer.status_code == 401
    assert "Unauthorized API access attempt" in caplog.text
    assert "real-key-0124" not in caplog.text
