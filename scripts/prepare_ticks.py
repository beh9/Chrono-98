#!/usr/bin/env python3
"""Build the six clock sounds from SoundDB effects and a Ruthless.com ZIP."""

import argparse
from pathlib import Path
import subprocess
import tempfile
import zipfile

from prepare_cyberpunk_audio import read_preview
from prepare_ruthless_audio import read_sound

ASSETS = Path(__file__).resolve().parents[1] / "assets"
PREVIEWS = {
    986538823: "f9ad8163cb741bc3e6c118d4606ea3f34193b93f9e3927d36183a199bc217137",
    144776352: "6ada8cb8ead23267ab8a3a369033b013d9cdd601c768635a42a9dc2f67b3480e",
    435721760: "c9acc279b0ca2763d943b8e444d69464f65b7237cdd6450b433be57bbfcf8527",
}

# Each beat is a source, in/out (ms), gain (dB), fades (ms) and band edges (Hz).
# Preserve the slightly different strokes of a mechanical clock. Only the short
# percussive attacks of the corporation cues are used.
CYCLES = {
    "cyberpunk/audio/tick_wall.flac": [
        (986538823, 973, 1148, -5.5, 3, 40, 190, 5400),
        (986538823, 1973, 2148, -5.5, 3, 40, 190, 5400),
    ],
    "cyberpunk/audio/tick_circuit.flac": [(144776352, 0, 26, 12, 1, 8, 260, 6200)],
    "cyberpunk/audio/tick_pulse.flac": [(435721760, 0, 68, 22, 2, 25, 170, 4600)],
    "ruthless/audio/tick_clockwork.flac": [
        ("clocks/Clocks well.wav", 1833, 1900, -8, 4, 44, 1500, 5200),
        ("clocks/Clocks terrible.wav", 4578, 4640, -5, 3, 42, 1400, 5500),
    ],
    "ruthless/audio/tick_techno.flac": [
        ("techno/Techno excellent.wav", 12, 88, -10, 4, 57, 900, 5000),
    ],
    "ruthless/audio/tick_brass.flac": [
        ("effects/mouseUp.wav", 83, 166, -8.5, 4, 37, 540, 5300),
    ],
}


def beat(source, start, end, gain, attack, release, low, high):
    frames = (end - start) * 16
    filters = [
        "aresample=16000",
        f"atrim=start_sample={start * 16}:end_sample={end * 16}",
        "asetpts=PTS-STARTPTS",
        f"highpass=f={low}", f"lowpass=f={high}", f"volume={gain}dB",
        f"afade=t=in:ns={attack * 16}:curve=hsin",
        f"afade=t=out:ss={frames - release * 16 - 1}:ns={release * 16}:curve=hsin",
    ]
    pcm = subprocess.check_output(
        ["ffmpeg", "-v", "error", "-i", "pipe:0", "-ac", "1", "-af", ",".join(filters),
         "-f", "s16le", "pipe:1"], input=source,
    )
    if len(pcm) != frames * 2 or pcm[:2] != b"\0\0" or pcm[-2:] != b"\0\0":
        raise ValueError("Unexpected duration or nonzero edge in tick")
    # Pad to a whole second, including the stroke. FLAC compresses silence.
    return pcm.ljust(16_000 * 2, b"\0")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="Full game ZIP containing sound/")
    parser.add_argument("--source", type=Path, help="Local directory of SoundDB <id>.ogg files")
    parser.add_argument("--output", type=Path, default=ASSETS, help="Root of the assets tree")
    args = parser.parse_args()
    previews = {i: read_preview(i, args.source, digest) for i, digest in PREVIEWS.items()}
    with zipfile.ZipFile(args.archive) as archive, tempfile.TemporaryDirectory() as temp:
        for name, beats in CYCLES.items():
            pcm = b"".join(
                beat(previews[key] if key in previews else read_sound(archive, key), *edits)
                for key, *edits in beats
            )
            subprocess.run(
                ["ffmpeg", "-v", "error", "-f", "s16le", "-ar", "16000", "-ac", "1",
                 "-i", "pipe:0", "-fflags", "+bitexact", "-c:a", "flac",
                 "-compression_level", "12", "-metadata_header_padding", "0",
                 str(Path(temp) / Path(name).name)],
                input=pcm, check=True,
            )
        for name in CYCLES:
            target = args.output / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes((Path(temp) / target.name).read_bytes())


if __name__ == "__main__":
    main()
