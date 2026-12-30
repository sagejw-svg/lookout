# Lookout JSON schema `radtel.v1`

`tools/lookout_sync.py` writes one JSON object for the console. The console can merge these events with AIS, ADS-B and SDR rows by `id`, `freq_hz`, time and position.

The writer is read-only toward the radio. It reads the activity log and the event ring. It does not write flash or config, and it does not key the transmitter.

Default drop path: `/var/lib/piconsole/cache/radtel_events.json`. The write goes to a temp file in that same directory, then a rename.

A sample with placeholder coordinates is `tools/fixtures/radtel_events.sample.json`. Those coordinates are `0.0`, `0.0`. They are not a real position.

## Top level

| Field | Type | Meaning |
| --- | --- | --- |
| `schema` | string | Always `radtel.v1`. |
| `generated_at` | string | Sync time, ISO-8601 with offset. |
| `source` | object | Who produced the file. |
| `source.fw` | string | Firmware version string from the radio. Empty for a dump. |
| `source.serial_id` | string | The radio callsign from INFO, the same call APRS and CW ID use. Default `NOCALL` when the callsign is empty. A dump uses `NOCALL`. |
| `events` | array | Newest first. At most 2000 items. |

## Event

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | string | Stable across syncs. A log hit is `{serial_id}:{freq_hz}`. A ring event is `{serial_id}:ring:{seq}:{kind}:{freq_hz}`. |
| `freq_hz` | integer | Frequency in hertz. |
| `label` | string | Short band label: `NOAA`, `Marine`, `2 m`, `1.25 m`, `70 cm`, `Air`, `FM broadcast`, `900 MHz`, or `Other`. |
| `rssi_dbm` | integer or null | Peak RSSI in dBm for a log hit. Ring events store the radio's RSSI number, which for FM RDS is the SI4732 reading, not dBm. |
| `tone` | string or null | CTCSS as hertz with one decimal, for example `100.0`. DCS as `D023N` or `D023I`. Null when none was heard. |
| `dtmf` | string | DTMF digits from the log hit. Empty when none. |
| `first_seen` | string or null | ISO-8601 with offset when the radio clock minute is known. The date is the sync date. Null when the radio has no clock. |
| `last_seen` | string or null | Same rule as `first_seen`, for the latest hearing. |
| `count` | integer | Times this log frequency was heard. Ring events use 1. |
| `open_s` | integer | Seconds this log frequency has been open, summed across sessions. Ring events use 0. |
| `rssi_hist` | array of integers | Up to 8 RSSI samples, oldest first. Empty samples are omitted. |
| `lat` | number or null | Latitude in degrees. Null without a GPS stamp. |
| `lon` | number or null | Longitude in degrees. Null without a GPS stamp. |
| `gps_time` | string or null | `last_seen` when the event has a GPS stamp. Null otherwise. The log does not store a separate fix time. |
| `tags` | array of strings | Zero or more of `CLOSE_CALL`, `SAME`, `APRS`, `CW_ID`, `RDS`, `HD`, `DSC`, `TRI`. A 900 MHz burst is kept with `extra.kind` 12 and no tag. |
| `location` | string | Active location name when the hit was logged. Omitted when no location was selected. |
| `extra` | object | Optional. Present when the writer has fields that are not in the table above. |

## `extra`

| Field | Type | Meaning |
| --- | --- | --- |
| `boot_first_s` | integer | Log hit first heard, seconds since the radio boot. |
| `boot_last_s` | integer | Log hit last heard, seconds since the radio boot. |
| `boot_s` | integer | Ring event time, seconds since the radio boot. |
| `seq` | integer | Ring sequence number. |
| `kind` | integer | Ring kind: 1 hit, 2 close call, 3 SAME, 4 APRS, 5 CW, 6 counter, 7 RDS, 8 RDS name tail, 9 triangulation, 10 bearing, 11 DSC activity, 12 900 MHz burst. |
| `pi` | integer | RDS PI, on an RDS event. |
| `pty` | integer | RDS programme type, on an RDS event. |
| `ps` | string | First four characters of the RDS station name stored in the ring, or the live survey name. |
| `ps_tail` | string | Last four characters of the RDS station name, on a ring kind 8 event. |
| `rt` | string | RDS radio text from the live survey, when that row was read. |
| `survey_index` | integer | Live survey row, 0 to 11. |
| `heading` | integer | Yagi bearing in degrees, on a bearing event. |

`HD` means the survey raised the HD hint. The SI4732 reading is not a decode.

`DSC` means activity on 156.525 MHz. This build does not decode MMSI, category, distress or position.

A 900 MHz burst is kept with `extra.kind` 12. It is not given one of the tags above.

A live RDS survey row uses id `{serial_id}:rds:{freq_hz}` and may carry `extra.rt`.

When the same drop file is written again, events are merged by `id`. The new pull replaces a matching id. The file keeps the newest 2000.

## Status file

`radtel_status.json`, written beside the events file:

| Field | Type | Meaning |
| --- | --- | --- |
| `schema` | string | Always `radtel_status.v1`. |
| `connected` | boolean | True when the last pull read the radio. |
| `last_sync` | string | ISO-8601 with offset. |
| `fw` | string | Firmware version, or empty. |
| `events_total` | integer | Events written on the last successful pull. |
| `error` | string or null | Error text, or null. |

## Plug-in pull

No root udev rule is shipped. A user systemd path unit watches `/dev/serial/by-id/` for a name containing `1a86` and `7523` and starts `tools/lookout_sync.py --watch`.

Sample units: `tools/systemd/user/lookout-sync.path` and `tools/systemd/user/lookout-sync.service`.

```sh
mkdir -p ~/.config/systemd/user
cp tools/systemd/user/lookout-sync.path tools/systemd/user/lookout-sync.service ~/.config/systemd/user/
# Edit ExecStart so it points at this checkout, and at a drop path this user can write.
systemctl --user daemon-reload
systemctl --user enable --now lookout-sync.path
```

The drop directory must be writable by the console user. If `/var/lib/piconsole/cache` is not, pass `--out` to a path that is.

If the user cannot open the serial device, the one-time root command is:

```sh
sudo usermod -aG dialout "$USER"
```

Log out and back in after that. This repository does not run that command, and it does not touch a Pi.
