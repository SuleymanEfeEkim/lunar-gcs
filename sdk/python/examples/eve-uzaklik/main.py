"""Eve Uzaklık — ev noktasından belirlenen sınırı aşınca uyarı verir."""

import math
import sys
from pathlib import Path

# SDK'yi main.py yanından (kopyalandıysa) veya repodaki ../../ klasöründen yükler.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(1, str(Path(__file__).resolve().parent / ".." / ".."))
from lunar_plugin import Plugin

p = Plugin()
cfg = {"uyari_m": 400.0}
state = {"warned": False}


def load_cfg(data_dir):
    path = (data_dir / "uzaklik.toml") if data_dir else None
    if not path or not path.is_file():
        return
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = line.split("#", 1)[0].strip()
        if line.startswith("uyari_m") and "=" in line:
            try:
                cfg["uyari_m"] = float(line.split("=", 1)[1].strip())
            except ValueError:
                pass


def haversine_m(lat1, lon1, lat2, lon2):
    r = 6371000.0
    p1, p2 = math.radians(lat1), math.radians(lat2)
    dp, dl = math.radians(lat2 - lat1), math.radians(lon2 - lon1)
    a = math.sin(dp / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 2 * r * math.asin(min(1.0, math.sqrt(a)))


@p.on_start
def start(ctx):
    load_cfg(ctx.data_dir)
    p.subscribe_telemetry(max_hz=2)


@p.on_telemetry
def telem(t):
    if not isinstance(t, dict):
        return
    dist = t.get("dist_home_m")
    if not isinstance(dist, (int, float)):
        coords = (t.get("home_lat"), t.get("home_lon"), t.get("lat"), t.get("lon"))
        if all(isinstance(c, (int, float)) for c in coords):
            dist = haversine_m(*coords)
        else:
            return
    limit = cfg["uyari_m"]
    if dist > limit and not state["warned"]:
        state["warned"] = True
        msg = f"Distance from home: {dist:.0f} m" if p.ctx.is_english else f"Evden uzaklık: {dist:.0f} m"
        p.notify("warning", msg)
    elif dist < limit * 0.9:
        state["warned"] = False


p.run()
