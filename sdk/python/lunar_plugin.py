"""LunarUAV Python eklenti SDK (yalnızca standart kütüphane, Python >= 3.8).

Protokol: stdin/stdout üzerinden satır sonlu JSON-RPC 2.0 (UTF-8).
stdout yalnızca protokol mesajları içindir; log() çıktıyı stderr'e yazar.
"""

import json
import queue
import sys
import threading
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Tuple

PARSE_ERROR = -32700
INVALID_REQUEST = -32600
METHOD_NOT_FOUND = -32601
INVALID_PARAMS = -32602
INTERNAL_ERROR = -32603

PERMISSION_DENIED = -32001
PROTECTED_PARAM = -32002
NOT_CONNECTED = -32003
TIMEOUT = -32004


class RpcError(Exception):
    """JSON-RPC hata yanıtı veya host zaman aşımı."""

    def __init__(self, code: int, message: str) -> None:
        super().__init__(message)
        self.code = code
        self.message = message


class InitContext:
    """Host tarafından `initialize` isteği ile gönderilen başlangıç bağlamı."""

    def __init__(
        self,
        plugin_id: str = "",
        core_api: str = "",
        data_dir: Optional[Path] = None,
        lang: str = "tr",
        granted_permissions: Optional[List[str]] = None,
        dependencies: Optional[Dict[str, str]] = None,
        plugin_config: Any = None,
    ) -> None:
        self.plugin_id = plugin_id
        self.core_api = core_api
        self.data_dir = data_dir
        self.lang = lang or "tr"
        self.granted_permissions = granted_permissions or []
        self.dependencies = dependencies or {}
        self.plugin_config = plugin_config

    @property
    def is_english(self) -> bool:
        """Aktif arayüz dili İngilizce ise True döner."""
        return self.lang.lower() == "en"

    @classmethod
    def from_params(cls, params: Any) -> "InitContext":
        if not isinstance(params, dict):
            return cls()
        raw_dir = params.get("data_dir")
        data_dir = Path(raw_dir) if isinstance(raw_dir, str) and raw_dir else None
        raw_perms = params.get("granted_permissions")
        perms = list(raw_perms) if isinstance(raw_perms, list) else []
        raw_deps = params.get("dependencies")
        deps = dict(raw_deps) if isinstance(raw_deps, dict) else {}
        return cls(
            plugin_id=str(params.get("plugin_id") or ""),
            core_api=str(params.get("core_api") or ""),
            data_dir=data_dir,
            lang=str(params.get("lang") or "tr"),
            granted_permissions=perms,
            dependencies=deps,
            plugin_config=params.get("plugin_config"),
        )


def _is_valid_id(value: Any) -> bool:
    return (isinstance(value, int) and not isinstance(value, bool)) or isinstance(
        value, str
    )


def _id_key(value: Any) -> Tuple[str, Any]:
    return (type(value).__name__, value)


class Plugin:
    """LunarUAV eklentisi için satır tabanlı JSON-RPC 2.0 çalıştırıcısı."""

    def __init__(
        self,
        provides: Optional[List[str]] = None,
        topics: Optional[List[str]] = None,
    ) -> None:
        self._provides: List[str] = list(provides) if provides else []
        self._topics: List[str] = list(topics) if topics else []
        self.ctx: InitContext = InitContext()

        self._start_handlers: List[Callable[[InitContext], Any]] = []
        self._event_handlers: Dict[str, List[Callable[[Any], Any]]] = {}
        self._request_handlers: Dict[str, Callable[[Any], Any]] = {}
        self._shutdown_handlers: List[Callable[[], Any]] = []

        self._write_lock = threading.Lock()
        self._pending_lock = threading.Lock()
        self._pending: Dict[Tuple[str, Any], "queue.Queue[Optional[Dict[str, Any]]]"] = {}
        self._next_id = 1
        self._incoming: "queue.Queue[Tuple[str, Any]]" = queue.Queue()

    def on_start(
        self, fn: Callable[[InitContext], Any]
    ) -> Callable[[InitContext], Any]:
        """Host `start` bildirimini gönderdiğinde çağrılacak işlevi kaydeder."""
        self._start_handlers.append(fn)
        return fn

    def on_telemetry(self, fn: Callable[[Any], Any]) -> Callable[[Any], Any]:
        """`telemetry` konusundaki `bus.event` bildirimleri için işlev kaydeder."""
        return self.on_event("telemetry")(fn)

    def on_event(
        self, topic: str
    ) -> Callable[[Callable[[Any], Any]], Callable[[Any], Any]]:
        """Belirtilen `topic` konusundaki `bus.event` bildirimleri için işlev kaydeder."""

        def decorator(fn: Callable[[Any], Any]) -> Callable[[Any], Any]:
            self._event_handlers.setdefault(topic, []).append(fn)
            return fn

        return decorator

    def on_request(
        self, method: str
    ) -> Callable[[Callable[[Any], Any]], Callable[[Any], Any]]:
        """Host veya başka eklentiden gelen özel JSON-RPC isteği için işlev kaydeder."""

        def decorator(fn: Callable[[Any], Any]) -> Callable[[Any], Any]:
            self._request_handlers[method] = fn
            return fn

        return decorator

    def on_shutdown(self, fn: Callable[[], Any]) -> Callable[[], Any]:
        """Kapanışta (`shutdown`) çağrılacak temizleme işlevini kaydeder."""
        self._shutdown_handlers.append(fn)
        return fn

    def log(self, text: str) -> None:
        """Mesajı stderr'e yazar (stdout yalnızca JSON-RPC içindir)."""
        # Write UTF-8 bytes: on Windows the stderr pipe defaults to the ANSI code page,
        # where Turkish characters (ş, ğ, ı) would raise UnicodeEncodeError.
        data = f"{text}\n".encode("utf-8", errors="replace")
        buf = getattr(sys.stderr, "buffer", None)
        if buf is not None:
            buf.write(data)
            buf.flush()
        else:
            sys.stderr.write(data.decode("utf-8"))
            sys.stderr.flush()

    def notify(self, level: str, text: str) -> None:
        """Arayüze `ui.notify` bildirimi gönderir (level: info | warning | error)."""
        self._send_json(
            {
                "jsonrpc": "2.0",
                "method": "ui.notify",
                "params": {"level": level, "text": text},
            }
        )

    def publish(self, topic: str, data: Any) -> None:
        """Eklentinin kendi ad alanına `bus.publish` bildirimi gönderir."""
        self._send_json(
            {
                "jsonrpc": "2.0",
                "method": "bus.publish",
                "params": {"topic": topic, "data": data},
            }
        )

    def subscribe_telemetry(self, max_hz: float = 2) -> Any:
        """`telemetry` konusuna `max_hz` hız sınırıyla abone olur."""
        return self.call(
            "bus.subscribe", {"topic": "telemetry", "max_hz": max_hz}
        )

    def call(
        self, method: str, params: Any = None, timeout: float = 5.0
    ) -> Any:
        """Host'a JSON-RPC isteği gönderir ve yanıtı bekler."""
        resp_q: "queue.Queue[Optional[Dict[str, Any]]]" = queue.Queue(maxsize=1)
        with self._pending_lock:
            req_id = self._next_id
            self._next_id += 1
            key = _id_key(req_id)
            self._pending[key] = resp_q

        msg: Dict[str, Any] = {
            "jsonrpc": "2.0",
            "id": req_id,
            "method": method,
        }
        if params is not None:
            msg["params"] = params

        try:
            self._send_json(msg)
        except Exception as exc:
            with self._pending_lock:
                self._pending.pop(key, None)
            raise RpcError(INTERNAL_ERROR, str(exc)) from exc

        try:
            resp = resp_q.get(timeout=timeout)
        except queue.Empty as exc:
            with self._pending_lock:
                self._pending.pop(key, None)
            raise RpcError(TIMEOUT, "Host yanıt vermedi") from exc

        if resp is None:
            raise RpcError(INTERNAL_ERROR, "Host bağlantısı kapandı")

        err = resp.get("error")
        if isinstance(err, dict):
            raise RpcError(
                int(err.get("code", INTERNAL_ERROR)),
                str(err.get("message", "RPC error")),
            )
        return resp.get("result")

    def _send_json(self, payload: Dict[str, Any]) -> None:
        line = json.dumps(payload, ensure_ascii=False, separators=(",", ":")) + "\n"
        data = line.encode("utf-8")
        with self._write_lock:
            sys.stdout.buffer.write(data)
            sys.stdout.buffer.flush()

    def _send_ok(self, msg_id: Any, result: Any) -> None:
        self._send_json({"jsonrpc": "2.0", "id": msg_id, "result": result})

    def _send_err(self, msg_id: Any, code: int, message: str) -> None:
        self._send_json(
            {
                "jsonrpc": "2.0",
                "id": msg_id,
                "error": {"code": code, "message": message},
            }
        )

    def _wake_pending_closed(self) -> None:
        with self._pending_lock:
            waiters = list(self._pending.values())
            self._pending.clear()
        for q in waiters:
            try:
                q.put_nowait(None)
            except queue.Full:
                pass

    def _reader_loop(self) -> None:
        try:
            while True:
                raw = sys.stdin.buffer.readline()
                if not raw:
                    break
                text = raw.decode("utf-8", errors="replace").strip()
                if not text:
                    continue
                try:
                    obj = json.loads(text)
                except ValueError:
                    self._incoming.put(("parse_error", None))
                    continue

                if not isinstance(obj, dict):
                    self._incoming.put(("parse_error", None))
                    continue

                msg_id = obj.get("id")
                has_id = "id" in obj and _is_valid_id(msg_id)
                if obj.get("jsonrpc") != "2.0":
                    if has_id:
                        self._incoming.put(("parse_error", msg_id))
                    continue

                has_method = isinstance(obj.get("method"), str)
                has_result = "result" in obj
                has_error = "error" in obj

                if has_method and has_id and not has_result and not has_error:
                    self._incoming.put(("request", obj))
                elif has_method and "id" not in obj and not has_result and not has_error:
                    self._incoming.put(("notification", obj))
                elif not has_method and has_id and (has_result ^ has_error):
                    with self._pending_lock:
                        waiter = self._pending.pop(_id_key(msg_id), None)
                    if waiter is not None:
                        try:
                            waiter.put_nowait(obj)
                        except queue.Full:
                            pass
                elif has_id:
                    self._incoming.put(("parse_error", msg_id))
        except Exception as exc:
            self.log(f"stdin okuma hatası: {exc}")
        finally:
            self._wake_pending_closed()
            self._incoming.put(("eof", None))

    def _run_shutdown(self) -> None:
        for fn in self._shutdown_handlers:
            try:
                fn()
            except Exception as exc:
                self.log(f"shutdown hatası: {exc}")

    def run(self) -> None:
        """Okuyucu iş parçacığını başlatır ve `shutdown` gelene kadar çalışır."""
        reader = threading.Thread(target=self._reader_loop, daemon=True)
        reader.start()

        while True:
            kind, payload = self._incoming.get()
            if kind == "eof":
                self._run_shutdown()
                return
            if kind == "parse_error":
                if payload is not None:
                    self._send_err(payload, PARSE_ERROR, "parse error")
                continue

            method = payload.get("method", "")
            params = payload.get("params")

            if kind == "request":
                msg_id = payload["id"]
                if method == "initialize":
                    self.ctx = InitContext.from_params(params)
                    result: Dict[str, Any] = {}
                    if self._provides:
                        result["provides"] = self._provides
                    if self._topics:
                        result["topics"] = self._topics
                    self._send_ok(msg_id, result)
                elif method == "ping":
                    self._send_ok(msg_id, "pong")
                elif method == "shutdown":
                    self._run_shutdown()
                    self._send_ok(msg_id, {"clean": True})
                    return
                elif method in self._request_handlers:
                    try:
                        res = self._request_handlers[method](params)
                        self._send_ok(msg_id, res)
                    except RpcError as exc:
                        self._send_err(msg_id, exc.code, exc.message)
                    except Exception as exc:
                        self.log(f"istek hatası ({method}): {exc}")
                        self._send_err(msg_id, INTERNAL_ERROR, str(exc))
                else:
                    self._send_err(
                        msg_id, METHOD_NOT_FOUND, f"method not found: {method}"
                    )
            elif kind == "notification":
                if method == "start":
                    for fn in self._start_handlers:
                        try:
                            fn(self.ctx)
                        except Exception as exc:
                            self.log(f"start hatası: {exc}")
                elif method == "bus.event":
                    if isinstance(params, dict):
                        topic = str(params.get("topic") or "")
                        data = params.get("data")
                        for fn in self._event_handlers.get(topic, []):
                            try:
                                fn(data)
                            except Exception as exc:
                                self.log(f"event hatası ({topic}): {exc}")
                elif method == "shutdown":
                    self._run_shutdown()
                    return
