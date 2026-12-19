"""Merhaba Python — arm/disarm ve mod değişimlerini izleyip bildiren örnek eklenti."""

import sys
from pathlib import Path

# SDK'yi main.py yanından (kopyalandıysa) veya repodaki ../../ klasöründen yükler.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(1, str(Path(__file__).resolve().parent / ".." / ".."))
from lunar_plugin import Plugin

p = Plugin()
state = {"armed": None, "mode": None}


@p.on_start
def start(ctx):
    p.log("merhaba-python başlatıldı")
    p.subscribe_telemetry(max_hz=2)


@p.on_telemetry
def telem(t):
    if not isinstance(t, dict):
        return
    armed = t.get("armed")
    if isinstance(armed, bool):
        if state["armed"] is not None and armed != state["armed"]:
            en = p.ctx.is_english
            msg = ("Armed" if en else "Arm edildi") if armed else ("Disarmed" if en else "Disarm edildi")
            p.log(msg)
            p.notify("info", msg)
        state["armed"] = armed
    mode = t.get("mode")
    if isinstance(mode, str) and mode:
        if state["mode"] is not None and mode != state["mode"]:
            p.log(f"Mod değişti: {state['mode']} -> {mode}")
        state["mode"] = mode


p.run()
