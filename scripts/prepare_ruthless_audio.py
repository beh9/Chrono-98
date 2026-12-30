#!/usr/bin/env python3
"""Rebuild the embedded audio from a full Ruthless.com game ZIP using FFmpeg."""

import argparse
import io
from pathlib import Path
import subprocess
import tempfile
import wave
import zipfile


DESTINATION = Path(__file__).resolve().parents[1] / "assets/ruthless/audio"
SOUND_BANKS = ("clocks", "techno", "fire", "organic", "medieval", "heavy", "evil", "startup")


def read_sound(archive, name):
    # Only read the known samples. Ignore the archive's top-level directory.
    paths = [
        path for path in archive.namelist()
        if ("/" + path.lower()).endswith("/sound/" + name.lower())
    ]
    if len(paths) != 1:
        raise ValueError(f"Expected one sound/{name} in the full game ZIP")
    raw = archive.read(paths[0])
    if raw.startswith(b"RIFF"):
        return raw
    # The stings store a rolling sum of four bytes (one stereo PCM frame).
    # Removing the previous sum drops all but the entering and leaving bytes.
    wav = bytearray(b"RIFF")
    for i in range(4, len(raw)):
        wav.append((raw[i] - raw[i - 1] + wav[-4]) % 256)
    return bytes(wav)


def write_sting(wav, target):
    with wave.open(io.BytesIO(wav)) as source:
        if source.getparams()[:3] != (2, 2, 22050) or source.getnframes() < 22050:
            raise ValueError(f"{target.stem} needs the full 16-bit stereo recording")
        pcm = source.readframes(source.getnframes())
    subprocess.run(
        ["ffmpeg", "-v", "error", "-i", "pipe:0", "-map_metadata", "-1",
         "-fflags", "+bitexact", "-c:a", "flac", "-compression_level", "12",
         "-metadata_header_padding", "0", str(target)],
        input=wav, check=True,
    )
    restored = subprocess.check_output(
        ["ffmpeg", "-v", "error", "-i", str(target), "-f", "s16le", "pipe:1"]
    )
    if restored != pcm:
        raise ValueError(f"Lossless round trip failed for {target.name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="Full game ZIP containing sound/")
    parser.add_argument("--output", type=Path, default=DESTINATION)
    args = parser.parse_args()
    with zipfile.ZipFile(args.archive) as archive, tempfile.TemporaryDirectory() as temp:
        staged = Path(temp)
        for bank in SOUND_BANKS:
            for suffix, tag in [("sting", ""), ("bad sting", "_bad")]:
                wav = read_sound(archive, f"{bank}/{bank} {suffix}.wav")
                write_sting(wav, staged / f"{bank}{tag}.flac")
        write_sting(read_sound(archive, "theme/ruthless sting.wav"), staged / "ruthless.flac")
        (staged / "mouse_up.wav").write_bytes(read_sound(archive, "effects/mouseUp.wav"))
        args.output.mkdir(parents=True, exist_ok=True)
        for path in staged.iterdir():
            (args.output / path.name).write_bytes(path.read_bytes())


if __name__ == "__main__":
    main()
