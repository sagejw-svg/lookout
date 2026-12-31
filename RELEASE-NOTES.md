# Lookout v10.2.1 (unofficial)

Lookout is unofficial firmware for the Radtel RT-950 Pro. It is built from Ferrite tag `v0.9.21`, commit `d6213b5b5acc4bc84922a23763e9f317968afa73`. It is not a Ferrite release, and the Ferrite project does not support it.

Lookout is an unofficial fork of Ferrite, the free firmware for the Radtel RT-950 Pro by Alex Harvey (VA7IF). Huge thanks to Alex for writing Ferrite and publishing its source.

Lookout is experimental and can have bugs. Do not use it for public safety, aviation, or emergency use.

v10.2 was flashed on the author's radio and passed the smoke checks: it boots, the Home zones switch, and menus open and exit. v10.2.1 has not been run on a radio. Flash the bring-up image first. Keep two matching full-chip backups before flashing anything.

## Images

Public commit `13a7b3c`. Default callsign `NOCALL`. The only local place name in this public tree is Bradley, CA.

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `lookout-bringup-v10.2.1.ffw` | 969247 | `aa31af133fbc2a783b2357323664003f3fa14ab843b2209b3addde6934272262` |
| `lookout-tx-v10.2.1.ffw` | 1023948 | `e8802ca1c83aa609367974ca0baa4724859c8ad12e2599815fae44366d233944` |
| `lookout-bringup-v10.2.1.btf` | 968704 | `f3e0d7de89208f22679d407c99a446ee7b20cf27df0424f906224096d4a393b4` |
| `lookout-tx-v10.2.1.btf` | 921600 | `412c78b6af91e6cb80ffe9872dbfd58cd22a5b1ea255e71ade9b29bfa71f8d02` |

Bring-up images write no SPI flash and have no transmit code. The bring-up `.ffw` contains the MCU image only. TX images stay locked to US amateur bands.

MCU images: TX 919972 bytes, 50780 bytes free of 970752. Bring-up 967136 bytes, 3616 bytes free of 970752.

## What v10.2.1 adds

Calling is a built-in Home zone. On Home, Left and Right reach it after a zone named Phoenix, or after the last stored zone when no zone has that name. The zone is not written into saved memories. The four data channels in it stay receive only.

In v10.2, Calling was a Lookout tools list, not a Home zone. From Home on that build: short BACK, key 0, key 0, DOWN ten times, OK.

## What v10.2 adds

- Bluetooth refuses remote PTT except the unkey.
- The unattended summary scrolls heard stations, and OK tunes the selected station.
- ACARS labels show a plain-English meaning.
- Geiger keys 2-6 jump to fox-hunt frequencies.
- Scan hit key 6 skips until the next scan. Key 7 skips for good.
- Slot C chooses APRS 144.390 or the POCSAG pager.
- Erase asks, then clears Lookout logs, labels, and skips.
- The Railroad profile is receive-only.
- Antenna A/B, quiet-simplex finder, and reverse check.

Site: https://sagejw-svg.github.io/lookout/
