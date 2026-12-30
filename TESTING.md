# Day-one checks

Do these in order on the first day with a real RT-950 Pro. Stop at the first failure. Keep the whole-chip backup and the stock firmware file until every step passes.

Lookout has not been run on a radio yet. These steps are the hardware check.

## 1. Flash the bring-up image

Flash `dist/lookout-bringup.ffw` first. That image does not write SPI flash and has no transmit code.

Pass: the radio boots, the screen comes up, and receive works on a known channel.

Fail: do not flash the full image. Restore stock if the radio will not boot.

## 2. Bluetooth bench check

The BT513 is a serial pipe. Do not look for a Bluetooth scan. The bring-up image is the bench build, and the full image leaves the `bt` command out. With the bring-up image still running and the cable terminal open:

```text
bt AT+HELP
bt AT+VERS?
```

Capture both replies in the day-one notes.

Pass: both commands answer. Keep the replies with the backups.

Fail: no reply means the cable terminal or the module path needs a look before the full image goes on. Do not treat a missing reply as a reason to flash again.

## 3. Two full-chip backups

With the bring-up image running, take two Console full-chip backups, `backup-a.bin` and `backup-b.bin`.

```sh
sha256sum backup-a.bin backup-b.bin
```

Pass: both files are the same size (2, 4, or 8 MB), neither is empty, and the two SHA-256 values match. Keep a third copy on another disk. The stock `.BTF` stays beside them.

Fail: do not flash the full image. Take the backups again. If the two hashes differ, the read is not stable.

## 4. Verify the backup

```sh
python3 tools/flashdump.py --verify backup-a.bin
```

Pass: the tool accepts the size, finds calibration at `0xF000` that is not blank, and finds no pending update at `0x300000`.

Fail: do not flash. A blank calibration window means this file is not a usable restore image.

## 5. Flash Lookout

Flash `dist/lookout-tx.ffw` as the README describes, with `backup-a.bin` from step 3.

Pass: the radio boots to the Lookout home screen, the battery reading settles, and PTT on 146.520 keys only after the usual checks. About shows the unofficial build.

Fail: if the radio does not boot, use the stock bootloader and restore stock (below). Do not flash a second time until the backup still verifies.

Restore: README section **Restore stock firmware and calibration**.

Safe boot, if the scanner or the log misbehaves: power off, hold EXIT, and power on while EXIT is still held. The radio boots with the scanner and log writes off. Power on again without EXIT to leave safe boot. MENU held at power-on is still the settings reset, not safe boot.

## 6. Self-test

MENU 0 4 9 2, **Self-test**, then OK.

The screen checks both BK4829 chips, the SI4732, an RSSI read on 146.520, 446.000, 162.400, 121.500, 156.800 and 906.875, a write and read of the log sector, a power-cycle token, battery voltage, and GPS. The 906.875 reading only says the chip returned a level in range. It does not prove the analog front end hears 900 MHz well. Set GPS to Auto or On (MENU 0 6 1) and give the module a view of the sky, or at least power, before the GPS item.

Pass, first run: each chip, the SI4732, RSSI, the log sector, the battery, and GPS show `PASS`. **Power cycle** shows `WAIT`. Battery voltage is between 6000 and 9000 mV. GPS passes when the ATGM336H sends NMEA, reports a satellite, or has a fix.

Then power the radio off and on, open Self-test again, and press OK.

Pass, second run: **Power cycle** shows `PASS`. That means the token written on the first run was still in flash after the power-off.

Fail:

- A chip or the SI4732 fails: stop. Do not scan. Restore stock if the radio will not receive on a known channel.
- RSSI fails: confirm the antenna is attached and the radio is not in Low Power Mode, then run the test again. A reading outside -140 to -20 dBm is a fail.
- Log sector fails: do not rely on the log. The rest of the radio can still be used. Restore stock if you need the previous firmware.
- Power cycle stays `WAIT` or shows `FAIL` after a real power-off: the prefs sector did not survive. Do not rely on the ignore list or saved self-test.
- Battery fails: charge the radio and run the test again. A reading outside 6000 to 9000 mV is a fail.
- GPS fails: set MENU 0 6 1 to Auto or On, open MENU 0 4 9 7, and see whether NMEA sentences arrive. No sentences means the module is off, unpowered, or not talking on USART3. A sentence with no fix can still pass the self-test. A missing fix outdoors is a separate check, below.

The last result is saved with the scanner prefs. Export it with the log tools in the cable-export step. Run this self-test on the full image. The bring-up image refuses flash writes, so the log-sector item fails there.

Restore: only if the radio cannot receive or transmit on the amateur bands. Otherwise leave Lookout installed and note the failed item.

## 7. Birdie search

MENU 0 4 9 3, **Birdie search**.

Disconnect the antenna, or fit a dummy load, before you start. The radio cannot notch a birdie or offset-tune away from one. The BK4829 path used here has wide and narrow bandwidth only. An accepted birdie is skipped by the scanner and is never marked `NEW`.

Pass: the prompt says to disconnect the antenna or fit a dummy load. OK starts two sweeps. Steady signals are listed with frequency and strength. OK on a row adds it to the ignore list tagged `birdie`. The scan screen marks that frequency `birdie`, and the band bar for that band turns amber. Key 3 on the birdie list clears birdie tags. Running the search again is MENU 0 4 9 3.

Fail: if the search never finishes, leave the screen with BACK and use safe boot if the radio stays stuck. If a listed frequency is a real station, the antenna was still connected. Clear the birdie list, disconnect the antenna, and search again.

Put the antenna back on before the on-air checks.

Restore: not required for a failed search. Clear the birdie list if a real frequency was accepted by mistake.

## 8. GPS and Close Call

MENU 0 4 9 7. Outdoors, wait for a fix.

Pass: the GPS page shows 2D or 3D, satellites used, HDOP, latitude, longitude, and UTC. Key 5 shows the map, the satellite SNR bars, and raw NMEA. The map is north-up and shows the current position. MENU 0 4 9 8 starts Close Call. A strong local carrier at or above the threshold locks and is logged as CLOSE CALL. PTT is refused.

Fail: no NMEA on the NMEA page means the GPS path is not working. A Close Call that never locks on a handheld keyed a few feet away, with the threshold at -60 dBm, means the sweep or the threshold needs another look. A distant repeater can also lock. That is expected: this is an RSSI threshold, not a near-field detector.

Close Call uses the frequency counter. 6 m uses the fast pass, because the counter starts at 64 MHz.

## 9. Bluetooth after the full image

Set the radio PIN (MENU 0 9 3) before Bluetooth is left on. Keep Bluetooth off except while syncing (MENU 0 9 2). The module advertises whenever it is powered. The full image does not include the bench `bt` command; that check is step 2.

## 10. On-air checks

Use the antenna. Transmit only on amateur frequencies, into a dummy load when you can.

### NOAA receive

Tune a NOAA weather frequency for the place you are in. For the **Bradley, CA** pack, centered on Bradley, CA, that is 162.550, and also 162.450 and 162.525 where those transmitters reach.

Pass: the speaker opens on the weather broadcast, or the activity scan stops on that frequency and labels it.

Fail: try the other NOAA frequency for the area. If none open the squelch, the receive path or the antenna is the problem. Do not treat a silent channel as a firmware pass.

### Local 2 m repeater

Pick a local 2 m repeater whose output frequency and tone you already know. Listen on the output. If you transmit, use the repeater offset and tone, on low power, and identify.

Pass: the repeater comes back, and a tone search on the scanner reports the tone you expected.

Fail: confirm offset, tone, and that the radio is on the output frequency. If a known-good radio hears the repeater and this one does not, stop and restore stock.

### DTMF

On a frequency you are allowed to monitor, or from a second radio you control, send a short DTMF string while DTMF decode is on (MENU 0 4 3).

Pass: the scanner hit shows those digits.

Fail: confirm DTMF decode is on and the signal is strong enough to open the squelch. A miss on a weak signal is not by itself a reason to restore stock.

### Airband

Listen on a local airband frequency in AM. With the **Bradley, CA** pack, centered on Bradley, CA, PRB CTAF is 123.000 and PRB ASOS is 120.125. KIC CTAF is 122.900.

Pass: the radio receives AM on that frequency. The activity scan can stop there and label it. PTT is refused.

Fail: if FM is selected, switch to AM. If AM receive is silent on a frequency another airband radio hears, note it and do not rely on airband scan.

### Log across a power-off

Let the activity scan log at least one hit. Wait until the log has been saved, or power off normally so the radio writes the log. Power on again and open the hit log.

Pass: the hit is still there. Each hit is appended when it is logged.

Fail: if the log is empty after a normal power-off, do not rely on it. A refused flash write, as on the bring-up image, keeps the hit only until power-off.

### Cable export

With Lookout running:

```sh
python3 tools/lookout_log.py lookout-log --port auto
```

Pass: `lookout-log.csv`, `lookout-log.json`, `lookout-log.kml` and `lookout-log.gpx` are written. The JSON includes the hit rows, the last self-test, the ignore list, and, when a hit was logged with a fix, latitude and longitude. Open the CSV in `tools/lookout_view.html` and confirm stamped hits appear on the map sketch.

### v5 tools

From the activity scan, key 8. Walk each tool. PTT must still say receive only.

- RDS survey: OK or key 1 starts it. A local FM station should show a name when the SI4732 has RDS. The HD flag is a hint only.
- Triangulation: OK starts logging RSSI with the GPS fix. The estimate needs a fix and more than one reading.
- Yagi bearing: Left/Right sets the heading. OK sweeps for the peak.
- DSC watch: the screen says activity only and never transmit marine. A carrier on 156.525 should alert.
- Repeater save: after a repeater hit, OK saves a memory. No tone shows `no tone heard`.
- Overnight: OK blanks the screen. A key shows the morning summary.
- LoRa watch: the screen says the analog path is untested. If the self-test RSSI at 906.875 fails, do not rely on this watch.

Console drop, optional, receive only:

```sh
python3 tools/lookout_sync.py --self-test
python3 tools/lookout_sync.py --port auto --out /tmp/radtel_events.json
```

Pass: the self-test prints `lookout_sync self-test passed`. The live pull writes `/tmp/radtel_events.json` with `"schema": "radtel.v1"` and `source.serial_id` set to the radio callsign, and `/tmp/radtel_status.json` with `"schema": "radtel_status.v1"`. The default callsign is `NOCALL`, and APRS uses SSID 7. The client sends no transmit command and no flash write. A whole-chip dump can be decoded with `--from-dump`.

Fail: check the cable port and that the radio is running Lookout, not the reader. If the serial device cannot be opened, the one-time root command is `sudo usermod -aG dialout "$USER"`, then log out and back in. Do not install a root udev rule for this pull.

## Restore stock

Use `backup-a.bin` from step 3 and the stock `.BTF`. Do not restore a backup from a different radio.

Console: Back to stock, then choose the backup and the stock `.BTF`.

Cable:

```sh
python3 tools/flash.py PORT stock.BTF --backup backup.bin
```

Pass: the radio boots the stock firmware, and a known repeater still transmits.

If the radio is not running a Ferrite-based image, use the restorer path in the README.
