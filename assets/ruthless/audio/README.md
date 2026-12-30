# Ruthless.com sound bank

The full Ruthless.com game archive contains recordings in its `sound/` tree. The loose 132-byte WAV files in the smaller installation are placeholders. See [Third-party material](../../../THIRD_PARTY.md) for licensing information.

The pair for each corporation comes from its original `sting.wav` (Signature) and `bad sting.wav` (Warning). Clockwork uses the Clocks bank and Industry uses Heavy. The title cue comes from `theme/ruthless sting.wav`. All 17 cues retain the source's 22,050 Hz, 16-bit stereo PCM in lossless FLAC. The button click is the unmodified 8-bit mono `effects/mouseUp.wav`.

The Rust binary embeds these files. Rebuilding the bank is optional and requires Python 3, FFmpeg and the full game ZIP. From the project root, run

```sh
python3 scripts/prepare_ruthless_audio.py /path/to/full-game.zip
```

The script restores the WAV bytes, checks each FLAC against the original decoded PCM and writes the bank here. Use `--output /path/to/directory` to compare a fresh conversion without overwriting the project files.

## Seconds ticks

The three clock sounds use short percussive excerpts from the full archive. Paths are relative to `sound/`.

| In Chrono-98 | Source | Excerpt |
| --- | --- | --- |
| Clockwork tick | `clocks/Clocks well.wav` and `clocks/Clocks terrible.wav` | Alternating strokes at 1833–1900 ms and 4578–4640 ms |
| Techno tap | `techno/Techno excellent.wav` | 12–88 ms |
| Brass click | `effects/mouseUp.wav` | 83–166 ms |

The [tick script](../../../scripts/prepare_ticks.py) filters and fades each stroke, then pads it to one second in a 16 kHz mono FLAC. See the [rebuild instructions](../../cyberpunk/audio/README.md#rebuild-the-clips) for the six ticks from both games.
