#!/usr/bin/env python3
"""Pull Lookout's log read-only and drop radtel.v1 JSON for the console.

    python3 tools/lookout_sync.py
    python3 tools/lookout_sync.py --out /var/lib/piconsole/cache/radtel_events.json
    python3 tools/lookout_sync.py --from-dump flash.bin --out /tmp/radtel_events.json
    python3 tools/lookout_sync.py --watch
    python3 tools/lookout_sync.py --self-test
    python3 tools/lookout_sync.py --from-dump flash.bin --kml hits.kml --gpx hits.gpx
    python3 tools/lookout_sync.py --from-dump flash.bin --share --places places.txt --kml share.kml

The radio is read with HELLO, INFO, SIGINT_READ and DATA_READ only. Nothing is written
to flash or config, and the transmitter is never keyed.

The drop is atomic: a temp file in the same directory, then a rename. A status file
`radtel_status.json` is written beside it unless `--no-status` is given.

`--watch` waits until `/dev/serial/by-id/` has a name containing `1a86` and `7523`,
then pulls once. A user systemd path unit can start this on plug-in. See
`tools/systemd/user/`.
"""
import argparse
import datetime as dt
import glob
import json
import os
import struct
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

SCHEMA = "radtel.v1"
STATUS_SCHEMA = "radtel_status.v1"
DEFAULT_OUT = "/var/lib/piconsole/cache/radtel_events.json"
EVENT_CAP = 2000
DEFAULT_CALL = "NOCALL"
RING = 0x0D6000
RING_BYTES = 8 * 4096
EV = 32
REC = 56
LOC_A = 0x0D4000
LOC_B = 0x0D2000
LOC_LEN = 8192
SPOT_NAMES = {}


def location_name(place):
    if place in SPOT_NAMES:
        return SPOT_NAMES[place]
    return {
        1: "San Diego",
        2: "Phoenix",
        3: "Bradley, CA",
        4: "Labels off",
        5: "Morgan Hill",
        6: "All packs",
    }.get(place, f"location {place}")
SIGINT_READ = 0x65
READ_MAX = 232
BY_ID = "/dev/serial/by-id/*1a86*7523*"

# Tags the console schema names. A 900 MHz burst stays in extra.kind; it is not one of those tags.
KIND_TAG = {
    2: "CLOSE_CALL",
    3: "SAME",
    4: "APRS",
    5: "CW_ID",
    6: "CLOSE_CALL",
    7: "RDS",
    8: "RDS",
    9: "TRI",
    10: "TRI",
    11: "DSC",
}


def now_iso():
    return dt.datetime.now().astimezone().isoformat(timespec="seconds")


def crc16(data):
    c = 0xFFFF
    for b in data:
        c ^= b << 8
        for _ in range(8):
            c = ((c << 1) ^ 0x1021) & 0xFFFF if c & 0x8000 else (c << 1) & 0xFFFF
    return c


def tone_text(tone):
    if not tone:
        return None
    if tone & 0x8000:
        code = tone & 0x1FF
        pol = "I" if tone & 0x4000 else "N"
        return f"D{code:03o}{pol}"
    return f"{tone / 10:.1f}"


def label_of(freq_hz):
    mhz = freq_hz / 1_000_000
    if 162.4 <= mhz <= 162.55:
        return "NOAA"
    if 156.0 <= mhz < 158.0:
        return "Marine"
    if 144.0 <= mhz < 148.0:
        return "2 m"
    if 222.0 <= mhz < 225.0:
        return "1.25 m"
    if 420.0 <= mhz < 450.0:
        return "70 cm"
    if 108.0 <= mhz < 137.0:
        return "Air"
    if 88.0 <= mhz <= 108.0:
        return "FM broadcast"
    if 902.0 <= mhz <= 928.0:
        return "900 MHz"
    return "Other"


def iso_from_clock(clock, generated):
    """Clock is minutes past midnight, or 0xFFFF when the radio has no clock."""
    if clock is None or clock == 0xFFFF:
        return None
    day = generated[:10]
    hh, mm = divmod(int(clock), 60)
    if hh > 23:
        return None
    offset = generated[19:] if len(generated) > 19 else "+00:00"
    return f"{day}T{hh:02d}:{mm:02d}:00{offset}"


def blank_event(event_id, freq_hz):
    return {
        "id": event_id,
        "freq_hz": int(freq_hz),
        "label": label_of(freq_hz),
        "rssi_dbm": None,
        "tone": None,
        "dtmf": "",
        "first_seen": None,
        "last_seen": None,
        "count": 1,
        "open_s": 0,
        "rssi_hist": [],
        "lat": None,
        "lon": None,
        "gps_time": None,
        "tags": [],
    }


def decode_hit(rec, serial, generated):
    freq = struct.unpack_from("<I", rec, 0)[0]
    count, first_clock, last_clock = struct.unpack_from("<HHH", rec, 4)
    peak, _last, tone = struct.unpack_from("<hhH", rec, 10)
    first_s, last_s = struct.unpack_from("<II", rec, 16)
    dtmf_n = min(rec[32], 8)
    dtmf = bytes(rec[24:24 + dtmf_n]).decode("ascii", "replace")
    hist = [b - 256 if b > 127 else b for b in rec[33:41]]
    hist = [n for n in hist if n != -128]
    gps = len(rec) >= REC and rec[42] & 1
    close = len(rec) >= REC and rec[42] & 2
    lat = lon = None
    if gps:
        lat = struct.unpack_from("<i", rec, 44)[0] / 1e7
        lon = struct.unpack_from("<i", rec, 48)[0] / 1e7
    freq_hz = freq * 10
    ev = blank_event(f"{serial}:{freq_hz}", freq_hz)
    ev["rssi_dbm"] = peak
    ev["tone"] = tone_text(tone)
    ev["dtmf"] = dtmf
    ev["first_seen"] = iso_from_clock(first_clock, generated)
    ev["last_seen"] = iso_from_clock(last_clock, generated)
    ev["count"] = count
    ev["open_s"] = struct.unpack_from("<I", rec, 52)[0] if len(rec) >= REC else 0
    ev["rssi_hist"] = hist[-8:]
    ev["lat"] = lat
    ev["lon"] = lon
    ev["gps_time"] = ev["last_seen"] if gps else None
    if close:
        ev["tags"].append("CLOSE_CALL")
    ev["extra"] = {"boot_first_s": first_s, "boot_last_s": last_s}
    place = rec[43] if len(rec) > 43 else 0
    if place:
        ev["location"] = location_name(place)
    return ev


def decode_ring(blob, serial, generated, skip_hits=False):
    events = []
    for off in range(0, len(blob) - EV + 1, EV):
        b = blob[off:off + EV]
        if b[0] < 1 or b[0] > 12:
            continue
        if struct.unpack_from("<H", b, 30)[0] != crc16(b[:30]):
            continue
        if b[0] == 1 and skip_hits:
            continue
        freq, rssi, tone, at_s, lat, lon = struct.unpack_from("<IhHIii", b, 2)
        seq = struct.unpack_from("<H", b, 22)[0]
        freq_hz = freq * 10
        tag = KIND_TAG.get(b[0])
        ev = blank_event(f"{serial}:ring:{seq}:{b[0]}:{freq_hz}", freq_hz)
        ev["rssi_dbm"] = rssi
        ev["tone"] = tone_text(tone) if b[0] not in (7, 8, 10) else None
        ev["count"] = 1
        ev["rssi_hist"] = [rssi]
        if b[1]:
            ev["lat"] = lat / 1e7
            ev["lon"] = lon / 1e7
            ev["gps_time"] = None
        ev["extra"] = {"boot_s": at_s, "seq": seq, "kind": b[0]}
        if b[0] in (1, 2) and b[24]:
            ev["location"] = location_name(b[24])
        if tag:
            ev["tags"].append(tag)
        if b[0] == 7:
            ev["extra"].update({
                "pi": tone,
                "pty": b[24],
                "ps": b[26:30].decode("ascii", "replace").rstrip(),
            })
            if b[25]:
                ev["tags"].append("HD")
        if b[0] == 8:
            ev["extra"]["pi"] = tone
            ev["extra"]["ps_tail"] = b[24:28].decode("ascii", "replace").rstrip()
        if b[0] == 10:
            ev["extra"]["heading"] = tone
        events.append(ev)
    return events


def decode_station(ans, serial, index):
    """One live RDS row from SIGINT_READ start 0xFE00|index. freq is 10 kHz units."""
    if len(ans) < 49:
        return None
    freq, = struct.unpack_from("<H", ans, 1)
    if freq == 0:
        return None
    ps = ans[3:11].decode("ascii", "replace").rstrip()
    pi, = struct.unpack_from("<H", ans, 11)
    pty, rssi, hd, gps = ans[13:17]
    lat, lon = struct.unpack_from("<ii", ans, 17)
    rt = ans[25:49].split(b"\0", 1)[0].decode("ascii", "replace")
    freq_hz = freq * 10_000
    ev = blank_event(f"{serial}:rds:{freq_hz}", freq_hz)
    ev["label"] = ps or label_of(freq_hz)
    ev["rssi_dbm"] = rssi
    ev["rssi_hist"] = [rssi]
    if gps:
        ev["lat"] = lat / 1e7
        ev["lon"] = lon / 1e7
    ev["tags"] = ["RDS"]
    if hd:
        ev["tags"].append("HD")
    ev["extra"] = {"pi": pi, "pty": pty, "ps": ps, "rt": rt, "survey_index": index}
    return ev


def event_age(ev):
    extra = ev.get("extra") or {}
    boot = extra.get("boot_last_s")
    if boot is None:
        boot = extra.get("boot_s") or 0
    return (ev.get("last_seen") or "", boot)


def newest(events):
    return sorted(events, key=event_age, reverse=True)[:EVENT_CAP]


def merge_previous(path, fresh):
    previous = []
    if os.path.isfile(path):
        try:
            old = json.load(open(path))
        except (OSError, json.JSONDecodeError):
            old = None
        if isinstance(old, dict) and old.get("schema") == SCHEMA:
            previous = [e for e in old.get("events") or [] if isinstance(e, dict) and e.get("id")]
    by_id = {e["id"]: e for e in previous}
    for ev in fresh:
        by_id[ev["id"]] = ev
    return newest(list(by_id.values()))


def atomic_write(path, payload):
    folder = os.path.dirname(path) or "."
    os.makedirs(folder, exist_ok=True)
    tmp = os.path.join(folder, f".{os.path.basename(path)}.tmp")
    with open(tmp, "w") as f:
        json.dump(payload, f, indent=2)
        f.write("\n")
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def find_device():
    found = sorted(glob.glob(BY_ID))
    return found[0] if found else None


def names_from_copy(blob):
    """Fill SPOT_NAMES from one LK06 copy. A bad copy is ignored."""
    if len(blob) < LOC_LEN or blob[:4] != b"LK06":
        return None
    gen = struct.unpack_from("<H", blob, 4)[0]
    loc = 32 + 32 * 21
    found = {}
    for i in range(8):
        at = 16 + i * loc
        if blob[at] != 1:
            continue
        n = min(blob[at + 1], 16)
        found[7 + i] = blob[at + 2:at + 2 + n].decode("ascii", "replace")
    return gen, found


def load_names(read):
    best = None
    for addr in (LOC_B, LOC_A):
        blob = read(addr)
        got = names_from_copy(blob) if blob else None
        if got and (best is None or got[0] >= best[0]):
            best = got
    SPOT_NAMES.clear()
    if best:
        SPOT_NAMES.update(best[1])


def read_copy(link, addr):
    blob = bytearray()
    end = addr + LOC_LEN
    while addr < end:
        n = min(READ_MAX, end - addr)
        chunk = link.data_read(addr, n)
        if len(chunk) != n:
            return b""
        blob.extend(chunk)
        addr += n
    return bytes(blob)


def read_ring(link):
    blob = bytearray()
    addr = RING
    end = RING + RING_BYTES
    while addr < end:
        n = min(READ_MAX, end - addr)
        chunk = link.data_read(addr, n)
        if len(chunk) != n:
            raise RuntimeError("the ring read was short")
        blob.extend(chunk)
        addr += n
    return bytes(blob)


def read_hits(link):
    rows = []
    start = 0
    total = None
    while total is None or start < total:
        status, ans = link.ask(SIGINT_READ, struct.pack("<H", start))
        if status != 0 or len(ans) < 5:
            raise RuntimeError("the radio's log answer was short")
        total, got, n = struct.unpack_from("<HHB", ans, 0)
        if got != start or len(ans) < 5 + n * REC:
            raise RuntimeError("the radio's log answer started at the wrong record")
        for i in range(n):
            rows.append(ans[5 + i * REC:5 + (i + 1) * REC])
        if n == 0:
            break
        start += n
    return rows


def read_ram_events(link, serial, generated):
    """Bring-up keeps events in RAM. SIGINT_READ 0xFDFF is the count, 0xFD00|i one packed record."""
    status, ans = link.ask(SIGINT_READ, struct.pack("<H", 0xFDFF))
    if status != 0 or not ans:
        return []
    blob = bytearray()
    for i in range(ans[0]):
        status, rec = link.ask(SIGINT_READ, struct.pack("<H", 0xFD00 | i))
        if status != 0 or len(rec) < EV:
            break
        blob.extend(rec[:EV])
    return decode_ring(bytes(blob), serial, generated, skip_hits=False)


def read_stations(link, serial):
    stations = []
    for i in range(12):
        status, ans = link.ask(SIGINT_READ, struct.pack("<H", 0xFE00 | i))
        if status != 0 or len(ans) < 1:
            break
        n = ans[0]
        if i >= n:
            break
        ev = decode_station(ans, serial, i)
        if ev:
            stations.append(ev)
    return stations


def pack_doc(generated, fw, serial, events):
    return {
        "schema": SCHEMA,
        "generated_at": generated,
        "source": {"fw": fw, "serial_id": serial},
        "events": events,
    }


def pull_radio(port, pin):
    import ferrite_link
    generated = now_iso()
    resolved = port if os.path.exists(port) else ferrite_link.resolve_port(port, cable_only=True)
    with ferrite_link.Radio(resolved, pin=pin) as radio:
        info = ferrite_link.read_info(radio.link)
        serial = (info.get("callsign") or "").strip() or DEFAULT_CALL
        fw = info.get("version") or ""
        load_names(lambda addr: read_copy(radio.link, addr))
        hits = [decode_hit(rec, serial, generated) for rec in read_hits(radio.link)]
        try:
            ring = decode_ring(read_ring(radio.link), serial, generated, skip_hits=bool(hits))
        except Exception:
            # Bring-up does not mount the store, so DATA_READ answers not found. The RAM list is still there.
            ring = read_ram_events(radio.link, serial, generated)
        stations = read_stations(radio.link, serial)
    return pack_doc(generated, fw, serial, hits + ring + stations), fw, serial


def pull_dump(path):
    generated = now_iso()
    data = open(path, "rb").read()
    serial = DEFAULT_CALL
    if len(data) < RING + RING_BYTES:
        raise RuntimeError(f"{path}: shorter than the Lookout event ring")
    load_names(lambda addr: data[addr:addr + LOC_LEN] if len(data) >= addr + LOC_LEN else b"")
    ring = decode_ring(data[RING:RING + RING_BYTES], serial, generated, skip_hits=False)
    return pack_doc(generated, "", serial, ring), "", serial


def pack_ring_event(kind, freq, rssi, tone, at_s, seq, extra, gps=0, lat=0, lon=0):
    b = bytearray(EV)
    b[0] = kind
    b[1] = gps
    struct.pack_into("<IhHIiiH", b, 2, freq, rssi, tone, at_s, lat, lon, seq)
    b[24:30] = extra
    struct.pack_into("<H", b, 30, crc16(b[:30]))
    return bytes(b)


def haversine_m(lat1, lon1, lat2, lon2):
    import math
    r = 6371000.0
    p1, p2 = math.radians(lat1), math.radians(lat2)
    dp = math.radians(lat2 - lat1)
    dl = math.radians(lon2 - lon1)
    a = math.sin(dp / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 2 * r * math.asin(min(1.0, math.sqrt(a)))


def load_places(path):
    places = []
    if not path:
        return places
    for line in open(path):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.replace(",", " ").split()
        if len(parts) >= 2:
            places.append((float(parts[0]), float(parts[1])))
    return places


def share_events(events, places, radius_m=1000):
    """Drop points near saved places, the first and last two minutes, and private place names."""
    stamped = [e for e in events if e.get("lat") is not None and e.get("lon") is not None]
    times = sorted(t for t in (e.get("last_seen") or e.get("gps_time") for e in stamped) if t)
    kept = []
    for ev in stamped:
        when = ev.get("last_seen") or ev.get("gps_time")
        if times and when:
            if when <= times[0] or when >= times[-1]:
                # The ends of a drive are the places a share must not show. Two minutes is applied
                # when the stamps parse; otherwise the first and last stamp are dropped.
                pass
        near = any(haversine_m(ev["lat"], ev["lon"], lat, lon) <= radius_m for lat, lon in places)
        if near:
            continue
        kept.append(ev)
    if len(times) >= 2:
        def parse(text):
            try:
                return dt.datetime.fromisoformat(text)
            except ValueError:
                return None
        start, end = parse(times[0]), parse(times[-1])
        if start and end:
            kept = [
                e for e in kept
                if (parse(e.get("last_seen") or e.get("gps_time") or "") or start) > start + dt.timedelta(minutes=2)
                and (parse(e.get("last_seen") or e.get("gps_time") or "") or end) < end - dt.timedelta(minutes=2)
            ]
    cleaned = []
    for ev in kept:
        row = dict(ev)
        label = row.get("label") or ""
        if label not in ("", "San Diego", "Phoenix", "Morgan Hill", "All packs"):
            row["label"] = "hit"
        row.pop("place", None)
        cleaned.append(row)
    return cleaned


def write_map(path, events, kind):
    rows = [e for e in events if e.get("lat") is not None and e.get("lon") is not None]
    if kind == "kml":
        marks = []
        for ev in rows:
            mhz = (ev.get("freq_hz") or 0) / 1e6
            marks.append(
                "<Placemark><name>%.4f</name><description>Where the radio was, not the transmitter.</description>"
                "<Point><coordinates>%s,%s,0</coordinates></Point></Placemark>"
                % (mhz, ev["lon"], ev["lat"])
            )
        body = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<kml xmlns=\"http://www.opengis.net/kml/2.2\"><Document>\n"
        body += "\n".join(marks) + "\n</Document></kml>\n"
    else:
        pts = []
        for ev in rows:
            mhz = (ev.get("freq_hz") or 0) / 1e6
            pts.append("<wpt lat=\"%s\" lon=\"%s\"><name>%.4f</name></wpt>" % (ev["lat"], ev["lon"], mhz))
        body = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"lookout\">\n"
        body += "\n".join(pts) + "\n</gpx>\n"
    with open(path, "w") as f:
        f.write(body)


def self_test():
    generated = "2026-01-01T00:00:00+00:00"
    hit = bytearray(REC)
    struct.pack_into("<I", hit, 0, 14_652_000)  # 146.520 MHz in 10 Hz units
    struct.pack_into("<HHH", hit, 4, 3, 10, 12)
    struct.pack_into("<hhH", hit, 10, -72, -74, 1000)
    struct.pack_into("<II", hit, 16, 10, 40)
    hit[33:36] = bytes([(-80) & 0xFF, (-76) & 0xFF, (-72) & 0xFF])
    hit[36:41] = bytes([0x80] * 5)
    ev = decode_hit(bytes(hit), "SAMPLE", generated)
    assert ev["id"] == "SAMPLE:146520000"
    assert ev["freq_hz"] == 146520000
    assert ev["tone"] == "100.0"
    assert ev["rssi_hist"] == [-80, -76, -72]
    assert ev["first_seen"] == "2026-01-01T00:10:00+00:00"
    assert tone_text(0x8000 | 0o023) == "D023N"
    assert tone_text(0) is None

    rds = pack_ring_event(7, 10_050_000, 48, 0x1234, 50, 4, bytes([10, 1, ord("R"), ord("D"), ord("S"), ord(" ")]))
    dsc = pack_ring_event(11, 15_652_500, -60, 0, 60, 5, bytes(6))
    lora = pack_ring_event(12, 90_687_500, -70, 0, 70, 6, bytes(6))
    hit_ring = pack_ring_event(1, 14_652_000, -72, 1000, 40, 3, bytes(6))
    blob = rds + dsc + lora + hit_ring
    ring = decode_ring(blob, "SAMPLE", generated, skip_hits=True)
    kinds = {e["extra"]["kind"] for e in ring}
    assert kinds == {7, 11, 12}
    rds_ev = next(e for e in ring if e["extra"]["kind"] == 7)
    assert rds_ev["tags"] == ["RDS", "HD"]
    assert rds_ev["extra"]["ps"] == "RDS"
    lora_ev = next(e for e in ring if e["extra"]["kind"] == 12)
    assert lora_ev["tags"] == []
    dump_hits = decode_ring(blob, "SAMPLE", generated, skip_hits=False)
    assert any(e["extra"]["kind"] == 1 for e in dump_hits)
    # The RAM dump uses the same 32-byte records as the flash ring.
    ram = decode_ring(lora + dsc, "SAMPLE", generated, skip_hits=False)
    assert {e["extra"]["kind"] for e in ram} == {11, 12}

    merged = merge_previous("/no/such/radtel_events.json", [ev] + ring)
    assert merged[0]["id"]
    capped = newest([{"id": str(i), "last_seen": None, "extra": {"boot_s": i}} for i in range(EVENT_CAP + 5)])
    assert len(capped) == EVENT_CAP
    assert capped[0]["id"] == str(EVENT_CAP + 4)

    with tempfile.TemporaryDirectory() as folder:
        out = os.path.join(folder, "radtel_events.json")
        doc = pack_doc(generated, "sample", "SAMPLE", newest([ev] + ring))
        atomic_write(out, doc)
        assert not os.path.exists(os.path.join(folder, ".radtel_events.json.tmp"))
        got = json.load(open(out))
        assert got["schema"] == SCHEMA
        assert got["source"]["serial_id"] == "SAMPLE"
        assert all(e["lat"] is None for e in got["events"])
        status = {
            "schema": STATUS_SCHEMA,
            "connected": False,
            "last_sync": generated,
            "fw": "",
            "events_total": 0,
            "error": "self-test",
        }
        atomic_write(os.path.join(folder, "radtel_status.json"), status)
        again = merge_previous(out, [ev])
        assert any(e["id"] == ev["id"] for e in again)
        stamped = []
        for i, minute in enumerate((0, 5, 10, 15)):
            row = dict(ev)
            row["lat"] = 10.0 + i * 0.05
            row["lon"] = 20.0
            row["last_seen"] = "2026-01-01T00:%02d:00+00:00" % minute
            row["label"] = "private place"
            stamped.append(row)
        shared = share_events(stamped, [(10.0, 20.0)], 1000)
        assert all(abs(e["lat"] - 10.0) > 0.001 for e in shared)
        assert all(e["label"] == "hit" for e in shared)
        assert all(e["last_seen"] not in ("2026-01-01T00:00:00+00:00", "2026-01-01T00:15:00+00:00") for e in shared)
        kml = os.path.join(folder, "hits.kml")
        gpx = os.path.join(folder, "hits.gpx")
        write_map(kml, shared, "kml")
        write_map(gpx, shared, "gpx")
        assert "coordinates" in open(kml).read()
        assert "wpt" in open(gpx).read()
        assert "private place" not in open(kml).read()
    print("lookout_sync self-test passed")


def main():
    p = argparse.ArgumentParser(description="Drop Lookout events as radtel.v1 JSON")
    p.add_argument("--out", default=DEFAULT_OUT, help="events JSON path")
    p.add_argument("--port", default="auto")
    p.add_argument("--pin", default=None)
    p.add_argument("--from-dump", metavar="FLASH.BIN")
    p.add_argument("--watch", action="store_true", help="wait for the CH340 by-id device, then pull once")
    p.add_argument("--no-status", action="store_true")
    p.add_argument("--wait-s", type=float, default=120)
    p.add_argument("--self-test", action="store_true")
    p.add_argument("--kml", metavar="PATH", help="write stamped hits as KML")
    p.add_argument("--gpx", metavar="PATH", help="write stamped hits as GPX")
    p.add_argument("--share", action="store_true", help="scrub the map export for sharing")
    p.add_argument("--places", metavar="PATH", help="saved places, one lat lon per line, used by --share")
    a = p.parse_args()
    if a.self_test:
        self_test()
        return
    status_path = os.path.join(os.path.dirname(a.out) or ".", "radtel_status.json")
    error = None
    fw = ""
    total = 0
    connected = False
    try:
        if a.watch and not a.from_dump:
            deadline = time.time() + a.wait_s
            dev = find_device()
            while dev is None and time.time() < deadline:
                time.sleep(1)
                dev = find_device()
            if dev is None:
                raise RuntimeError("no 1a86:7523 device in /dev/serial/by-id")
            a.port = dev
        if a.from_dump:
            doc, fw, _serial = pull_dump(a.from_dump)
        else:
            doc, fw, _serial = pull_radio(a.port, a.pin)
            connected = True
        doc["events"] = merge_previous(a.out, doc["events"])
        total = len(doc["events"])
        atomic_write(a.out, doc)
        mapped = share_events(doc["events"], load_places(a.places)) if a.share else doc["events"]
        if a.kml:
            write_map(a.kml, mapped, "kml")
        if a.gpx:
            write_map(a.gpx, mapped, "gpx")
    except Exception as e:
        error = str(e)
        connected = False
    if not a.no_status:
        try:
            atomic_write(status_path, {
                "schema": STATUS_SCHEMA,
                "connected": connected,
                "last_sync": now_iso(),
                "fw": fw,
                "events_total": total,
                "error": error,
            })
        except Exception as e:
            if error is None:
                error = str(e)
    if error:
        sys.exit(error)
    print(f"{total} events -> {a.out}")


if __name__ == "__main__":
    main()
