#!/usr/bin/env python3
"""Encode the desktop voice kit's sound clips (voices/refs/sfx_*.s16le, 24 kHz mono s16)
as IMA ADPCM (4 bits/sample, ~1/4 the size) for the Android APK.

File layout (little endian): b"LADP", u32 sample_rate, u32 sample_count, i16 first_sample,
u8 first_index, u8 reserved, then 4-bit codes, low nibble first. Decoded by
android/app/src/com/kokannadian/lillith/voice/SoundBank.java (same tables).
usage: sfx-encode.py SRC_DIR DST_DIR
"""
import glob, os, struct, sys

STEP = [7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80,
        88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598,
        658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327,
        3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289,
        16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767]
INDEX = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8]


def encode(pcm):
    pred, index = int(pcm[0]), 0
    first = (pred, index)
    codes = []
    for s in pcm[1:]:
        step = STEP[index]
        diff = int(s) - pred
        code = 0
        if diff < 0:
            code = 8
            diff = -diff
        t = step
        if diff >= t:
            code |= 4; diff -= t
        t >>= 1
        if diff >= t:
            code |= 2; diff -= t
        t >>= 1
        if diff >= t:
            code |= 1
        # decoder-side update keeps encoder and decoder in sync
        step = STEP[index]
        d = step >> 3
        if code & 4: d += step
        if code & 2: d += step >> 1
        if code & 1: d += step >> 2
        pred = pred - d if code & 8 else pred + d
        pred = max(-32768, min(32767, pred))
        index = max(0, min(88, index + INDEX[code]))
        codes.append(code)
    out = bytearray()
    for i in range(0, len(codes), 2):
        lo = codes[i]
        hi = codes[i + 1] if i + 1 < len(codes) else 0
        out.append(lo | (hi << 4))
    return struct.pack("<4sIIhBB", b"LADP", 24000, len(pcm), first[0], first[1], 0) + bytes(out)


def main():
    src, dst = sys.argv[1], sys.argv[2]
    os.makedirs(dst, exist_ok=True)
    n = 0
    for f in sorted(glob.glob(os.path.join(src, "sfx_*.s16le"))):
        raw = open(f, "rb").read()
        pcm = struct.unpack("<%dh" % (len(raw) // 2), raw)
        name = os.path.basename(f)[:-len(".s16le")] + ".adpcm"
        open(os.path.join(dst, name), "wb").write(encode(pcm))
        n += 1
    print("encoded", n, "sound clips")


if __name__ == "__main__":
    main()
