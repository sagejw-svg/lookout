#!/usr/bin/env python3
"""Pull Lookout's activity log off the RT-950 Pro and write CSV and JSON.

    python3 tools/lookout_log.py lookout-log --port auto
    python3 tools/lookout_log.py lookout-log --from-dump flash.bin

PORT is the programming cable (`auto`, a device, or a radio name in radios.toml). The radio must be
running Lookout. The cable export reads the live log and does not transmit.

`--from-dump` reads a whole-chip backup instead. A v1 backup (magic LK01 in the sector at 0x00D000),
a v2/v3 backup (LK02, 44-byte records) and a v4 backup (LK04, 56-byte records) all decode. Records
are at 0x0C8000. A dump also carries the prefs sector at 0x0CB000: the last self-test and the ignore
list. Calibration is only read, never written.
"""
import argparse
import csv
import json
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

REC = 56
REC_V2 = 44
HDR = 64
CONFIG = 0x00D000
RECORDS = 0x0C8000
PREFS = 0x0CB000
RING = 0x0D6000
RING_SECTORS = 8
EV = 32
PREFS_A = 0x0DF000
PREFS_B = 0x0DE000
SIGINT_READ = 0x65

FIELDS = [
    "freq_hz", "mhz", "count", "open_s", "first_s", "last_s", "first_clock", "last_clock",
    "peak_dbm", "last_dbm", "tone", "dtmf", "fresh", "close_call", "lat", "lon",
]


def decode_record(b):
    freq = struct.unpack_from("<I", b, 0)[0]
    count, first_clock, last_clock = struct.unpack_from("<HHH", b, 4)
    peak, last, tone = struct.unpack_from("<hhH", b, 10)
    first_s, last_s = struct.unpack_from("<II", b, 16)
    dtmf_n = min(b[32], 8)
    dtmf = bytes(b[24:24 + dtmf_n]).decode("ascii", "replace")
    close = False
    lat = None
    lon = None
    if len(b) >= REC and b[42] & 1:
        lat = struct.unpack_from("<i", b, 44)[0] / 1e7
        lon = struct.unpack_from("<i", b, 48)[0] / 1e7
    if len(b) >= REC:
        close = b[42] & 2 != 0
    open_s = struct.unpack_from("<I", b, 52)[0] if len(b) >= REC else 0
    return {
        "freq_hz": freq * 10,
        "mhz": round(freq / 100000, 5),
        "count": count,
        "open_s": open_s,
        "first_s": first_s,
        "last_s": last_s,
        "first_clock": None if first_clock == 0xFFFF else first_clock,
        "last_clock": None if last_clock == 0xFFFF else last_clock,
        "peak_dbm": peak,
        "last_dbm": last,
        "tone": tone,
        "dtmf": dtmf,
        "fresh": b[41] != 0,
        "close_call": close,
        "lat": lat,
        "lon": lon,
    }


def decode_v1(sector):
    n = struct.unpack_from("<H", sector, 4)[0]
    rows = []
    for i in range(min(n, 48)):
        b = sector[8 + i * 24:8 + (i + 1) * 24]
        if len(b) < 24:
            break
        freq, at_s = struct.unpack_from("<II", b, 0)
        clock = struct.unpack_from("<H", b, 8)[0]
        rssi, tone = struct.unpack_from("<hH", b, 10)
        dtmf_n = min(b[22], 8)
        rows.append({
            "freq_hz": freq * 10,
            "mhz": round(freq / 100000, 5),
            "count": 1,
            "open_s": 0,
            "first_s": at_s,
            "last_s": at_s,
            "first_clock": None if clock == 0xFFFF else clock,
            "last_clock": None if clock == 0xFFFF else clock,
            "peak_dbm": rssi,
            "last_dbm": rssi,
            "tone": tone,
            "dtmf": bytes(b[14:14 + dtmf_n]).decode("ascii", "replace"),
            "fresh": False,
            "close_call": False,
            "lat": None,
            "lon": None,
        })
    return rows


def crc16(data):
    c = 0xFFFF
    for b in data:
        c ^= b << 8
        for _ in range(8):
            c = ((c << 1) ^ 0x1021) & 0xFFFF if c & 0x8000 else (c << 1) & 0xFFFF
    return c


def decode_ring(data):
    rows = []
    end = RING + RING_SECTORS * 4096
    addr = RING
    while addr + EV <= end and addr + EV <= len(data):
        b = data[addr:addr + EV]
        addr += EV
        if b[0] < 1 or b[0] > 12:
            continue
        if struct.unpack_from("<H", b, 30)[0] != crc16(b[:30]):
            continue
        freq, rssi, tone, at_s, lat, lon = struct.unpack_from("<IhHIii", b, 2)
        rows.append({
            "freq_hz": freq * 10,
            "mhz": round(freq / 100000, 5),
            "count": 1,
            "open_s": 0,
            "first_s": at_s,
            "last_s": at_s,
            "first_clock": None,
            "last_clock": None,
            "peak_dbm": rssi,
            "last_dbm": rssi,
            "tone": tone,
            "dtmf": "",
            "fresh": False,
            "close_call": b[0] in (2, 6),
            "lat": lat / 1e7 if b[1] else None,
            "lon": lon / 1e7 if b[1] else None,
            "kind": b[0],
            "pi": tone if b[0] in (7, 8) else None,
            "pty": b[24] if b[0] == 7 else None,
            "hd": bool(b[25]) if b[0] == 7 else None,
            "ps": (b[26:30] + b"    ").decode("ascii", "replace") if b[0] == 7 else "",
            "heading": tone if b[0] == 10 else None,
        })
    return rows


def from_dump(path):
    data = open(path, "rb").read()
    if len(data) < RECORDS + REC_V2:
        sys.exit(f"{path}: shorter than a whole-chip backup")
    ring = decode_ring(data) if len(data) >= PREFS_A + 256 else []
    if ring:
        meta = {"source": path, "format": "ring"}
        for prefs_at in (PREFS_A, PREFS_B, PREFS):
            if len(data) >= prefs_at + 256:
                got = decode_prefs(data[prefs_at:prefs_at + 256])
                if got:
                    meta.update(got)
                    break
        return ring, meta
    head = data[CONFIG:CONFIG + 4096]
    if head[:4] == b"LK01":
        return decode_v1(head), {"source": path, "format": "LK01"}
    if head[:4] == b"LK04":
        rec = REC
        fmt = "LK04"
    elif head[:4] == b"LK02":
        rec = REC_V2
        fmt = "LK02"
    else:
        sys.exit(f"{path}: no Lookout log at 0x00D000")
    n = struct.unpack_from("<H", head, 4)[0]
    profile = head[6]
    hours = list(struct.unpack_from("<24H", head, 8))
    rows = [decode_record(data[RECORDS + i * rec:RECORDS + (i + 1) * rec]) for i in range(n)]
    meta = {"source": path, "format": fmt, "profile": profile, "hours": hours}
    if len(data) >= PREFS + 256:
        meta.update(decode_prefs(data[PREFS:PREFS + 256]))
    return rows, meta


def decode_prefs(buf):
    if len(buf) < 16 or buf[:4] not in (b"LK03", b"LK05"):
        return {}
    if buf[:4] == b"LK05" and struct.unpack_from("<H", buf, 254)[0] != crc16(buf[:254]):
        return {}
    n = min(buf[10], 24)
    ignores = []
    for i in range(n):
        at = 16 + i * 5
        freq = struct.unpack_from("<I", buf, at)[0]
        ignores.append({"mhz": round(freq / 100000, 5), "tag": "birdie" if buf[at + 4] == 2 else "ignore"})
    bits = buf[11]
    names = ["bk4829_a", "bk4829_b", "si4732", "rssi", "log_sector", "power_cycle", "battery", "gps"]
    out = {
        "self_test": {name: bool(bits & (1 << i)) for i, name in enumerate(names)},
        "self_test_mv": struct.unpack_from("<H", buf, 12)[0],
        "label_pack": buf[9],
        "ignore": ignores,
    }
    if len(buf) > 143 and buf[143] == 0xA4:
        out["gps_log"] = buf[136] != 0
        out["close_call_dbm"] = struct.unpack_from("<h", buf, 137)[0]
        out["close_call_bands"] = buf[139]
        out["close_call_dnd"] = buf[140] != 0
        out["close_call_priority"] = buf[141] != 0
        out["auto_pack"] = buf[142] != 0
    return out


def from_radio(port):
    import ferrite_link
    rows = []
    with ferrite_link.Radio(port) as radio:
        status, head = radio.link.ask(SIGINT_READ, struct.pack("<H", 0xFFFF))
        profile, hours = None, None
        extra = {}
        if status == 0 and len(head) >= 51:
            profile = head[2]
            hours = list(struct.unpack_from("<24H", head, 3))
            if len(head) >= 56:
                bits = head[51]
                names = ["bk4829_a", "bk4829_b", "si4732", "rssi", "log_sector", "power_cycle", "battery", "gps"]
                extra["self_test"] = {name: bool(bits & (1 << i)) for i, name in enumerate(names)}
                extra["self_test_mv"] = struct.unpack_from("<H", head, 52)[0]
                extra["label_pack"] = head[54]
                n = min(head[55], 24)
                ignores = []
                at = 56
                for _ in range(n):
                    if at + 5 > len(head):
                        break
                    freq = struct.unpack_from("<I", head, at)[0]
                    ignores.append({"mhz": round(freq / 100000, 5), "tag": "birdie" if head[at + 4] == 2 else "ignore"})
                    at += 5
                extra["ignore"] = ignores
        start = 0
        total = None
        while total is None or start < total:
            status, ans = radio.link.ask(SIGINT_READ, struct.pack("<H", start))
            if status != 0 or len(ans) < 5:
                sys.exit("the radio's log answer was short")
            total, got, n = struct.unpack_from("<HHB", ans, 0)
            if got != start:
                sys.exit("the radio's log answer started at the wrong record")
            body = ans[5:]
            if len(body) < n * REC:
                sys.exit("the radio's log answer was cut short")
            for i in range(n):
                rows.append(decode_record(body[i * REC:(i + 1) * REC]))
            if n == 0:
                break
            start += n
        stations = []
        for i in range(12):
            status, ans = radio.link.ask(SIGINT_READ, struct.pack("<H", 0xFE00 | i))
            if status != 0 or len(ans) < 1:
                break
            n = ans[0]
            if i >= n or len(ans) < 49:
                break
            freq, = struct.unpack_from("<H", ans, 1)
            ps = ans[3:11].decode("ascii", "replace")
            pi, = struct.unpack_from("<H", ans, 11)
            pty, rssi, hd, gps = ans[13:17]
            lat, lon = struct.unpack_from("<ii", ans, 17)
            rt = ans[25:49].split(b"\0", 1)[0].decode("ascii", "replace")
            stations.append({
                "mhz": freq / 100, "ps": ps, "pi": pi, "pty": pty, "rssi": rssi,
                "hd": bool(hd), "lat": lat / 1e7 if gps else None, "lon": lon / 1e7 if gps else None, "rt": rt,
            })
    meta = {"source": port, "format": "LK04", "profile": profile, "hours": hours, "rds": stations}
    meta.update(extra)
    return rows, meta


KINDS = {
    1: "hit", 2: "close", 3: "same", 4: "aprs", 5: "cw", 6: "counter",
    7: "rds", 8: "rds2", 9: "tri", 10: "bearing", 11: "dsc", 12: "lora",
}


def located(rows):
    out = []
    for row in rows:
        lat, lon = row.get("lat"), row.get("lon")
        if lat in (None, "", "None") or lon in (None, "", "None"):
            continue
        out.append(row)
    return out


def write_kml(path, rows):
    marks = []
    for row in located(rows):
        name = f"{row.get('mhz')} {KINDS.get(row.get('kind'), 'hit')}"
        marks.append(
            "<Placemark><name>" + name + "</name><Point><coordinates>"
            + f"{row['lon']},{row['lat']},0</coordinates></Point></Placemark>"
        )
    body = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\"><Document>\n"
    body += "\n".join(marks) + "\n</Document></kml>\n"
    open(path, "w").write(body)


def write_gpx(path, rows):
    pts = []
    for row in located(rows):
        pts.append(f"<wpt lat=\"{row['lat']}\" lon=\"{row['lon']}\"><name>{row.get('mhz')}</name></wpt>")
    open(path, "w").write(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"lookout\">\n"
        + "\n".join(pts) + "\n</gpx>\n"
    )


def write_out(base, rows, meta):
    csv_path, json_path = base + ".csv", base + ".json"
    fields = list(FIELDS) + ["kind", "pi", "pty", "hd", "ps", "heading"]
    with open(csv_path, "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=fields, extrasaction="ignore")
        w.writeheader()
        for row in rows:
            w.writerow(row)
    with open(json_path, "w") as f:
        json.dump({"meta": meta, "hits": rows}, f, indent=2)
        f.write("\n")
    write_kml(base + ".kml", rows)
    write_gpx(base + ".gpx", rows)
    print(f"{len(rows)} frequencies -> {csv_path}, {json_path}, {base}.kml and {base}.gpx")


def main():
    p = argparse.ArgumentParser(description="Export Lookout's activity log as CSV and JSON")
    p.add_argument("base", help="output path without extension")
    p.add_argument("--port", help="cable port, or auto")
    p.add_argument("--from-dump", metavar="FLASH.BIN", help="decode a whole-chip backup instead of the cable")
    a = p.parse_args()
    if a.from_dump:
        rows, meta = from_dump(a.from_dump)
    elif a.port:
        import ferrite_link
        try:
            port = ferrite_link.resolve_port(a.port, cable_only=True)
        except ferrite_link.PortError as e:
            sys.exit(str(e))
        rows, meta = from_radio(port)
    else:
        p.error("give --port, or --from-dump FLASH.BIN")
    write_out(a.base, rows, meta)


if __name__ == "__main__":
    main()
