# Lookout v7 (unofficial, untested on hardware)

Lookout is unofficial firmware for the Radtel RT-950 Pro. It is built from Ferrite tag `v0.9.20`, commit `a6859551e48272c637498dae2465b8a7daee040f`. It is not a Ferrite release, and the Ferrite project does not support it.

These images have not been run on a radio. Flash the bring-up image first. Keep two matching full-chip backups before flashing anything.

## Images

| File | Bytes | SHA-256 |
| --- | ---: | --- |
| `lookout-bringup-v7.ffw` | 968224 | `c21c5d5b0193bf3b75029bc3c989db3445623968e21beb694f1eec5166a2bb88` |
| `lookout-tx-v7.ffw` | 985070 | `6ecd664c2ffa8d2340fc8f0f6c5a3c9c6e5f780170e63c074eab73a27c280229` |

The only local place name in this public tree is Bradley, CA.

Bring-up images write no SPI flash and have no transmit code. The bring-up `.ffw` contains the MCU image only. TX images stay locked to US amateur bands.

## What v7 adds

- Rebase onto Ferrite v0.9.20. Channel scans use dual scan. The activity scan stays a range sweep. The boot line reads `Ferrite 0.9.20`.
- Live page is a virtual RT-950 Pro. The screen comes from the WebAssembly simulator. The page never sends PTT.
- Unattended watch: Tools, key 8, Unattended. Receive-only rotation, dark screen, long BACK summary. Start on power-up is off.
- Jump to the strongest peak on the band view.
- Scan WX defaults off.
- Listen on hit defaults on.
- Continue, skip, and session skip on a hit.
- Birdie search shows progress, time left, and keeps the last result.
- Close Call auto-saves hits, holds 5 seconds, and can ignore a frequency.
- Lookout screens label the three keys under the display: MENU/OK, UP, and BACK.

## Install order

1. Install official Ferrite and keep two matching backups.
2. Flash the bring-up image and allow an unsigned file.
3. Flash the TX image only after the bring-up checks pass.

Licensed under the PolyForm Noncommercial License 1.0.0. Free for personal and noncommercial use; commercial use requires a separate license from the copyright holder.

Required Notice: Copyright 2026 Alex Harvey (https://ferritefw.dev)
