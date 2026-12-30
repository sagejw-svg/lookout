#!/usr/bin/env python3
"""Full SPI-flash backup of the RT-950 Pro, and a check of that backup. No Ferrite Console required.

    python3 tools/flashdump.py PORT flash.bin
    python3 tools/flashdump.py --verify flash.bin
    python3 tools/flashdump.py --verify flash.bin PORT

PORT is the programming cable, `auto`, or a radio name in radios.toml.

The reader image is read-only. This tool flashes `dist/lookout-reader.btf` (build it with
`tools/mkbtf.sh reader` if that file is missing), reads the whole SPI chip with the reader's `fdump`,
and records stock's marker word beside the backup as `marker.bin`.

The radio is left running the reader. Flash Lookout or the stock firmware afterwards. Keep the backup:
`tools/flash.py` refuses a Lookout image without one.

`--verify` checks the file size, that calibration at 0xF000 is not blank, and that no pending update
sits at 0x300000. With a port as well, it asks a running reader for the chip CRC and compares it.
"""
import argparse
import os
import struct
import sys
import time
import zlib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import btf  # noqa: E402
import ferrite_link  # noqa: E402
import flash  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
READER = os.path.join(ROOT, "dist", "lookout-reader.btf")
READER_BUILT = os.path.join(ROOT, "target", "ferrite-reader.btf")
HDR, BLOCK = 10, 4096
ACK, NAK, CAN = 0x06, 0x15, 0x18
SYNC, SYNC_OK = b"FDS1", b"FDOK"


def reader_image():
    for path in (READER, READER_BUILT):
        if os.path.exists(path):
            return path
    sys.exit("no reader image: run tools/mkbtf.sh reader, which writes target/ferrite-reader.btf")


def flash_reader(port, image, wait):
    data = open(image, "rb").read()
    img = btf.unpack(data)[0] if image.upper().endswith(".BTF") else data
    if b"fdump <addr> <len>" not in img:
        sys.exit(f"{image}: not the read-only reader image")
    packed = data if image.upper().endswith(".BTF") else btf.pack(img)
    blocks = [packed[i:i + 1024].ljust(1024, b"\x00") for i in range(0, len(packed), 1024)]
    import serial
    with serial.Serial(port, 115200, timeout=0.01) as ser:
        if not flash.enter_bootloader(ser, wait):
            sys.exit("no answer from the bootloader")
        steps = [(flash.CMD_HELLO, 0, b""), (flash.CMD_MODEL, 0, packed[btf.MODEL_OFF:btf.MODEL_OFF + 32]),
                 (flash.CMD_COUNT, 0, struct.pack(">H", max(len(blocks) - 1, 1)))]
        for cmd, seq, payload in steps:
            r = flash.command(ser, cmd, seq, payload)
            if r != flash.ACK:
                sys.exit(f"reader flash command {cmd:02X} failed")
        for seq, blk in enumerate(blocks):
            r = flash.command(ser, flash.CMD_DATA, seq, blk, timeout=3.0)
            if r != flash.ACK:
                sys.exit(f"reader flash stopped at block {seq}")
        flash.command(ser, flash.CMD_END)
    print(f"reader started from {image}")
    time.sleep(1.5)


def open_console(port):
    import serial
    ser = serial.Serial(port, 115200, timeout=0.2)
    ser.reset_input_buffer()
    ser.write(b"\r\n")
    time.sleep(0.3)
    ser.reset_input_buffer()
    return ser


def command_line(ser, line, timeout=3.0):
    ser.reset_input_buffer()
    ser.write(line.encode() + b"\r")
    end = time.monotonic() + timeout
    buf = b""
    while time.monotonic() < end:
        buf += ser.read(256)
        if b"> " in buf and line.encode() in buf:
            return buf.decode("ascii", "replace")
    return buf.decode("ascii", "replace")


def chip_kb(text):
    # `flash id EF4016 (Winbond, 4096 KB) ...`
    for part in text.replace(",", " ").split():
        if part.isdigit() and int(part) in (2048, 4096, 8192):
            return int(part)
    return None


def read_frame(ser, timeout=3.0):
    end = time.monotonic() + timeout
    buf = b""
    while time.monotonic() < end:
        buf += ser.read(BLOCK + 32)
        i = buf.find(b"FD")
        if i < 0:
            buf = buf[-1:]
            continue
        buf = buf[i:]
        if len(buf) < HDR:
            continue
        n = struct.unpack_from("<H", buf, 8)[0]
        need = HDR + n + 4
        if len(buf) < need:
            continue
        frame = buf[:need]
        hdr, data, crc = frame[:HDR], frame[HDR:HDR + n], frame[HDR + n:]
        got = zlib.crc32(hdr + data) & 0xFFFFFFFF
        if struct.unpack("<I", crc)[0] != got:
            return None
        return hdr[2], struct.unpack_from("<I", hdr, 4)[0], data
    return None


def fdump(ser, length):
    baud = 500000
    reply = command_line(ser, f"fdump 0 {length} {baud}", timeout=4.0)
    if "ready" not in reply:
        sys.exit(f"reader refused the dump: {reply.strip() or 'no reply'}")
    ser.baudrate = baud
    time.sleep(0.05)
    ser.reset_input_buffer()
    end = time.monotonic() + 3
    synced = False
    while time.monotonic() < end:
        ser.write(SYNC)
        if SYNC_OK in ser.read(16):
            synced = True
            break
    if not synced:
        sys.exit("reader did not answer the dump sync")
    out = bytearray()
    while len(out) < length:
        frame = read_frame(ser)
        if frame is None:
            ser.write(bytes([NAK]))
            continue
        kind, addr, data = frame
        if kind == ord("E"):
            ser.write(bytes([ACK]))
            break
        if kind != ord("B") or addr != len(out):
            ser.write(bytes([NAK]))
            continue
        out += data
        ser.write(bytes([ACK]))
        if len(out) % (256 * 1024) == 0:
            print(f"\r{len(out) * 100 // length:3d}%", end="", flush=True)
    print()
    ser.baudrate = 115200
    time.sleep(0.6)
    if len(out) != length:
        sys.exit(f"dump stopped at {len(out)} of {length} bytes")
    return bytes(out)


def marker(ser):
    text = command_line(ser, "mdump 0x080F0000 16", timeout=3.0)
    hexes = []
    for line in text.splitlines():
        if ":" not in line or "*" not in line:
            continue
        body = line.split(":", 1)[1].split("*", 1)[0]
        hexes += [int(x, 16) for x in body.split() if len(x) == 2]
    if len(hexes) < 16:
        return None
    return bytes(hexes[:16])


def verify_file(path):
    errs, desc = flash.check_backup(path)
    if desc:
        print(desc)
    for e in errs:
        print(e)
    return not errs


def verify_radio(port, path):
    data = flash.read_backup(path)[0]
    ser = open_console(port)
    try:
        text = command_line(ser, "flashcrc", timeout=90.0)
    finally:
        ser.close()
    print(text.strip())
    want = zlib.crc32(data) & 0xFFFFFFFF
    if f"{want:08X}" not in text.upper() and f"{want:08x}" not in text:
        print(f"chip CRC does not match the backup (file crc32 {want:08X})")
        return False
    print("chip CRC matches the backup")
    return True


def backup(port, path, wait):
    image = reader_image()
    flash_reader(port, image, wait)
    ser = open_console(port)
    try:
        info = command_line(ser, "flash")
        print(info.strip())
        kb = chip_kb(info)
        if kb is None:
            sys.exit("reader did not report a 2, 4 or 8 MB chip")
        data = fdump(ser, kb * 1024)
        mark = marker(ser)
    finally:
        ser.close()
    open(path, "wb").write(data)
    if mark is not None:
        marker_path = os.path.join(os.path.dirname(os.path.abspath(path)), "marker.bin")
        open(marker_path, "wb").write(mark)
        print(f"marker {mark.hex()} -> {marker_path}")
    if not verify_file(path):
        sys.exit("backup failed its checks")
    print("radio is running the reader; flash Lookout or stock firmware next")


def main():
    p = argparse.ArgumentParser(description="Back up or verify the RT-950 Pro SPI flash")
    p.add_argument("port", nargs="?")
    p.add_argument("file", nargs="?")
    p.add_argument("--verify", metavar="FILE")
    p.add_argument("--wait", type=float, default=20)
    a = p.parse_args()
    if a.verify:
        ok = verify_file(a.verify)
        port = a.port or a.file
        if port:
            try:
                import serial  # noqa: F401
            except ImportError:
                sys.exit("needs pyserial: pip install pyserial")
            try:
                port = ferrite_link.resolve_port(port, cable_only=True)
            except ferrite_link.PortError as e:
                sys.exit(str(e))
            ok = verify_radio(port, a.verify) and ok
        sys.exit(0 if ok else 1)
    if not a.port or not a.file:
        p.error("flashdump.py PORT flash.bin, or --verify flash.bin [PORT]")
    try:
        import serial  # noqa: F401
    except ImportError:
        sys.exit("needs pyserial: pip install pyserial")
    try:
        port = ferrite_link.resolve_port(a.port, cable_only=True)
    except ferrite_link.PortError as e:
        sys.exit(str(e))
    backup(port, a.file, a.wait)


if __name__ == "__main__":
    main()
