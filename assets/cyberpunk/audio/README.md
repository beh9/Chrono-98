# Cyberpunk 2077 recordings

These clips come from the [Cyberpunk 2077 SoundDB](https://sounddb.redmodding.org/sfx) maintained by Zhincore and the Red Modding community. The game audio is by CD PROJEKT RED. See [Third-party material](../../../THIRD_PARTY.md) for licensing information.

## Alerts and button clicks

| In Chrono-98 | SoundDB event | Sound ID | Length |
| --- | --- | --- | ---: |
| Incoming Call | `ui_phone_incoming_call` | [169896866](https://sounddb.redmodding.org/sfx/169896866) | 3.180 s |
| New Message | `ui_phone_sms` | [589255269](https://sounddb.redmodding.org/sfx/589255269) | 0.680 s |
| Elevator Chime | `ui_elevator_calling` | [980622013](https://sounddb.redmodding.org/sfx/980622013) | 1.740 s |
| Hack Complete | `ui_hacking_access_granted` | [522533917](https://sounddb.redmodding.org/sfx/522533917) | 0.840 s |
| New Quest | `ui_jingle_quest_new` | [964457908](https://sounddb.redmodding.org/sfx/964457908) | 3.170 s |
| Quest Complete | `ui_jingle_quest_success` | [696094940](https://sounddb.redmodding.org/sfx/696094940) | 4.500 s |
| Select | `ui_menu_mouse_click` | [142422666](https://sounddb.redmodding.org/sfx/142422666) | 30 ms |
| Confirm | `ui_menu_onpress` | [698798840](https://sounddb.redmodding.org/sfx/698798840) | 105 ms |
| Back | `ui_generic_set_04_negative` | [951409263](https://sounddb.redmodding.org/sfx/951409263) | 127 ms |

The files contain 16 kHz mono audio decoded from SoundDB's Opus previews. Incoming Call keeps the last complete ring and its natural decay. Each clip is trimmed, level matched within its group and faded at both edges, then stored as 16-bit FLAC. The player adds 1.25 seconds of silence between alert repetitions. Previews and individual clicks have no added silence at the end.

## Seconds ticks

| In Chrono-98 | SoundDB event | Sound ID | Strokes |
| --- | --- | --- | --- |
| Wall clock | `q201_sc_06_clock_ticking_loop` | [986538823](https://sounddb.redmodding.org/sfx/986538823) | Two alternating 175 ms strokes |
| Circuit tick | `ui_hacking_qh_hover` | [144776352](https://sounddb.redmodding.org/sfx/144776352) | 26 ms |
| Digital pulse | `ui_menu_hover` | [435721760](https://sounddb.redmodding.org/sfx/435721760) | 68 ms |

Each stroke is filtered, faded and padded with silence to one second. The resulting mono FLACs repeat at 16,000 samples per second.

## Rebuild the clips

The files are embedded in Chrono-98. Running and building the app use no network audio. To reproduce the assets separately with Python 3 and FFmpeg, run

```sh
python3 scripts/prepare_cyberpunk_audio.py --output /tmp/chrono-98-cyberpunk
```

The [alert and click script](../../../scripts/prepare_cyberpunk_audio.py) verifies each download against its source hash and checks the decoded length and fades. Omitting `--output` replaces the nine alert and click clips here.

To recreate all six ticks, including the [Ruthless.com strokes](../../ruthless/audio/README.md#seconds-ticks), use the [tick script](../../../scripts/prepare_ticks.py) with the full Ruthless.com game ZIP.

```sh
python3 scripts/prepare_ticks.py /path/to/full-game.zip --output /tmp/chrono-98-ticks
```

Both scripts accept `--source` with a directory of the original `<id>.ogg` files for an offline rebuild. Omitting `--output` from the tick script writes the six files into their respective audio folders under `assets/`.
