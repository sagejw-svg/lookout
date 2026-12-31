# Day-one checks

Do these in order on the first day with a real RT-950 Pro. Stop at the first failure. Keep the whole-chip backup and the stock firmware file until every step passes.

v7 was flashed on the radio and mostly passed. v8 was checked on the radio. v9 was flashed and passed the smoke checks. The v10 radio build was flashed and booted. These steps are the hardware check for this build. v10.2 passed the smoke checks. v10.2.1 has not been run on a radio.

## 1. Flash the bring-up image

Flash `dist/lookout-bringup.ffw` first. That image does not write SPI flash and has no transmit code. The bring-up `.ffw` holds the MCU image only. Console skips the SPI parts step when the file has no `spi/` parts. A bring-up build never mounts the store, so a parts write would answer `not found` after the firmware itself had updated. The same packaging is used for the public bring-up build (`tools/mkbtf.sh bringup public`). The TX `.ffw` still includes its SPI parts. `python3 tools/ffw.py check dist/lookout-bringup.ffw --dev-unsigned` must pass.

Pass: Console finishes the update, the radio boots, the screen comes up, and receive works on a known channel.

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

Pass: the prompt says `1 Remove antenna / dummy load, OK to start` and gives the time for both sweeps, under five minutes. OK starts the sweeps. The sweep screen shows `Sweep 1 of 2` and then `Sweep 2 of 2`, the percent, the current MHz, and an ETA. BACK during a sweep asks `Stop search? OK=stop BACK=keep going`. BACK keeps the sweep going. OK stops it and leaves the last finished list. When both sweeps finish, the screen says `Done: N birdies found`. With nothing found it says `No birdies found — nothing to add`. OK adds the selected row, key 7 adds every row, and BACK is done. Leaving and opening Birdie search again shows the last finished list. On the bring-up build the screen says `Not saved: bringup build`. Link `ui` shows `birdie` with the page, sweep, percent, frequency, ETA, and found frequencies. The scan screen marks an accepted frequency `birdie`, and the band bar for that band turns amber. Key 3 on the birdie list clears birdie tags.

Fail: if both sweeps are still running after five minutes, stop with BACK then OK. If a listed frequency is a real station, the antenna was still connected. Clear the birdie list, disconnect the antenna, and search again.

Put the antenna back on before the on-air checks.

Restore: not required for a failed search. Clear the birdie list if a real frequency was accepted by mistake.

## 8. GPS and Close Call

MENU 0 4 9 7. Outdoors, wait for a fix.

Pass: the GPS page shows 2D or 3D, satellites in view and used, HDOP, latitude, longitude, altitude, and UTC. Used is not above in view. Altitude matches the GGA metres above mean sea level. Key 5 shows the map, the satellite SNR bars, and raw NMEA. The map is north-up, with a north mark, a heading arrow, a scale label, and the position. Left and Right zoom. A long NMEA sentence wraps instead of ending in dots. MENU 0 4 9 8 starts Close Call. Key 8 on the GPS page, and Close Call on the tools list, open the same screen. BACK returns to GPS or the tools list. A strong local carrier at or above the threshold locks and is logged as CLOSE CALL. The hit is saved in the Close Call list, which holds 64 hits and drops the oldest when full. The radio listens, then continues after the hold, 5 seconds unless Close Call settings change it. BACK continues immediately. The top-left key saves the hit as a channel. UP ignores the frequency. On the bring-up build the screen says `Not saved: bringup build`. Link `ui` shows the `close` line. PTT is refused. Every screen puts OK or MENU over the left key, UP or the move arrows over the center key, and BACK over the right key. Extra hints sit on the line above. MENU, then a setting such as Battery Save, shows help under the list for the highlighted choice.

Close Call starts a 6 m look, which moves the band relay. A watched slot on the other side of the relay is marked off, and the Status page says `Off: HF needs the relay`. The `Watch off` / `HF needs the relay` toast is the normal notice when the relay cancels watch. Close Call does not show that toast, because the relay move is the 6 m look and the toast covers the Close Call screen. The same toast still appears on the home screen.

Fail: no NMEA on the NMEA page means the GPS path is not working. A Close Call that never locks on a handheld keyed a few feet away, with the threshold at -60 dBm, means the sweep or the threshold needs another look. A distant repeater can also lock. That is expected: this is an RSSI threshold, not a near-field detector.

Close Call uses the frequency counter. 6 m uses the fast pass, because the counter starts at 64 MHz.

## 8a. Locations

MENU 0 4 9, key 6, then key 7. The list shows the built-in presets marked `*`, any user locations, and Add location. OK on a preset copies it. The copy can be renamed, given a center and a radius, and given labels. Key 3 deletes a user location. A preset itself does not change.

Key 8 on scan settings opens the picker: Manual off, Auto nearest, All, then each preset and user location. Auto uses a location only while the GPS fix is inside its radius.

`tools/lookout_places.html` and the location editor on `tools/lookout_live.html` can write the same locations over the cable or Bluetooth. Bluetooth asks for the PIN. The write changes location data only. Export and import use a locations JSON file. A public build (`--features public`) lists San Diego, Phoenix and Morgan Hill only.

Pass: a copied preset keeps its labels, a rename survives a power cycle, and Auto at a preset center selects that preset. The bring-up image does not save locations. A hit row shows the location name that was active when it was logged. The radio keeps one location's labels in RAM and reads the others from flash. The bring-up nested stack has little spare, so the bench `draws` table keeps 12 screens.

## 8b. Live view and boot screen

Open `tools/lookout_live.html` in Chrome or Edge. Connect the cable, or pair Bluetooth and enter the PIN. The page shows the scan frequency, hits, and the active location. A keypad press moves the radio menu. There is no PTT button, and a PTT key code is refused.

Keep Bluetooth off except while syncing or viewing. The module advertises whenever it is powered.

Console 0.9.21 installs an unsigned `.ffw` under Advanced when Allow unsigned files is ticked. This tree is based on Ferrite 0.9.21, so the boot line and the image version read 0.9.21. Channel scans that span both bands can use Dual scan at MENU 0 1 6. The activity scanner still uses the range scan.

On boot, a Lookout image shows LOOKOUT, the build line, and the callsign. The radar sweep and waterfall move for 1.5 s. The backlight stays off until that first frame is fully painted, then stays steady. The screen must not blink or go blank between frames. The waterfall along the bottom must be a clean strip, not overlapping blocks. The owner card still replaces that screen when 0 7 3 3 selects it. A user boot picture still shows after the logo when 0 7 3 3 selects Picture. Hold EXIT through the boot screen: the scanner stays locked.

For a demo without a radio, run the simulator with `--term-tcp 7341` and `python3 tools/lookout_bridge.py`, then Connect simulator.

## 9. Bluetooth after the full image

Set the radio PIN (MENU 0 9 3) before Bluetooth is left on. Keep Bluetooth off except while syncing (MENU 0 9 2). The module advertises whenever it is powered. The full image does not include the bench `bt` command; that check is step 2.

## 10. On-air checks

Use the antenna. Transmit only on amateur frequencies, into a dummy load when you can.

### Listen on hit

Listen on hit starts On. MENU 0 4 9 1, key 6, move to Listen. Left or Right turns it Off. Hang is the row under it, 1 to 10 seconds, default 3. On an analog hit the scan stops and the speaker opens with the slot volume and squelch. It stays while the signal is there, then the hang, then the scan resumes. A LoRa, DSC, APRS, or birdie hit still pauses and stays quiet. The overnight dark screen stays quiet unless Tools > Unattended, Listen dark is On. Listen dark starts Off. A saved copy from before v10.1 is migrated once to Off. With it on, real hits play and FM broadcast does not. The unattended RDS survey keeps the SI4732 muted. While the scan is paused or listening on a hit, the top-left key or key 1 continues the scan. On a hit, UP, `#`, or Down skips that hit and resumes. Key 6 on a hit skips that frequency until the next scan restart or power cycle. Key 7 skips it for good. The hint bar shows `OK Cont`, `UP Skip`, and `BACK Exit`. The link `ui` line `sess n=` counts session skips.

### Soft keys

The three keys directly under the screen, left to right, are MENU (OK), UP, and BACK. On Lookout screens the bottom row labels those keys. Scan: Pause or Continue, Skip, Exit. Band view: Peak, Next, Back. Close Call hit: Save, Ignore, Cont. Number keys stay as shortcuts. Outside Lookout, UP and DOWN still tune.

The link `ui` line `listen on= hang= heard= sq= dark= made=` is the scan audio state. `heard=1` means the slot squelch is open during a listen. `spk=` on the status bar is the speaker-mic accessory, not the speaker. `audio made=` and the scan line `made=` count while the BK4829 AF output is open. On an analog listen hit that count rises above zero. A scan step mutes the BK4829 AF output until the receive tick opens it. On a listen hit the scanner retunes the hit and keeps the receivers awake so that tick can open the speaker.

### Scan WX

Scan WX starts Off. MENU 0 4 9 1, key 6, move to Scan WX, Left or Right turns it On. The same toggle is Tools > Unattended. With Scan WX Off, the Everything sweep does not stop on 162.400-162.550, the band bars have no NOAA row, and `*` on the band bars does not jump to a weather peak. Key those frequencies by hand: the radio still tunes them. Turn Scan WX On and the sweep visits the seven weather channels again. The setting is saved with the other scan prefs.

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

From home, wait one second, then short BACK. The Lookout launcher opens. Key 8 on the activity scan opens the same launcher. Walk each tool. PTT must still say receive only. BACK from a tool returns to the launcher. MENU 0 4 9 still opens the old Activity submenu.

- RDS survey: launcher key 4. With no station selected, OK or key 1 starts the survey. UP or DOWN selects a station, and OK then opens that station. Start it with the active slot on a ham channel such as 147.885, not only with a slot already on broadcast FM. The survey must keep walking through 89.1 and reach 108. The survey keeps the SI4732 on by itself. A local FM station should show a name when the SI4732 has RDS. The HD flag is a hint only. The link `ui` line `si4732` shows whether the chip is on and the frequency it is tuned to.
- Triangulation: OK starts logging RSSI with the GPS fix. The estimate needs a fix and more than one reading.
- Yagi bearing: Left/Right sets the heading. OK sweeps for the peak. The compass arrow follows the heading. Before a peak the line says `no peak yet` and a dim hollow tick sits on the heading. After a peak the amber tick marks the peak bearing.
- HF MW: MENU 0 3 3, then SIDE1 to MW, or type 530 and OK. On a US radio, and on a radio whose region is not set, the step shows 10 kHz. From 530 kHz, UP eight times reaches 610 kHz. RIGHT selects 9 kHz and the frequency snaps onto that grid. LEFT returns to 10 kHz and snaps back. Digits without a point are kHz: 610 then OK. A point makes MHz: 0, star, 610, OK is 0.610 MHz.
- DSC watch: the screen says activity only and never transmit marine. A carrier on 156.525 shows Activity heard. The soft-key bar stays visible.
- Repeater save: after a repeater hit, OK saves a memory. No tone shows `no tone heard`.
- Overnight: OK blanks the screen. A key shows the morning summary.
- Unattended: launcher, key 8. The settings show Start, Scan WX, Listen dark, Power-up, Dwell, Stop at, Duty, Screen dark, and Dim. Listen dark and Screen dark start Off. Dim starts On. OK on Start keeps the screen lit and starts the rotation. The link `ui` line shows `unattended on=1`. A long BACK ends the watch and shows the summary. A tap on the dark screen also opens the summary. BACK on that summary is labeled Exit. OK is labeled Restart and asks before the watch starts again. The list shows full frequencies, band labels, hit counts, and open time, and it leaves out band edges and 0 s hits. Left or Right switches the sort between count and time. Digit 3 resets the counts. The lit rotation shows the frequency, band, signal bar, activity strip, last hits, totals, elapsed time, pass count, GPS, and battery, and the hint bar shows Pause and Exit. The backlight timeout must not blank it. Dim lowers the backlight. Screen dark On blanks the watch. A long BACK still ends the lit watch. PTT must not key. Scan WX off skips the NOAA step. On the personal build, Power-up starts On: after boot the screen counts down 3 seconds, and any key cancels. The public build leaves Power-up Off. A bring-up summary says the log is not saved.
- MENU 0 4 9: open scan settings, GPS, birdie search, and Close Call settings. BACK returns to the Activity menu, not the running scan. Key 6 on the scan still opens settings, and BACK from that path returns to the scan.
- Morse trainer: the four choices are four different letters.
- Link `ui` shows a non-zero `stack free` soon after boot. A 0 only before the first UI pass is the old sample delay.
- Band bars: key 5, then `*`. The active slot tunes in receive to the strongest peak that is not a lockout or a birdie. The toast names the frequency and the S-meter. BACK returns to the frequency from before the jump. With no peak above the noise floor the toast says `No signal`.
- LoRa watch: Left and Right pick a US Meshtastic preset or MeshCore 910.525. The screen says the watch is activity only. If the self-test RSSI at 906.875 fails, do not rely on this watch. The Everything activity scan includes 902-928 MHz, so a burst can also show up as a scan hit.

Console drop, optional, receive only:

```sh
python3 tools/lookout_sync.py --self-test
python3 tools/lookout_sync.py --port auto --out /tmp/radtel_events.json
```

Pass: the self-test prints `lookout_sync self-test passed`. The live pull writes `/tmp/radtel_events.json` with `"schema": "radtel.v1"` and `source.serial_id` set to the radio callsign, and `/tmp/radtel_status.json` with `"schema": "radtel_status.v1"`. The default callsign is `NOCALL`, and APRS uses SSID 7. The client sends no transmit command and no flash write. A whole-chip dump can be decoded with `--from-dump`. `--kml` and `--gpx` write stamped hits. `--share --places` drops points near the saved places. On the bring-up image the flash ring is not mounted, so the pull reads the RAM event list instead of stopping at `not found`. The link `ui` readback includes the Lookout screen lines, the `si4732` power and tune line, the boot line, and `sess n=` with every session-skip frequency.

### v10.2.1 radio checks

Flash the TX image for these. v10.2.1 has not been run on a radio.

- On Home in channel mode, Left and Right reach a zone named Calling. It comes after a zone named Phoenix, or after the last stored zone when no zone has that name.
- The knob steps the calling channels. The four data channels do not transmit.

### v10.2 radio checks

v10.2 was flashed and passed the smoke checks. Calling in that build is the Lookout tools list, not a Home zone. From Home: short BACK, key 0, key 0, DOWN ten times, OK. From the Tools menu: MENU 0 3 9, key 0, DOWN ten times, OK.

- Live view: a keypad press moves the menu. Bluetooth PTT is refused. The unkey is accepted.
- Unattended summary: UP and DOWN move the selected heard station. OK tunes it and opens the receiver.
- Lookout tools: Calling, Slot C, Erase data, Antenna A/B, Quiet simplex, and Reverse check open. Erase asks before it clears.
- Profile list includes Railroad. The sweep stays on 160.215-161.565 and does not transmit.
- On a scan hit, key 6 skips until the scan restarts. Key 7 adds the frequency to the ignore list.

### v10.1 radio checks

Flash the TX image for these. v10.1 has not been run on a radio.

- More tools and Lookout tools: DOWN moves the inverted bar down, UP moves it up. A fresh list starts on the first row. UP on the first More tools row stays there, and OK opens Hit log.
- More tools digits: 1 opens Hit log, 9 opens Morse trainer, and 0 opens Lookout tools. The row labels show those digits.
- On battery, a percent that sat high while the pack voltage stayed near 8000 mV should follow the curve after the sag hold. `ui status` millivolts are the live reading.
- The status-bar bolt is present only when `ui status` shows `charging=1`. A flat or falling pack voltage does not keep the bolt.
- Yagi bearing before a peak says `no peak yet` and shows a dim hollow tick. It does not say `Peak -127`.
- Unattended, Screen dark Off: Start, power-up start, and Restart keep the screen lit. The live view shows the frequency, band, signal, activity strip, last hits, totals, elapsed time, pass count, GPS, and battery. The backlight timeout does not blank it.
- SIDE2 on a VFO opens the Scan screen. LEFT or RIGHT steps to the next or previous Busy band without leaving the screen. The band name shows on the card and in the hint bar. SIDE2 still stops the scan. A channel scan still uses digits for zones.
- HF MW: MENU 0 3 3. On a US radio, or before a region is set, MW shows a 10 kHz step. Type 530, OK, then UP to 610. RIGHT selects 9 kHz and snaps the frequency. Digits without a point are kHz.

### v10 radio checks

Flash the TX image for these. The v10 radio build was flashed and booted. These checks are the v10 list.

- BACK from Lookout tools returns to More tools. BACK from the label picker returns to scan settings.
- MENU 0 7 7 1, OK opens the Battery Save picker.
- With a GPS fix, Triangulate does not say it needs a fix. With Units set to Imperial, the GPS page shows feet and mph, and the Triangulate radius uses feet or miles.
- The status bar names the open tool. It does not say Scan on the launcher or a tool screen.
- Home, daylight theme: Hold ABC Edit is dark on the white hint line.
- Power-up with Unattended on: after the countdown the screen goes dark. The radio does not keep beeping. `ferrite_link ui` answers during the dark watch and shows `counts`, `head`, and `trail`.
- A tap opens the summary. The text stays still. Hits and the by-count list name the same frequencies.
- On battery, `ui status` shows `charging=0` and the pack voltage. After a few minutes on the cradle, the battery icon shows a bolt and `ui status` shows `charging=1`. Taking the radio off the cradle clears the bolt after the voltage falls and stays down.
- MENU 0 3 9 opens More tools, the same list as launcher key 0. BACK returns to the Tools menu. Launcher key 0 still opens More tools.
- Band scope: SIDE1 Listen plays the marker frequency even when the channel is quiet. SIDE1 again stops it. `ferrite_link ui` shows `listen=1` and `lfreq` while listening, and `listen=0` after.

### v9 radio checks

Flash the TX image for these.

- Unattended, Screen dark Off: Start, power-up start, and Restart keep the screen lit. The live view shows the frequency, band, signal, activity strip, last hits, totals, elapsed time, pass count, GPS, and battery. The backlight timeout does not blank it. A tap opens the summary. BACK Exit ends the watch. OK Restart asks, and a second OK starts the watch again with the screen still lit. Hold BACK ends the watch.
- Unattended, Screen dark On: Start blanks the screen. A tap opens the summary. Hold BACK from the dark screen ends it.
- Power-up countdown: any key still cancels it.
- Morse trainer choices are distinct. MENU 0 4 9 submenu BACK returns to the Activity menu. RDS survey OK starts the survey when no station is selected.
- Link `ui` stack free is not 0 after the radio has been up for a few seconds.
- Boot: the backlight comes on only after the first frame is painted. The radar sweep and waterfall move for 1.5 s. The screen must not blink or go blank between frames, and the backlight must stay steady. The waterfall must draw as a clean strip. The owner card still replaces that screen when 0 7 3 3 selects it.

### v8 radio checks

Flash the TX image for these. The bring-up image shows `TX image only` on Spectrum and the later tools.

- Activity scan: leave Listen on hit on. When a hit ends, the sweep must move on. If the screen says Sweeping, the frequency must not stay on one channel for more than a few seconds. Pause and Continue must not be required to unstick it.
- Launcher: BACK, then 9, opens Spectrum. Left and Right move the marker. OK tunes that frequency and returns home. PTT on Spectrum says receive only. UP opens the strip. Change step, threshold, and squelch, then BACK returns to the plot.
- MENU 0 7 2: choose Stack. The home screen shows the channel, a mini spectrum, and the scope strip. PTT on 146.520 still transmits.
- Band scope: hold 1. UP and DOWN still change the scale. The scope keys are unchanged.
- More tools: Geiger clicks, Sat passes lists passes or says none are stored, APRS radar shows heard stations, CW reader shows decoded text, Morse trainer plays a beep. PTT stays refused.
- Link `ui` shows `boot` and `sess n=`.

Keep `flash.py` beside `btf.py`, `ffw.py`, `ferrite_link.py`, and `linkz.py`.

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
