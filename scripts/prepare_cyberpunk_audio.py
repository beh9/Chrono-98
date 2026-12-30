#!/usr/bin/env python3
"""Rebuild the nine alerts and button sounds from public SoundDB SFX previews."""

import argparse
from hashlib import sha256
from pathlib import Path
import subprocess
import tempfile
from urllib.request import Request, urlopen


DESTINATION = Path(__file__).resolve().parents[1] / "assets/cyberpunk/audio"
# SoundDB ID, output stem, in/out points (ms), gain (dB), attack/release (ms).
# Keep the concluding phrase of the ringtone, including its natural decay.
CLIPS = (
    (169896866, "incoming_call", 12920, 16100, 8, 14, 120),
    (589255269, "new_message", 0, 680, -11, 1, 15),
    (980622013, "elevator", 0, 1740, -4, 2, 30),
    (522533917, "hack_complete", 0, 840, 14, 1, 30),
    (964457908, "new_quest", 0, 3170, 4, 2, 100),
    (696094940, "quest_complete", 0, 4500, -4, 2, 100),
    (142422666, "select", 0, 30, 10, 0.5, 2),
    (698798840, "confirm", 12, 117, -4, 0.5, 3),
    (951409263, "back", 0, 127, 0, 0.5, 6),
)

# Hashes refer to the original .ogg files, before any edits.
SHA256 = {
    169896866: "edc2d8353f0ad8e07f50202a4c62bf8220327d65d490915e2c66263ff492c24a",
    589255269: "b7602d9742d86c9e102cae0fee0102d14b9883bd786ea841501858aec0ffb50c",
    980622013: "7182ee566e45a67bb983e8318c6aa067a253016ffd35dee70a75ed1f2ce1b5bb",
    522533917: "0adfc5466b4eb1af0b110d6069d1409916ecd936548ae649f0b2e1d5ef7f4d5c",
    964457908: "e04ea92ec8e53014e3ea726ddef738f48a7caa04d2844147b254566bf1dbf910",
    696094940: "825b83f6b22bbd13cebb05d56b0b1644e3ae634b17594f80c9b5c8b1eb178996",
    142422666: "7e84fabec9c29a4a0e8e08205a7cb717f7b7303c5d34e5443dfd0971ab78e9c2",
    698798840: "145356a4df45e865656a446c095e82d4b3666275ebb81663c13216de2d2d9a25",
    951409263: "4f7cc60b3f7ce185a2c1ebd094b751cbad2612c2440a94769e1cb11cb62523ec",
}


def prepare(source, target, start, end, gain, attack, release):
    # The previews were encoded from 16 kHz mono. Use whole sample positions
    # so the edge fades reach zero without changing the pitch or tempo.
    frames = (end - start) * 16
    filters = [
        "aresample=16000",
        f"atrim=start_sample={start * 16}:end_sample={end * 16}",
        "asetpts=PTS-STARTPTS",
        f"volume={gain}dB",
        f"afade=t=in:ns={int(attack * 16)}:curve=hsin",
        f"afade=t=out:ss={frames - release * 16 - 1}:ns={release * 16}:curve=hsin",
    ]
    subprocess.run(
        ["ffmpeg", "-v", "error", "-i", "pipe:0", "-af", ",".join(filters),
         "-map_metadata", "-1", "-fflags", "+bitexact", "-sample_fmt", "s16",
         "-c:a", "flac", "-compression_level", "12", "-metadata_header_padding", "0",
         str(target)],
        input=source, check=True,
    )
    pcm = subprocess.check_output(
        ["ffmpeg", "-v", "error", "-i", str(target), "-f", "s16le", "pipe:1"]
    )
    if len(pcm) != frames * 2 or pcm[:2] != b"\0\0" or pcm[-2:] != b"\0\0":
        raise ValueError(f"Unexpected duration or nonzero edge in {target.name}")


def read_preview(sound_id, source_dir, digest):
    if source_dir:
        source = (source_dir / f"{sound_id}.ogg").read_bytes()
    else:
        request = Request(
            f"https://static.zhincore.eu/cp/sfx/{sound_id}.ogg",
            headers={"User-Agent": "Chrono-98/0.1 (SoundDB audio preparation)"},
        )
        with urlopen(request, timeout=30) as r:
            source = r.read()
    if sha256(source).hexdigest() != digest:
        raise ValueError(f"SoundDB preview {sound_id} has changed")
    return source


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, help="Local directory of SoundDB <id>.ogg files")
    parser.add_argument("--output", type=Path, default=DESTINATION)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        staged = Path(temp)
        for sound_id, name, *edits in CLIPS:
            source = read_preview(sound_id, args.source, SHA256[sound_id])
            prepare(source, staged / f"{name}.flac", *edits)
        args.output.mkdir(parents=True, exist_ok=True)
        for path in staged.iterdir():
            (args.output / path.name).write_bytes(path.read_bytes())


if __name__ == "__main__":
    main()
