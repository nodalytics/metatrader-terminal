from pydantic import BaseSettings, Field, validator
from typing import Union, List, Any
from pathlib import Path

class EnvSettings(BaseSettings):
    # API Settings
    API_NAME: str = Field("MetaTrader 5 API", env="API_NAME")
    API_DESCRIPTION: str = Field("High-performance MT5 Trading Backend", env="API_DESCRIPTION")
    API_VERSION: str = Field("1.0.0", env="API_VERSION")
    API_DEBUG_MODE: bool = Field(False, env="API_DEBUG_MODE")
    
    # Server Settings
    HOST: str = Field("0.0.0.0", env="HOST")
    PORT: int = Field(8000, env="MT5_API_PORT")
    ENV_STATE: str = Field("development", env="ENV_STATE")
    LOG_LEVEL: str = Field("INFO", env="LOG_LEVEL")

    # Database Settings
    DATABASE_URL: str = Field("sqlite:///./mt5_api/data/database.db", env="DATABASE_URL")

    # MT5 Default Credentials (loaded from ENV if available)
    MT5_LOGIN: int = Field(0, env="MT5_LOGIN")
    MT5_PASSWORD: str = Field("", env="MT5_PASSWORD")
    MT5_SERVER: str = Field("", env="MT5_SERVER")

    @validator("MT5_LOGIN", pre=True)
    def validate_mt5_login(cls, v):
        if v == "" or v is None:
            return 0
        return v
    
    # Auth Settings
    API_KEY_SEED: str = Field("", env="API_KEY_SEED")

    # The twenty-second trailing-stop handler, off unless asked for.
    #
    # It ratchets the stop of **every** open position up a ladder of profit
    # multipliers (`TRAILING_STOP_STEPS`), and a client that places its own
    # bracket does not want that: the two move the same stop on different
    # clocks and the handler wins, because it runs last. Measured on a desk
    # that set a stop at 2 units and a target at 2R, over 99 round trips in
    # the 21 days to 2026-12-03: 97 closed on the stop and 2 on the target,
    # and 55 of the 57 *profitable* closes were stops - the ladder's lowest
    # rung moves the stop to +0.025R as soon as the trade shows +0.06R, so a
    # position is taken for a few dollars within seconds of going positive.
    # Realised reward-to-risk came out at 0.52 against the 2.0 intended.
    #
    # So it defaults off. It is a strategy, not infrastructure, and a bridge
    # that silently manages a client's stops is a surprise rather than a
    # service. Set this to true to opt in.
    TRAILING_STOP_ENABLED: bool = Field(False, env="MT5_TRAILING_STOP_ENABLED")


    # The EA tick feed. `MT5/ea/TillTickFeed.mq5` connects out to this
    # listener and pushes one line of JSON per tick, which is the only way a
    # push feed is possible at all: `symbol_info_tick` is a question and MT5
    # gives the Python side no callback to register, while `OnTick` inside the
    # terminal is a real one.
    #
    # Loopback by default and deliberately. The listener takes whatever
    # connects to it as a tick producer - there is no authentication on a
    # socket the terminal opens from inside this container - so it must not be
    # reachable from outside it.
    EA_FEED_ENABLED: bool = Field(True, env="EA_FEED_ENABLED")
    EA_FEED_HOST: str = Field("127.0.0.1", env="EA_FEED_HOST")
    EA_FEED_PORT: int = Field(18823, env="EA_FEED_PORT")

    class Config:
        env_file = ".env"
        extra = "ignore"

class Settings:
    def __init__(self):
        self.env = EnvSettings()
        self.base_dir = Path(__file__).resolve().parent.parent.parent
        self.logs_dir = self.base_dir / "logs"
        self.logs_dir.mkdir(parents=True, exist_ok=True)
        self.data_dir = self.base_dir / "mt5_api" / "data"
        self.data_dir.mkdir(parents=True, exist_ok=True)

    @property
    def api_key(self) -> str:
        """Generates a deterministic API key from the seed."""
        if not self.env.API_KEY_SEED:
            return ""
        import hashlib
        return hashlib.sha256(self.env.API_KEY_SEED.encode("utf-8")).hexdigest()

    def __getattr__(self, name: str) -> Any:
        try:
            return getattr(self.env, name)
        except AttributeError:
            raise AttributeError(f"'Settings' object has no attribute '{name}'")


settings = Settings()
