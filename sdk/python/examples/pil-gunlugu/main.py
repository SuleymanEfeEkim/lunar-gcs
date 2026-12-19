"""Pil Günlüğü — uçuş başına pil CSV kaydı ve düşük hücre uyarısı."""

import sys, time
from datetime import datetime, timezone
from pathlib import Path

# SDK'yi main.py yanından (kopyalandıysa) veya repodaki ../../ klasöründen yükler.
sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(1, str(Path(__file__).resolve().parent / ".." / ".."))
from lunar_plugin import Plugin

p = Plugin()
cfg = {"hucre_sayisi": 4, "min_hucre_v": 3.5}
st = {"armed": False, "file": None, "t0": 0.0, "last_t": 0.0, "min_v": None, "mah": None, "last_warn": -999.0}


def load_cfg(data_dir):
    path = (data_dir / "pil.toml") if data_dir else None
    if not path or not path.is_file():
        return
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = line.split("#", 1)[0].strip()
        if "=" not in line:
            continue
        k, v = (s.strip() for s in line.split("=", 1))
        try:
            if k == "hucre_sayisi":
                cfg[k] = max(1, int(float(v)))
            elif k == "min_hucre_v":
                cfg[k] = float(v)
        except ValueError:
            pass


def close_log():
    if st["file"] is not None:
        st["file"].close()
        st["file"] = None
        parts = []
        if st["mah"] is not None:
            parts.append(f"{st['mah']:.0f} mAh")
        if st["min_v"] is not None:
            parts.append(f"min {st['min_v']:.2f} V")
        summary = ", ".join(parts) if parts else ("no data" if p.ctx.is_english else "veri yok")
        p.notify("info", f"Battery: {summary}" if p.ctx.is_english else f"Pil özeti: {summary}")


@p.on_start
def start(ctx):
    load_cfg(ctx.data_dir)
    p.subscribe_telemetry(max_hz=2)


@p.on_telemetry
def telem(t):
    if not isinstance(t, dict):
        return
    now = time.monotonic()
    armed = bool(t.get("armed"))
    v, cur, rem = t.get("battery_voltage"), t.get("battery_current"), t.get("battery_percent")
    alt = t.get("alt_rel") if t.get("alt_rel") is not None else t.get("alt")
    if armed and not st["armed"] and p.ctx.data_dir is not None:
        out_dir = p.ctx.data_dir / "pil"
        out_dir.mkdir(parents=True, exist_ok=True)
        stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
        st["file"] = (out_dir / f"{stamp}.csv").open("w", encoding="utf-8", newline="")
        st["file"].write("t_s,voltage,current,remaining,alt_rel\n")
        st.update({"t0": now, "last_t": now, "min_v": None, "mah": None})
    if armed and st["file"] is not None:
        dt, st["last_t"] = max(0.0, now - st["last_t"]), now
        row = [f"{now - st['t0']:.2f}"] + ["" if x is None else str(x) for x in (v, cur, rem, alt)]
        st["file"].write(",".join(row) + "\n")
        st["file"].flush()
        if isinstance(v, (int, float)):
            st["min_v"] = v if st["min_v"] is None else min(st["min_v"], v)
        if isinstance(t.get("battery_used_mah"), (int, float)):
            st["mah"] = float(t["battery_used_mah"])
        elif isinstance(cur, (int, float)):
            st["mah"] = (st["mah"] or 0.0) + cur * dt / 3.6
    if armed and isinstance(v, (int, float)) and v / cfg["hucre_sayisi"] < cfg["min_hucre_v"]:
        if now - st["last_warn"] >= 30.0:
            st["last_warn"] = now
            cell_v = v / cfg["hucre_sayisi"]
            p.notify("warning", f"Low cell: {cell_v:.2f} V" if p.ctx.is_english else f"Düşük hücre: {cell_v:.2f} V")
    if not armed and st["armed"]:
        close_log()
    st["armed"] = armed


p.on_shutdown(close_log)
p.run()
