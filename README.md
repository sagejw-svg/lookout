# Lookout

Lookout is unofficial firmware for the Radtel RT-950 Pro. It adds a receive-only activity scanner and keeps ordinary amateur-radio use. It is built from [Ferrite](https://ferritefw.dev/) tag `v0.9.21`, commit `d6213b5b5acc4bc84922a23763e9f317968afa73`. It is not a Ferrite release, and the Ferrite project does not support it.

This build is for personal, noncommercial use by a licensed amateur. Transmit stays inside the US amateur bands.

Lookout is experimental and can have bugs. Do not use it for public safety, aviation, or emergency use.

## Why this base

`git merge-base` cannot name a shared commit: Lookout's history starts at its own initial commit, and the Ferrite tree was imported as a snapshot. This tree is Ferrite `v0.9.21` (`d6213b5`) with the Lookout changes applied on top. That tag keeps dual scan (MENU 0 1 6), the faster scan engine, and the user boot picture, and it adds the RT-950 Pro fixes in Ferrite 0.9.21, including that a held PTT stays on the Transmit screen. Channel scans that span VHF and UHF use Ferrite's dual scan. The activity scanner is a range scan, and dual scan walks a channel list of at most 512 stops, so the activity sweep stays on the range engine. The Lookout boot screen still draws during the logo time. A user boot picture still shows after that screen when 0 7 3 3 selects Picture. The boot line reads `Ferrite 0.9.21`.

Ferrite is the firmware that already runs as a daily transceiver on this radio: dual BK4829, the SI4732, the stock bootloader, calibration checks, CTCSS/DCS, DTMF, RSSI, and a US transmit plan. Its source is public at [github.com/FerriteFW/ferrite](https://github.com/FerriteFW/ferrite) under the PolyForm Noncommercial License 1.0.0. That license allows a personal changed build. It is not an OSI open-source license, and commercial use needs a separate license from the copyright holder.

Other public RT-950 Pro trees were unfinished or barely tested, so they could not keep normal ham operation. Lookout keeps Ferrite's radio code and adds the scanner on top.

Required Notice: Copyright 2026 Alex Harvey (https://ferritefw.dev)

## Hardware

Checked against the RT-950 Pro:

- MCU: Artery AT32F403A.
- VHF/UHF: two Beken BK4829 transceivers. These do the activity scan, including AM airband.
- HF, AM/FM broadcast: Silicon Labs SI4732-A10 on the Pro. Ferrite's HF and broadcast screens still use it. The activity scanner does not.
- Screen: 240×320. Programming is over the radio's CH340 cable and the stock bootloader.
- GPS: ATGM336H on USART3. PB11 is the receive pin, PB10 is transmit, 9600 baud. PA8 low powers the module. It speaks NMEA 0183 (GGA, RMC, GSA, GSV). Stock firmware has a GPS menu; Ferrite already parses the same module, and this build adds the Lookout GPS pages on top of that.
- Bluetooth: a BT513 serial bridge on USART1, PA9 transmit and PA10 receive, powered by PB9 high. The resting UART rate is 9600 8N1. In normal use the MCU passes payload bytes through USART1; the module advertises as `walkie-talkie` and carries the link on BLE service FFE0, characteristic FFE1. A host can unlock 115200 by writing the module's FF31 control characteristic. The module does answer a few AT queries on that UART (`AT`, `AT+HELP`, `AT+VERS?` and other `AT+WORD?` reads). A bench build can send those queries. Writes such as `AT+BAUD=` are refused, because a wrong setting can silence Bluetooth. Ferrite has no scan or inquiry command for this module. The RM-08's `AT+SCAN` and `bt search` belong to a different module and are refused on the RT-950 Pro. Bluetooth headset audio is not available, and this build does not try it. There is no BT nearby view.

The activity scan shows that a carrier is present. It does not decode the traffic. FM broadcast RDS is decoded on the SI4732. Marine DSC on channel 70 is logged as activity only.

| What you might hear about | What this radio can do |
| --- | --- |
| Wi-Fi | Not received or decoded. The scanner does not visit those bands. |
| Bluetooth | The BT513 is a serial bridge for programming and KISS. The MCU has no scan or inquiry path to it, and it does not carry headset audio. |
| P25 and other digital or encrypted public safety | A carrier can be logged as activity. The voice or data is not decoded. |
| Marine, NOAA, FRS/GMRS, MURS, airband | Receive and label only. Transmit there is refused. |
| 700/800 MHz | Ferrite can tune 756–1300 MHz when the PLL locks. That receive path is untested on this radio. Hits are labeled `700/800 activity`. |

## Features

### Activity scan

MENU 0 4 9, **Activity**. The submenu opens the scan, the self-test, birdie search, scan settings, the ignore list, label packs, GPS, Close Call, and Close Call settings. Those MENU paths are unchanged. Short BACK on home, after home has shown for one second, opens the Lookout launcher. A running Ferrite scan still claims that BACK first. The launcher cursor opens on the last tool. OK opens it. A digit opens a tile: 1 Busy bands, 2 Band scope, 3 Activity scan, 4 RDS survey, 5 Triangulate, 6 Close Call, 7 GPS, 8 Unattended, 9 Spectrum, 0 More tools. Key 8 on the scan opens the same launcher. BACK from a tool opened on the launcher returns to the launcher. BACK from a tool opened through MENU 0 4 9 returns to the Activity menu. Key 8 on a GPS page still opens Close Call. The scan is receive only. PTT on that screen shows `Scanner` / `receive only` and does not key.

The bring-up image carries the launcher and the older tools. Spectrum, the Stack home layout, Geiger, Sat passes, APRS radar, the CW reader, and the Morse trainer are on the TX image. On bring-up those tiles say `TX image only`. The bring-up survey keeps 16 stations so the image fits. The TX survey keeps 24. The walk still reaches 108 MHz on both.

Key 4 opens the profile list. The four profiles are:

| Profile | What it sweeps |
| --- | --- |
| Harbor | Marine VHF, NOAA weather, 2 m, 70 cm |
| Ham | 2 m, 1.25 m, 70 cm, 6 m |
| Air | 108–137 MHz, in AM |
| Everything | Harbor and Ham and Air, plus FRS/GMRS, MURS, other public-safety channels the BK4829 can tune, 700/800 MHz, and 902-928 MHz |

Scan WX is off in both the personal and the public build. While it is off, the activity scan, the band bars, and jump-to-strongest skip the seven NOAA channels from 162.400 to 162.550. Everything then visits 7,499 points and Harbor visits 1,501. Turn Scan WX on in scan settings or in Tools > Unattended, and Everything visits 7,506 points and Harbor visits 1,508. Ham visits 1,816 and Air visits 1,160 either way. WX stays tunable by hand while Scan WX is off. The Radio task's scan engine walks each range with its fast pass: 15 ms a step, and a step counts only when the RSSI is more than the learned noise floor plus the margin (10 dB by default). A quiet Everything pass is about 1 minute 53 seconds of fast steps, plus the confirm dwell on a step that rose over the floor, and a priority look every eight ranges. A hit is held 1.2 s so DTMF can arrive. An FM hit then gets up to 3 s of tone search. Busy channels make a pass longer. Listen on hit is on in both builds. On an analog FM, AM, or NFM hit the scan opens the speaker with the slot's volume and squelch, stays while the signal is there, then waits the hang time (3 s by default) and resumes. LoRa, DSC, APRS, and birdies stay quiet. The overnight dark screen stays silent unless Listen dark is on in Tools > Unattended. Listen dark starts On in the personal build and Off in the public build, and a saved setting keeps its stored value.

Priority looks, between sweep steps:

- Harbor: marine 16, NOAA WX1, 146.520, 446.000
- Ham: 146.520, 446.000, 223.500, 52.525
- Air: 121.500, 118.000, 122.800
- Everything: marine 16, NOAA WX1, 146.520, 446.000, 121.500

Each hit is tagged with a short US label, for example `2m calling`, `2m simplex`, `2m rpt out`, `Marine Ch 16`, `NOAA WX1`, `FRS/GMRS`, `MURS`, `Airband`, `Air emergency`, `Public safety`, or `700/800 activity`.

On a hit the screen shows:

- frequency and label
- RSSI in dBm
- CTCSS or DCS, after a tone search on FM hits (the speaker is muted while that search runs)
- DTMF digits, when DTMF decode is on (MENU 0 4 3, the Ferrite default)

Key 5 cycles three extra views while the sweep keeps running: band activity bars for the current profile, the busiest frequencies, and hits by hour. `NEW` marks a frequency that has not been opened yet.

### Log and new-signal alert

The radio keeps up to 80 frequencies. That is as many rows as RAM still allows with Close Call, the event ring and unattended mode: the free SPI region is larger, and the lists on the radio need every row in RAM. A log saved by an older build with more rows loads the first 80. Each row has a hit count, the total open time, first-seen and last-seen times, the strongest RSSI, the latest RSSI samples, and the last tone and DTMF. Time is the radio clock when the clock is set; otherwise it is seconds since power-on. Hour bins use the clock hour, or hours since boot when the clock is unset.

A frequency that is not already in the log (within 5 kHz) beeps, wakes the screen, and shows a `NEW` toast. The same frequency heard again increments the count, updates last-seen and the peak RSSI, and does not alert. A full log drops the quietest, oldest row.

User locations sit just below that ring. Copies B and A are at `0x0D2000` and `0x0D4000`, magic `LK06`, two sectors each. Each copy holds 8 locations and 32 labels per location. MENU 0 4 9, then scan settings, key 7 opens the list and key 8 opens the picker (Manual, Auto nearest by GPS radius, or All). A built-in pack is a read-only preset: OK copies it into a user location, and the copy can be edited. This public tree names one local area, Bradley, CA. A public build keeps San Diego, Phoenix, Bradley, CA and Morgan Hill. `tools/lookout_places.html` and the location editor on `tools/lookout_live.html` click a map or type a city, add labels by hand or from a RepeaterBook or CHIRP CSV, export and import a locations JSON file, and write location data only. A public image is `tools/mkbtf.sh tx public` or `tools/mkbtf.sh bringup public`. The local pack is named Bradley, CA. The public bring-up `.ffw` also has no SPI parts. Hits, the log row, and the radtel.v1 `location` field carry the active location name.

### Live view

`tools/lookout_live.html` is a virtual RT-950 Pro. The face and the screen come from the WebAssembly simulator (`ferrite_sim_web.wasm`). Click the keys on the face, or use the keypad. Connect the cable at 115200, or Bluetooth through the BT513 (`walkie-talkie`, service FFE0). Bluetooth asks for the radio PIN when the PIN lock is on. The page can send keypad keys to a connected radio. It never sends PTT, TUNE, or a transmit key. Keep Bluetooth off except while syncing or viewing. The Slots and Radio panels stay beside the face.

A browser cannot open the simulator's TCP port. Start the simulator and the bridge, then press Connect simulator:

```text
cargo sim -- --term-headless 600 --term-tcp 7341
python3 tools/lookout_bridge.py 8765 7341
```

The screen on the face is the simulator UI, drawn by the same firmware screens. A connected radio still fills the Slots, Radio, GPS, and hit panels from the live status. Console's Live View still does not show Lookout's own screens. The simulator cable takes one client, so the bridge gives the cable to the page that connected last. Serve the page over HTTP so the browser can load the `.wasm` file.

### Unattended watch

Launcher, key 8, then Unattended. OK on Start begins a receive-only rotation: an activity scan of every band, including 902-928 MHz, then Close Call, LoRa and Meshtastic presets, DSC on 156.525, NOAA and SAME when Scan WX is on, APRS on 144.390, an RDS survey, and a ham scan for repeaters. Each step stays for the dwell time, 20 s by default. A strong new carrier holds the current step. A SAME or DSC alert jumps the queue. Scan WX off skips the NOAA step.

The screen stays lit. Screen dark starts Off, and Dim starts On so the lit watch uses the low backlight and stays readable. The backlight timeout does not blank a lit watch. Power-up start, manual Start, and Restart all keep the display on. Screen dark On blanks the watch for battery saving. The live view shows the frequency and band, a signal bar with dBm, an activity strip, the last hits with time, frequency, label, and count, the hit and alert totals, the top band, elapsed time, the pass count, GPS, and battery. The speaker stays quiet unless Listen dark is on. Listen dark starts Off. A radio that still has the old saved Listen dark On, Screen on Off, or Dim Off is migrated once to Listen dark Off, Screen dark Off, and Dim On. With Listen dark on, real hits play: ham, marine, air, and the other bands the watch scans. FM broadcast and the RDS survey stay quiet either way. A new signal after the first scan pass blinks the green LED. The watch stops at the low-battery percent, 15 by default. Duty cycle, when on, pauses between steps. A long BACK ends the watch from the dark screen and from the lit screen, and shows the summary: hit count, new signals, alerts, and the strongest frequencies with how long they were open. Any key wakes that summary. The list shows each frequency to 1 kHz, with its pack or band-plan label, its hit count, and its total open time, and leaves out sweep band edges. A hit that is still open stays on the list, so the hit count and the list use the same frequencies. Unattended ignores marine DSC channel 70 (156.525). An alert is one new SAME decode, at most once per frequency every 5 minutes, and at most 8 in a watch. The summary redraws when its counts change. Left or Right sorts that list by count or by time. Digit 3 on the summary, or a long Digit 3 on the hit list, zeros the running counts and keeps the frequencies. On the summary, BACK is labeled Exit and ends the watch if it is still running, then returns to the settings. OK is labeled Restart and asks before it starts the watch again. The lit watch hint bar shows Pause and Exit. The watch never transmits.

The personal build starts the watch after power-up. The screen counts down 3 seconds, and any key cancels into normal mode. The public build leaves that off. Hold EXIT at power-on for safe boot, and the countdown does not start. On a bring-up image the summary says the log is not saved.

The link `ui` line `unattended on= step= hits= fresh= alerts=` is the watch state. The `counts` line lists each logged frequency with its hit count and open seconds.

### Boot screen

A Lookout image draws its own boot screen: the LOOKOUT wordmark, `v10.2.1` and the build (`TX` or `BRINGUP`), the Ferrite base version, `Unofficial build from Ferrite`, and the callsign from settings, or `NO CALL SET`. A radar sweep and a waterfall run inside the existing 1.5 s logo time. The backlight stays off until the first frame is fully painted. Later frames move the sweep and the waterfall without clearing the screen, and the backlight stays at the boot level. The waterfall is written one full row at a time. The owner card and a user boot picture still win when those options are set. Hold EXIT through the boot screen for safe boot.

Hits are appended to an event ring at `0x0D6000`, eight sectors at the top of the free SPI region. Each event is 32 bytes and carries the frequency, RSSI, time, kind, and a GPS stamp when a fix is available. A sector is erased only when the ring wraps onto it. The bottom of the free region, from `0x0C8000` up to the ring, is left for Ferrite. Scanner settings use two copies with a checksum, at `0x0DE000` and `0x0DF000` (magic `LK05`). The config-growth sector at `0x00D000` is not written. An older log (`LK01`, `LK02`, `LK04`) is still read. The cable export writes the RAM log to CSV and JSON. If a flash write is refused, the scan keeps the RAM log and says so. Calibration at `0x00F000` is never written.

NOAA SAME, APRS receive, fox hunt, CW ID, and the frequency counter are Ferrite's. A SAME alert, an APRS station, and a CW callsign are also noted in the Lookout log. Fox hunt is MENU 0 4 7, CW receive is MENU 0 4 6, and the counter is MENU 0 3 2.

The default callsign is `NOCALL`. APRS sends it as `NOCALL-7`. CW ID uses the same call. MENU 0 8 6 1 still edits it. A radio that already has a saved callsign keeps that saved value. The console drop uses the callsign as `source.serial_id`.

### Day-one checks

`TESTING.md` is the first-day order: flash the bring-up image, run the Bluetooth bench check, take two Console full-chip backups and compare their SHA-256, flash the full image, self-test, birdie search, GPS and Close Call, set the radio PIN and leave Bluetooth off except while syncing, then on-air checks. Each step says what a pass looks like, what to do on a fail, and how to restore stock.

### Self-test

MENU 0 4 9 2. OK starts the check. The screen reports pass or fail for both BK4829 chips, the SI4732, RSSI on six bands, including 906.875, a log-sector write and read, a power-cycle token, battery voltage, and GPS. GPS passes when the module sends an NMEA sentence, reports a satellite, or has a fix. Set GPS to Auto or On first (MENU 0 6 1). The first run arms the power-cycle token and shows `WAIT` on that item. Power the radio off and on, then run the self-test again. `PASS` on the second run means the token survived. The result is saved and included in the cable export.

### Scan settings, ignore list, and battery

MENU 0 4 9 4. Left and Right change the selected row. Key 3 restores the defaults: margin 10 dB above the learned noise floor, priority look every 8 ranges. The margin can be set from 6 to 20 dB, and the priority interval from 4 to 32. The fast-pass step stays 15 ms.

On a hit row, key 6 adds that frequency to the ignore list. The scanner skips ignored frequencies and does not mark them `NEW`. MENU 0 4 9 5 shows the list. Key 3 clears it.

At 10% battery or below, the scan pauses. The scan screen shows the estimated seconds left in the pass, at 15 ms a step, and the battery percent.

### Birdie search

MENU 0 4 9 3. The first screen says `1 Remove antenna / dummy load, OK to start` and the time both sweeps should take, under five minutes. During a sweep the screen shows `Sweep 1 of 2` or `Sweep 2 of 2`, the percent done, the current MHz, and the seconds left. BACK during a sweep asks `Stop search? OK=stop BACK=keep going`. When it finishes, the screen says `Done: N birdies found`. If none were found it says `No birdies found — nothing to add`. Otherwise OK adds the selected row to the ignore list tagged `birdie`, key 7 adds every row, and BACK is done. Those frequencies are skipped and never marked `NEW`. The scan screen marks a birdie, and the band bar for that band turns amber. Key 3 on the birdie list clears birdie tags. The last finished list stays, so leaving and opening Birdie search again shows it. On the bring-up build the list is not saved, and the screen says `Not saved: bringup build`. Link `ui` shows the sweep, percent, frequency, ETA, and the found frequencies. Run a new search from the prompt after BACK on the result list.

The radio cannot notch a birdie or offset-tune away from one. The BK4829 driver offers wide and narrow bandwidth only. Skipping the frequency is the behavior this build uses.

### Label packs

MENU 0 4 9 6. Labels are off until a pack is chosen. The packs are best-effort public lists: San Diego, Phoenix, Bradley, CA, Morgan Hill, and All packs. The Bradley, CA pack is centered on Bradley, CA. It lists NOAA weather, PRB and KIC airband, major ham repeaters, and other public channels that can reach that area. A label names a frequency. It does not mean that station is on the air. Frequencies and tones change. The pack name is the constant `BRADLEY_NAME` in `crates/ferrite-core/src/places.rs`.

### GPS

MENU 0 4 9 7. Key 5 cycles the GPS page, the map, the satellites, and the raw NMEA view.

The GPS page shows no fix, 2D, or 3D, satellites in view and used, HDOP, latitude, longitude, altitude, speed, course, UTC, and time to first fix. In view is the GSV total across constellations, and it is never shown below the satellites used in the fix. Altitude is the GGA metres above mean sea level. The geoid separation is not applied again. With a fix it also shows distance and bearing to the nearest label-pack center and names that pack. OK selects the pack. The map is north-up, with a north mark, a heading arrow from the course, Left and Right zoom, a scale label, latitude and longitude, the nearest pack, a trail of about the last 12 km, and squares for GPS-stamped scan and Close Call hits. If the fix is within about 40 km of a pack center, a coarse outline for that area is drawn. The outline has no street names. The only local place text is Bradley, CA.

The satellite page draws an SNR bar for each satellite in view and marks the ones used in the fix. The NMEA page wraps each stored sentence in full.

GPS logging is on by default. Number keys on the GPS page do not change settings. Auto-pick only changes the pack when the fix is within 80 km of a pack center.

### Close Call

MENU 0 4 9 8 starts Close Call. MENU 0 4 9 9 opens its settings.

A hit is saved in the Close Call list: frequency, mode, CTCSS or DCS when decoded, time, location label, and strength. The same frequency updates the row already there. The list holds 64 hits. When it is full, the oldest hit is dropped. The copies sit at `0x0CC000` and `0x0CD000`, magic `LK07`, above the old log and below the location copies, and they do not overlap the event ring or the prefs. On a hit the radio listens, then continues Close Call after the hold time. The hold is 5 seconds by default and can be set from 2 to 30 seconds in Close Call settings. BACK on the hit continues immediately. The top-left key saves the hit as a Ferrite channel. UP ignores the frequency, and Close Call skips it after that. Key 2 on the Close Call screen opens the list. On the bring-up build the list stays in RAM and the screen says `Not saved: bringup build`. Link `ui` shows `close` with the page, count, hold, and the first saved frequency.

Close Call uses Ferrite's frequency counter. The counter reports a strong carrier from 64 MHz to 1300 MHz. A reading at or above the threshold (default -60 dBm) locks, shows the frequency, RSSI, and tone, logs the hit as CLOSE CALL, and beeps. 6 m is below the counter's floor, so that band is walked with the scan engine's fast pass. Do not disturb logs the hit and skips the beep and toast.

This is not a Uniden Close Call. The BK4829 has no wideband detector. The frequency counter asks each chip to measure a strong carrier, from 64 MHz to 1300 MHz, and 6 m is walked with the fast pass because it sits below that floor. A transmitter that keys up while the counter is on the other band is missed until that chip's turn returns. Range is whatever the antenna hears above the threshold. A strong repeater miles away can cross the same threshold as a handheld nearby. There is no vibrator on this radio, so the alert is the beep and the screen. Transmit stays locked, and PTT on these screens is refused.

### Bluetooth

The RT-950 Pro Bluetooth module is a BT513. The MCU talks to it over USART1. Normal traffic is a transparent serial pipe for the terminal, the link protocol, and KISS. The module answers a small set of AT queries on that same UART, and a bench build can ask them. There is no BLE scan, classic inquiry, or nearby-device list in the RT-950 Pro path, so a BT nearby view is not in this build. Headset audio is not attempted.

### Safe boot

Hold EXIT and power the radio on. The logo still runs. After boot, the scanner and log writes stay off until the next power-on without EXIT. MENU held at power-on is still the settings reset.

Over the programming cable, with Lookout running:

```sh
python3 tools/lookout_log.py lookout-log --port auto
```

That writes `lookout-log.csv` and `lookout-log.json`. `tools/lookout_view.html` opens either file in a browser and shows a timeline, the busiest frequencies, and activity by band and hour. Nothing is uploaded. A whole-chip backup decodes the same way:

```sh
python3 tools/lookout_log.py lookout-log --from-dump flash.bin
```

### Transmit lock

Transmit is allowed only in the US amateur bands Ferrite already defines for this radio:

- 17 m, 15 m, 12 m, 10 m
- 6 m, 50–54 MHz
- 2 m, 144–148 MHz
- 1.25 m, 222–225 MHz
- 70 cm, 420–450 MHz

The region setting and Extend TX do not open any other band. Extend TX stays off. A saved Ferrite setting with Extend TX on is forced off at boot. The scanner, VOX, the dialer, a remote key-up, and the crossband repeater use the same check. 121.5, 243, and 406 MHz are outside those amateur bands, so Lookout refuses them.

The factory calibration windows still apply after that check. A band the radio is not calibrated for stays locked.

1.25 m is in Ferrite's US plan. Radtel's published transmit list for this radio does not name 222–225 MHz. Treat 1.25 m transmit as untested until you have checked it on your own radio, into a dummy load.

### Normal radio use

Slots, channels, repeater offsets, tones, the existing scan and band scope, APRS, weather alerts, GPS, HF receive, and FM broadcast are Ferrite's and stay in this build. Low Power Mode refuses the activity scan, the same way it refuses Ferrite's other sweeps.

### Lookout v10.2.1

v10.2 was flashed and passed the smoke checks: it boots, the Home zones switch, and menus open and exit. Calling was a Lookout tools list, not a Home zone. v10.2.1 adds a built-in Calling zone. On Home, Left and Right reach it after a zone named Phoenix, or after the last stored zone when no zone has that name. The zone is not written into saved memories. The four data channels in it stay receive only.

### Lookout v10.2

v10.2 was flashed and passed the smoke checks. Calling in that build is the Lookout tools list, not a Home zone. From Home: short BACK, key 0, key 0, DOWN ten times, OK. From the Tools menu: MENU 0 3 9, key 0, DOWN ten times, OK. A fresh Lookout tools list starts on RDS survey, and Calling is the eleventh row.

Lookout live view accepts keypad keys 0-21 again. Bluetooth refuses remote PTT except the unkey, and refuses SSB writes, beacons, frames, message sends, and a phone position that asks to transmit. Channel and zone reads stay open.

The unattended summary scrolls the heard stations. OK on a selected station tunes it and opens the receiver. Key 1 asks to restart the watch.

ACARS labels show a plain-English meaning. Geiger keys 2-6 jump to fox-hunt frequencies. Key 6 on a scan hit skips that frequency until the next scan restart or power cycle. Key 7 skips it for good.

Lookout tools add Calling, Slot C, Erase data, Antenna A/B, Quiet simplex, and Reverse check. Calling includes the simplex calling channels and four receive-only data channels. Slot C chooses APRS 144.390 or the POCSAG pager. Erase asks, then clears logs, labels, and skips. The Railroad profile sweeps AAR channels 07-97 and does not transmit.

### Lookout v10.1

v9 was flashed on the radio and passed the smoke checks. The v10 radio build was flashed and booted. v10.1 has not been run on a radio. The radio checks are in `TESTING.md`.

Lookout lists move DOWN down and UP up. A fresh list starts on the first row, and BACK returns to the last used row. The selected row is an inverted bar. More tools digits 1–9 open the first nine rows and 0 opens Lookout tools. More tools clamps at the ends. A sustained receive drop reaches the battery curve after the sag hold. The charging bolt follows the same charging flag as `ui status`. Yagi bearing says `no peak yet` until a peak is found.

On Ferrite's Scan screen, LEFT and RIGHT step a running VFO scan to the previous or next Busy band and the scan stays on that screen. The band name is on the card, the Target row, and the hint bar. The first SIDE2 scan is still Ferrite's band for the VFO. Channel scans still use digits for zones. A range preset keeps its own range. Home LEFT and RIGHT still step Ferrite bands and zones. Public safety and 700/800 MHz use more than one range; each press moves one range and the name stays the band's. Scan WX adds NOAA at the front of the same list Busy bands uses.

HF mode MW, MENU 0 3 3, uses a 10 kHz step on the 530/540 grid when the region is the US, Canada, Latin America, or not set. That reaches US stations such as 610 kHz. A 9 kHz step stays selectable. Changing the step snaps the frequency onto the new grid. Digits without a point are kHz, so 610 then OK tunes 610 kHz. A point makes MHz, so 0, star, 610, OK tunes 0.610 MHz.

MENU 0 3 9, **More tools**, opens the same list as launcher key 0. BACK from that list returns to the Tools menu. Launcher key 0 still opens it.

Band scope Listen tunes the marker, or SIDE2 the strongest bar, and opens the speaker. A quiet channel is still heard. The cable `ui` line reports `listen=0` or `listen=1` and `lfreq`.

BACK goes up one level. Lookout tools returns to More tools. The label picker returns to scan settings. Ferrite menus show OK on the left, UP in the center, and BACK on the right. OK on Battery Save opens the picker. Triangulate asks for a GPS fix only when the fix is missing. The GPS page, map scale, and distances follow Units. NMEA lines break after a comma. The cable `ui` readout includes hit counts, the heading arrow, and the map trail while the watch is dark. The map keeps a longer trail, labels hits when zoomed in, scales longitude by latitude, and draws major roads near a label pack. Map data is from OpenStreetMap.

Unattended ignores 156.525. A busy carrier on that channel no longer chimes or counts as an alert. The summary lists every counted frequency, including one that is still open. The cable link keeps answering during the dark watch.

The status-bar battery icon shows a small bolt while the pack is charging. The RT-950 Pro has no charger-present pin. PA1 is the pack voltage. Charging is inferred when that smoothed voltage rises steadily for a few minutes, and the bolt stays until the voltage falls and stays down. `ui status` reports `charging=0` or `charging=1` and the pack voltage in millivolts.

### Lookout v9

v7 was flashed on the radio and mostly passed. v8 was checked on the radio. v9 was flashed and passed the smoke checks.

Unattended settings add Screen dark, default Off, and Dim under it. Screen dark Off keeps the rotation on the lit screen. A tap opens the summary. BACK on the summary is Exit. OK listens to the selected station. Key 1 asks before it restarts the watch. Hold BACK ends the watch from the dark screen and from the lit screen. The summary and the hit list show each frequency's hit count and open time. Left or Right sorts the summary. Digit 3 resets the running counts.

The Morse trainer shows four different letters. BACK from a MENU 0 4 9 tool returns to the Activity menu. On the RDS survey, OK starts the survey until UP or DOWN selects a station. Link `ui` samples stack free on the first UI pass, so a reading of 0 right after boot was the old 10-second sample, not an empty stack.

### Lookout v8

v8 added the launcher, Spectrum, the Stack home layout, and the TX-image tools.

Short BACK on home opens the launcher. Spectrum sweeps the active slot's receiver, 60 bins at a time. Left and Right move the marker. OK tunes the marker and goes home. UP opens the control strip: Left and Right pick band, step, threshold, or squelch, and UP or DOWN changes that field. Span is the step times 60. Key 1 toggles peak hold. Key 5 toggles the waterfall. The sweep time-shares the active slot. It does not use the second BK4829.

MENU 0 7 2 adds a fourth home layout, Stack: the active channel, a mini spectrum, and the band-scope strip. Home keys stay the same. Band scope itself keeps Ferrite's keys. UP and DOWN still change the scope scale.

More tools adds Geiger, Sat passes, APRS radar, CW reader, and Morse trainer. Geiger clicks faster as the signal rises. OK sets the quiet level. Sat passes lists Ferrite's predicted passes and OK tunes the downlink only. APRS radar plots heard stations north-up when there is a GPS fix. The CW reader shows the Morse Ferrite already decodes on the active slot. The trainer plays a local beep and asks which letter. None of these screens transmit.

`tools/lookout_sync.py --kml hits.kml --gpx hits.gpx` writes stamped hits. `--share --places places.txt` drops points within 1 km of a saved place, drops the first and last two minutes, and replaces private labels with `hit`. The default JSON drop stays complete.

The RDS survey walks to 108 MHz even when the active slot starts on a ham channel. The activity scan leaves a frequency the engine holds when the screen still says Sweeping. Link `ui` always includes the boot line and the session-skip list.

Not in this build: shortwave schedule, tropo watch, and same-radio fingerprints. Those need SPI space that the activity log already uses at `0x0C8000`.

## Soft keys on Lookout screens

The three keys directly under the screen, left to right, are MENU (the top-left key, also OK), UP, and BACK. This is the RT-950 Pro map in Ferrite: matrix row with MENU, A/B/C, BACK, and V/M, and UP on the row under the digits. Every screen, including Ferrite scan, the main menu, and the setting pickers, puts OK or MENU over the left key, UP or the move arrows over the center key, and BACK over the right key. Side keys, digits, and other hints sit on the line above those three slots. Number keys stay as shortcuts. Outside Lookout, UP and DOWN still tune the way Ferrite does.

A setting picker shows a short line under the list for the highlighted choice. Battery Save names the wake and sleep times of that level, and a standing note: a key or a signal turns the receiver fully on for 10 s, then 300/300 ms for 30 min. Scans, decoders, and TX stay on.

| Screen | Top-left | UP | BACK |
| --- | --- | --- | --- |
| Scan | Pause or Continue | Skip | Exit |
| Band view | Peak | Next | Back |
| Birdie prompt | Start | Back | Back |
| Birdie sweep | Stop | Stop | Stop |
| Birdie stop question | Stop | Keep | Keep |
| Birdie results | Add | All | Done |
| Close Call | List | Set | Back |
| Close Call hit | Save | Ignore | Cont |
| Lookout launcher | Open | Next | Home |
| More tools | Open | Next | Back |
| Spectrum | Tune | Step | Back |
| Geiger | Zero | Hold | Back |
| Sat passes | Tune | Next | Back |
| Morse trainer | Play | Back | Back |
| Tools | Go | Next | Back |
| RDS survey | Start, Stop, or Open | Next | Back |
| LoRa watch | Next | Next | Back |
| Unattended | Start or Set | Next | Back |
| Unattended, lit watch | Pause | Pause | Exit |
| Unattended summary | Restart | Exit | Exit |
| Locations | Edit, Open, or Use | Next | Back |

On a Lookout list, UP moves to the next row and DOWN moves to the previous row.

## Keys on the activity scan

| Key | What it does |
| --- | --- |
| MENU 0 4 9 | Open the Activity submenu |
| MENU 0 4 9 1 | Open Activity scan |
| MENU 0 4 9 7 | Open the GPS pages |
| MENU 0 4 9 8 | Start Close Call |
| MENU 0 4 9 9 | Open Close Call settings |
| 5 | On a GPS page, cycle GPS, map, satellites, and NMEA |
| 1 | Pause or continue. On a hit, continue resumes the scan right away |
| # or Up / Down | On a hit, skip this hit and resume the scan |
| 6 | On a hit, skip this frequency for the rest of the session. Not saved |
| 2 | Show the hit log, or return to the sweep |
| 3 | Clear the log, reset scan settings, clear the ignore list, or clear birdies, depending on the page |
| 4 | Pick a scan profile |
| 5 | Cycle band bars, busiest frequencies, and the hour view |
| * | On the band bars, tune the active slot in receive to the strongest peak. Lockouts and birdies are skipped. BACK returns to the frequency that was tuned |
| Scan WX | Off by default. On includes NOAA 162.400-162.550 in the activity scan, the band bars, and jump-to-strongest |
| Listen on hit | On by default. Scan settings, key 6. Opens the speaker on an analog hit and holds for the hang time |
| 6 | On a hit row, ignore that frequency. On the sweep, open scan settings |
| Left / Right | Change the selected scan setting |
| Up / Down | Move through a list |
| OK | Open the selected row, start a self-test or birdie search, add the selected birdie, stop a birdie sweep after BACK, or apply a profile or pack |
| 7 | On the birdie result list, add every found birdie |
| BACK | Leave a page, return from a band-bar jump to the frequency that was tuned, ask to stop a birdie sweep, or leave the scanner and put the previous frequency back |
| PTT | Refused. The scanner never transmits |
| EXIT held at power-on | Safe boot: scanner and log writes stay off |

## Before you flash

Flash `dist/lookout-bringup.ffw` first, then take two Console full-chip backups and compare their SHA-256. Flash `dist/lookout-tx.ffw` only after those two hashes match. `TESTING.md` is the order.

Keep the stock `.BTF` before the first flash. The bring-up image does not write SPI flash, so the two Console backups are taken while it is running. A bad flash is recoverable through the stock bootloader, which listens for about 200 ms at every power-on, but only if you still have the backup and the stock file.

Lookout never writes factory calibration (`0x00F000`–`0x00FFFF`) or the bootloader fonts. The backup is still required: `tools/flash.py` refuses a Ferrite-based image without one.

`flash.py` imports `btf.py`, `ffw.py`, `ferrite_link.py`, and `linkz.py`. Keep those four files in the same folder as `flash.py`. The SPI parts step needs them.

You need:

- The RT-950 Pro
- The programming cable with a CH340 serial chip (the cable sold for this radio)
- The stock `.BTF` for your radio, from Radtel's programming package. Keep it with the backup.
- A computer

Cable names:

| OS | Port |
| --- | --- |
| macOS | `/dev/cu.usbserial-*` |
| Linux | `/dev/ttyUSB*` (your user may need the `dialout` group) |
| Windows | `COMx` in Device Manager |

Install the CH340 driver if the port does not appear.

### 1. Back up the radio

Either Ferrite Console or `tools/flashdump.py` can take the whole-chip backup. Console is from [github.com/FerriteFW/console/releases](https://github.com/FerriteFW/console/releases): the macOS `.dmg`, the Linux `.AppImage`, or the Windows portable `.exe`.

With Console:

1. Turn the radio on and connect the programming cable.
2. Open Console and use Install. Console loads its read-only reader, reads the whole SPI flash, and will not continue until you save that backup. The read takes several minutes.
3. Copy the backup to a second disk. Confirm the file is 2, 4, or 8 MB and is not empty.
4. Keep the stock `.BTF` beside it.

With the cable tool, from this repository:

```sh
python3 -m pip install pyserial
python3 tools/flashdump.py auto flash.bin
python3 tools/flashdump.py --verify flash.bin auto
```

`flashdump.py` flashes the read-only reader (`dist/lookout-reader.btf`, or `tools/mkbtf.sh reader` if that file is missing), reads the whole SPI chip, and writes `marker.bin` beside the backup. `--verify` checks the file size, that calibration at `0xF000` is not blank, and that no pending update sits at `0x300000`. With a port as well, it asks a running reader for the chip CRC and compares it. The radio is left running the reader. Flash Lookout or the stock firmware afterwards.

The backup includes factory calibration. Do not edit it.

Console is Ferrite's tool. Using it to back up and to install an unofficial image is fine; the image itself is Lookout.

### 2. Flash Lookout

Flash the bring-up file first. The v9 files are the bring-up image and the TX image. SHA-256 values are listed with those files. The bring-up image writes no SPI flash and has no transmit code. The bring-up `.ffw` contains the MCU image only, so Console does not try to write SPI parts that this image cannot accept. Both MCU images stay under the radio's 948 KB limit.

The TX file is an unsigned local build. Keep `flash.py` beside `btf.py`, `ffw.py`, `ferrite_link.py`, and `linkz.py`.

With Console:

1. Open Install, then the advanced or firmware-update path.
2. Tick the option that allows an unsigned file.
3. Choose `dist/lookout-tx.ffw`.
4. Leave the radio alone until Console says it finished, then power-cycle it.

With the cable tool, from this repository, after the backup file exists:

```sh
python3 -m pip install pyserial
python3 tools/flash.py PORT dist/lookout-tx.ffw --backup backup.bin --dev-unsigned
```

Replace `PORT` with the cable name above, or `auto` if only one CH340 is plugged in. If the tool cannot reboot the radio into the bootloader, start the command and power-cycle the radio while it waits.

To rebuild the images yourself:

```sh
tools/mkbtf.sh bringup
cp target/ferrite-bringup.ffw dist/lookout-bringup.ffw
tools/mkbtf.sh bringup public
cp target/ferrite-bringup-public.ffw dist/lookout-bringup-public.ffw
tools/mkbtf.sh tx
cp target/ferrite-tx.ffw dist/lookout-tx.ffw
tools/mkbtf.sh tx public
cp target/ferrite-tx-public.ffw dist/lookout-tx-public.ffw
```

The internal image still carries Ferrite's `Ferrite terminal` mark so `flash.py` and Console recognize the file. The product name on the radio for this project is Lookout. About still follows Ferrite's unofficial-build text.

### 3. Restore stock firmware and calibration

Use the backup from step 1 and the stock `.BTF`. Do not restore from a backup of a different radio.

With Console: Back to stock, choose the backup and the stock `.BTF`.

With the cable tool:

```sh
python3 tools/flash.py PORT stock.BTF --backup backup.bin
```

That writes the stock MCU image and puts the backed-up SPI contents, including calibration, back. If the radio is not running a Ferrite-based image, build and use the restorer (`tools/mkbtf.sh restorer`) as Ferrite's Back to stock path does; Console does this for you.

After a restore, confirm the radio boots stock firmware and that a known repeater still transmits before you rely on it.

## What was tested

v7 was flashed on the radio and mostly passed. v8 was checked on the radio. v9 was flashed and passed the smoke checks. The v10 radio build was flashed and booted. v10.2 was flashed and passed the smoke checks. v10.2.1 has been tested on the build machine and has not been run on a radio.

Tested on the build machine:

- Host unit tests for the band labels, the scan profiles, the hit log, and the US transmit lock
- Host tests of the radio UI: the activity scan logs a hit, reads a tone, and refuses PTT; out-of-band PTT is refused; Extend TX stays off
- Ferrite's existing host tests, updated where Lookout's transmit lock changes the old Extend TX and emergency-frequency behavior
- The flicker budget for the activity-scan screen
- `cargo clippy` on the host crates, including the simulator, and `cargo fw-clippy --features tx`
- The bring-up image build and the transmit image build, the fast-flash check, the stack check, and the `.ffw` pack
- The reader image build used by `tools/flashdump.py`
- A synthetic log dump decoded by `tools/lookout_log.py`
- The simulator draws the sweep, the profile list, the hit log, a hit with its RSSI sparkline, band bars, the busiest list, the hour view, scan settings, the label-pack picker, the self-test, birdie search, the GPS page, the map, the satellite bars, the NMEA view, Close Call, Close Call settings, and the v5 tool screens
- `python3 tools/lookout_sync.py --self-test` checks the `radtel.v1` drop, the atomic rename, the event merge, and the KML and GPX share scrub
- Host tests of the label packs, the prefs round trip, and the ignore list

Not tested on hardware:

- Flashing, backup, verify, and restore on a real RT-950 Pro
- Whether the 15 ms fast pass, the learned noise floor, and the priority looks actually stop on a real carrier
- The self-test items, birdie search, safe boot, the ignore list, and battery-aware scanning on a real radio
- Whether the Bradley, CA labels match what a radio near Bradley, CA actually hears
- Whether each scanned service opens the squelch, and whether CTCSS/DCS and DTMF are read correctly on the air
- AM airband receive on the BK4829
- 700/800 MHz receive
- 1.25 m transmit, and HF transmit on 17–10 m
- Log persistence across a real power cycle, and cable export of a live log
- Current draw and receive performance while the scanner runs
- GPS fix, the map, satellite bars, NMEA, and GPS logging on a real ATGM336H
- Close Call lock on the frequency counter, the 6 m fast pass, and the alert beep on a real radio
- The Bluetooth module's AT query replies. This build does not scan for nearby Bluetooth devices.

Until those checks are done, keep the backup, use a dummy load for any transmit test, and do not treat a scanner label as proof of what service is on the channel.

## Risks

- v7, v8, v9, the v10 radio build, and v10.2 were flashed on a radio. v10.2.1 has not. A firmware bug can still leave the radio unable to boot until you restore stock through the bootloader.
- `flashdump.py` leaves the radio running the read-only reader. Flash Lookout or stock firmware before you expect the radio to transmit or scan.
- The scanner can sit on public-safety, marine, and airband channels. Listening rules are yours. Lookout will not transmit there.
- A scanner label is a band-plan guess. It is not a decode, and it is not a license to transmit.
- 121.5, 243, and 406 MHz no longer offer Ferrite's double-PTT transmit path.
- Region and Extend TX no longer change which bands transmit.
- The log holds 80 frequencies, not every carrier the free SPI region could store. A full log drops the quietest, oldest row.
- The nested stack check passes with 56 bytes to spare on the bring-up image and 2,012 bytes on the TX image. A later change that puts the hit rows or the v5 survey rows back on the UI task's stack will fail that check.
- Prefs live in two checksummed copies at `0x0DE000` and `0x0DF000`. A failed write leaves the other copy. The event ring is at `0x0D6000`. User locations use `0x0D2000` and `0x0D4000`. Calibration is separate.
- Safe boot depends on EXIT being held through the logo. A keypad that is not scanned until after boot would miss it.
- Birdie search with the antenna still connected can mark a real station as a birdie. Clear the birdie list if that happens.
- Label packs are best-effort public lists. A wrong or stale label is possible.

## Lookout v5 tools

Key 8 on the activity scan. Every tool is receive only. PTT still shows `receive only`.

**RDS survey.** The SI4732 already decodes FM RDS. The survey walks 88.1 to 107.9 MHz in 200 kHz steps, and on a station above the floor it waits for the station name (PS), radio text, PI and PTY. Each station is logged with a GPS stamp when GPS logging is on and there is a fix. The ring keeps PS, PI, PTY and the HD flag. The first 18 characters of radio text are kept in RAM for the station page and the cable export of the current survey. The drive-around estimate keeps the newest 16 readings.

**HD Radio hint.** After each strong station the survey reads SI4732 RSSI about 150 kHz below and above the carrier and compares those readings with the noise floor. Both sidebands above the floor, and weaker than the carrier, set `HD likely`. The SI4732 reports one channel RSSI after its FM filter. It is not a spectrum analyser. An adjacent station, multipath, or the chip AGC can raise the sideband reading. Treat the flag as a hint, not a decode. It has not been checked on a radio. The simulator plants a sideband on 100.5 so the flag can be seen.

**GPS stamps.** Hits, Close Call, APRS, SAME, the RDS survey, triangulation, bearings, DSC activity and 900 MHz bursts carry the fix when GPS logging is on. `tools/lookout_log.py` writes CSV, JSON, KML and GPX. `tools/lookout_view.html` plots stamped hits on a local sketch.

**Triangulation.** Pick a frequency and log RSSI with a GPS fix as you move. The radio shows a weighted centroid, an error radius, the reading count, and how many of eight directions have a reading. This is a rough centre. Body shielding, reflections, and a short drive make the radius large. Near the target, use an attenuator or tune slightly off frequency so the receiver is not overloaded. A handheld Yagi bearing records the heading from Left/Right, or you can set it by hand, sweeps for peak RSSI, and intersects two bearings. Export the track with the log tools.

**DSC watch.** Channel 70, 156.525 MHz. The BK4829 FSK modems are 1200/1800 and 1200/2400 Hz. DSC uses 1300/2100 Hz, so that modem path cannot decode it. Ferrite's `udsc` decoder is in the tree and is left out of the radio image. The watch logs channel activity with an alert. It does not show MMSI, category, distress or position. Lookout never transmits on marine channels.

**Repeater save.** The newest log hit that sits on a usual US repeater output can be saved to a free memory. The standard offset is applied, and the tone from the hit is stored. If the hit has no tone, the screen and the toast say `no tone heard`, and the memory is saved receive-only. A transmit frequency outside the US amateur bands is also saved receive-only. The bring-up image refuses the flash write.

**Overnight watch.** OK turns the screen off and keeps the activity scan logging. Any key opens the morning summary: log rows, DSC alerts, and 900 MHz bursts.

**LoRa watch.** 906.875 MHz is inside the BK4829 receive range of 756–1300 MHz, so the watch is not skipped. The analog path at 900 MHz is untested on this radio. The self-test now also asks for an RSSI reading at 906.875. The watch logs bursts only. It does not decode Meshtastic.

**Console drop.** `tools/lookout_sync.py` reads the activity log and the event ring over the cable and writes `radtel.v1` JSON. The default path is `/var/lib/piconsole/cache/radtel_events.json`. The write is a temp file in that directory, then a rename. A status file `radtel_status.json` is written beside it. The schema is `docs/lookout-json-schema.md`. A sample with placeholder coordinates is `tools/fixtures/radtel_events.sample.json`. The pull is read-only: it does not write flash or config, and it does not key the transmitter. There is no root udev rule. A user systemd path unit watches `/dev/serial/by-id/*1a86*7523*` and runs the pull when that cable appears. If the serial device needs the dialout group, the one-time root command is `sudo usermod -aG dialout "$USER"`. This repository does not run that command, and it does not touch a Pi.

Channel scans use Ferrite 0.9.21 dual scan (MENU 0 1 6) when the list spans both bands. The activity scanner stays a range scan: dual scan is a channel-list walk, and a range sweep does not fit that list.

## License

Lookout is a changed work based on Ferrite. The Ferrite code remains under the [PolyForm Noncommercial License 1.0.0](LICENSE.md). Keep `LICENSE.md` and the Required Notice with any copy.

Copyright of the Ferrite work: 2026 Alex Harvey.

Third-party parts keep their own licenses: [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).

Ferrite's names and logo stay with Ferrite: [TRADEMARKS.md](TRADEMARKS.md).

Building Ferrite itself is described in [DEVELOPING.md](DEVELOPING.md). The user guide for the unchanged radio features is the [Ferrite manual](https://ferritefw.dev/manual/).
