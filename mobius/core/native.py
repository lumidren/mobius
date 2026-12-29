"""Bridge to the Rust core (core/ in the repository).

The Rust core runs as a child process and answers over a pipe, so a fault in
it can never corrupt this process. Every answer is one of:

    an event / a rule id   the core handled it, with a result identical to Python's
    NONE                   the Python code would also have returned None
    DEFER                  outside the core's proven scope: run the Python code

so turning the core on can only change speed and hardening, never results.

    MOBIUS_NATIVE=0      off (Python only)
    MOBIUS_NATIVE=auto   use the core when the binary exists (default)
    MOBIUS_NATIVE=1      require the core (fail loudly if it is missing)
    MOBIUS_CORE_BIN      path to the binary (default: core/target/release/mobius-core)
"""
from __future__ import annotations

import atexit
import json
import os
import struct
import subprocess
import sys
import threading
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DEFER = object()
NONE = None

OP_PING, OP_PARSE, OP_PARSE_MANY, OP_SIGS, OP_PATCHES, OP_RULES, OP_PDF = b"?", b"P", b"M", b"S", b"V", b"R", b"D"
ST_OK, ST_NONE, ST_DEFER, ST_ERROR, ST_REFUSED = 0, 1, 2, 3, 4


def _default_binary() -> Path:
    name = "mobius-core.exe" if sys.platform == "win32" else "mobius-core"
    return ROOT / "core" / "target" / "release" / name


def _frame(op: bytes, fields: list[bytes]) -> bytes:
    parts = [op, struct.pack("<I", len(fields))]
    for f in fields:
        parts.append(struct.pack("<I", len(f)))
        parts.append(f)
    payload = b"".join(parts)
    return struct.pack("<I", len(payload)) + payload


def _b(s: str) -> bytes | None:
    try:
        return s.encode("utf-8")
    except UnicodeEncodeError:        # lone surrogates: Python handles those itself
        return None


class Core:
    """One child process, used under a lock (the platform is multi-threaded)."""

    def __init__(self, binary: Path) -> None:
        self.binary = binary
        self.lock = threading.Lock()
        self.proc: subprocess.Popen | None = None
        self.broken = False
        self.stats = {"handled": 0, "deferred": 0}
        self._start()
        atexit.register(self.close)

    def _start(self) -> None:
        flags = subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
        self.proc = subprocess.Popen([str(self.binary)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=subprocess.DEVNULL, bufsize=0, creationflags=flags)

    def close(self) -> None:
        if self.proc and self.proc.poll() is None:
            try:
                self.proc.stdin.close()
                self.proc.wait(timeout=2)
            except Exception:  # noqa: BLE001 - shutting down anyway
                self.proc.kill()

    def _read(self, n: int) -> bytes:
        buf = bytearray()
        while len(buf) < n:
            chunk = self.proc.stdout.read(n - len(buf))
            if not chunk:
                raise ConnectionError("mobius-core closed the pipe")
            buf += chunk
        return bytes(buf)

    def call(self, op: bytes, fields: list[bytes]) -> tuple[int, bytes]:
        """Send one request. Any transport failure marks the core broken and
        returns DEFER, so the caller quietly uses Python from then on."""
        if self.broken:
            return ST_DEFER, b""
        with self.lock:
            try:
                self.proc.stdin.write(_frame(op, fields))
                (length,) = struct.unpack("<I", self._read(4))
                reply = self._read(length)
            except (OSError, ConnectionError, struct.error, ValueError):
                self.broken = True
                return ST_DEFER, b""
        return reply[0], reply[1:]

    # ---------------------------------------------------------------- API
    def version(self) -> str:
        status, body = self.call(OP_PING, [])
        return body.decode() if status == ST_OK else "unavailable"

    def parse(self, source_type: str, raw: str):
        """An event dict, NONE, or DEFER."""
        raw_b = _b(raw)
        if raw_b is None:
            return DEFER
        status, body = self.call(OP_PARSE, [source_type.encode(), raw_b])
        return self._event(status, body)

    def parse_many(self, items: list[tuple[str, str]]) -> list:
        """parse() for many (source_type, raw) pairs in one round trip.

        The batch goes as one string (records split by 0x1e, source and line
        by 0x1f) and comes back as one JSON array. Lines the core would defer
        anyway (non-ASCII) or that contain a separator are kept here.
        """
        sendable = [raw.isascii() and "\x1e" not in raw and "\x1f" not in raw for _s, raw in items]
        batch = "\x1e".join(f"{s}\x1f{raw}" for (s, raw), ok in zip(items, sendable) if ok)
        answers = []
        if batch or any(sendable):
            status, body = self.call(OP_PARSE_MANY, [batch.encode("ascii")])
            if status != ST_OK:
                return [DEFER] * len(items)
            answers = json.loads(body)
        out, it = [], iter(answers)
        stats = self.stats
        for (_s, raw), ok in zip(items, sendable):
            if not ok:
                stats["deferred"] += 1
                out.append(DEFER)
                continue
            ev = next(it)
            if isinstance(ev, int):          # 0 = defer
                stats["deferred"] += 1
                out.append(DEFER)
            else:
                stats["handled"] += 1
                if ev is not None:
                    ev["raw_log"] = raw
                out.append(ev)
        return out

    def _event(self, status: int, body: bytes):
        if status == ST_OK:
            self.stats["handled"] += 1
            return json.loads(body)
        if status == ST_NONE:
            self.stats["handled"] += 1
            return NONE
        self.stats["deferred"] += 1
        return DEFER

    def rules(self, events: list[dict], ctx: dict, disabled) -> list[dict] | object:
        """The correlation rules over one entity's window: a list of hit
        dicts (rules.Hit fields), or DEFER."""
        try:
            def names(key):
                # Python reads ctx[key] for these three (KeyError if absent) and ctx.get for the scanners.
                values = ctx.get(key, ()) if key == "authorised_scanners" else ctx[key]
                if any(not isinstance(v, str) for v in values):
                    raise TypeError(key)
                return sorted(values)
            entity = ctx["entity"]
            if not isinstance(entity, str):
                return DEFER
            body = {"entity": entity, "protected_ips": names("protected_ips"), "linux_admins": names("linux_admins"),
                    "expected_fanout": names("expected_fanout"), "authorised_scanners": names("authorised_scanners"),
                    "disabled": sorted(d for d in (disabled or ()) if isinstance(d, str))}
            payload = json.dumps(events)
        except (TypeError, ValueError, KeyError):
            return DEFER
        if not payload.isascii():
            return DEFER
        status, reply = self.call(OP_RULES, [json.dumps(body).encode(), payload.encode()])
        if status != ST_OK:
            self.stats["deferred"] += 1
            return DEFER
        self.stats["handled"] += 1
        return json.loads(reply)

    def pdf_pages(self, data: bytes):
        """Text of each page (list), a refusal message (str: raise PDFError), or DEFER."""
        status, body = self.call(OP_PDF, [bytes(data)])
        if status == ST_OK:
            self.stats["handled"] += 1
            return json.loads(body)
        if status == ST_REFUSED:
            self.stats["handled"] += 1
            return body.decode("utf-8", "replace")
        self.stats["deferred"] += 1
        return DEFER

    def waf_signature(self, values: list[str]):
        """First WAF signature id matching any value, NONE, or DEFER."""
        enc = [_b(v) for v in values]
        if any(v is None for v in enc):
            return DEFER
        status, body = self.call(OP_SIGS, enc)
        return body.decode() if status == ST_OK else NONE if status == ST_NONE else DEFER

    def virtual_patch(self, path: str, decoded: list[tuple[str, str]], patches: list[dict]):
        """First virtual patch id that blocks the request, NONE, or DEFER."""
        fields = [path, str(len(decoded))]
        for name, value in decoded:
            fields += [name, value]
        for p in patches:
            fields += [p["id"], p["path"], p["param"], p["pattern"]]
        enc = [_b(f) for f in fields]
        if any(f is None for f in enc):
            return DEFER
        status, body = self.call(OP_PATCHES, enc)
        return body.decode() if status == ST_OK else NONE if status == ST_NONE else DEFER


_core: Core | None = None
_resolved = False
_init_lock = threading.Lock()


def core() -> Core | None:
    """The shared core, or None when it is switched off or not built."""
    global _core, _resolved
    if _resolved:
        return _core
    with _init_lock:
        if _resolved:
            return _core
        mode = os.environ.get("MOBIUS_NATIVE", "auto").strip().lower()
        binary = Path(os.environ.get("MOBIUS_CORE_BIN") or _default_binary())
        if mode in ("0", "off", "false", "no"):
            _core = None
        elif not binary.is_file():
            if mode in ("1", "on", "true", "yes", "require"):
                raise RuntimeError(f"MOBIUS_NATIVE={mode} but the Rust core is not built: {binary} "
                                   "(run: cargo build --release --manifest-path core/Cargo.toml)")
            _core = None
        else:
            _core = Core(binary)
        _resolved = True
        return _core


class Gateway:
    """The Rust HTTP front door on the public port, with the Python API
    server moved behind it on a private loopback port. Shaped like the
    server objects App.shutdown() stops."""

    def __init__(self, binary: Path, listen: str, upstream: str, web: Path) -> None:
        flags = subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0
        self.proc = subprocess.Popen([str(binary), "gateway", "--listen", listen, "--upstream", upstream, "--web", str(web)],
                                     stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                     creationflags=flags, text=True)
        ready = self.proc.stdout.readline()
        if "listening" not in ready:
            err = self.proc.stderr.read() if self.proc.poll() is not None else ""
            self.proc.kill()
            raise RuntimeError(f"mobius-core gateway did not start on {listen}: {ready.strip()} {err.strip()}")
        self.listen = listen
        atexit.register(self.shutdown)

    def shutdown(self) -> None:
        if self.proc.poll() is None:
            self.proc.kill()
            self.proc.wait(timeout=5)

    def server_close(self) -> None:
        pass


def gateway_wanted() -> bool:
    """The gateway runs whenever the core is on, unless MOBIUS_GATEWAY=0."""
    return core() is not None and os.environ.get("MOBIUS_GATEWAY", "1").strip().lower() not in ("0", "off", "false", "no")


def start_gateway(listen_host: str, listen_port: int, upstream_port: int, web: Path) -> Gateway:
    c = core()
    host = f"[{listen_host}]" if ":" in listen_host else listen_host
    return Gateway(c.binary, f"{host}:{listen_port}", f"127.0.0.1:{upstream_port}", web)


def status() -> dict:
    c = core()
    if c is None:
        return {"enabled": False}
    return {"enabled": not c.broken, "version": c.version(), "binary": str(c.binary), **c.stats}
