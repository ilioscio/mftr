"""Contact sheets of spectrograms, for people (and machines) who check sounds by eye.

    mftr-tools sfx wav --out DIR [--filter TEXT]
    python tools/audio/spectro.py DIR OUT.png [--filter TEXT] [--seconds 1.5]

Each cell: the waveform above, below it 50 Hz to 18 kHz on a log scale, 70 dB of range, all at one
time scale. A hit is a bright vertical edge with a fading skirt; a beep is a lone thin line.
Needs numpy and Pillow.
"""
import argparse
import pathlib
import wave

import numpy as np
from PIL import Image, ImageDraw

W, H, WAVE, PAD = 300, 150, 28, 16


def load(path):
    with wave.open(str(path)) as f:
        rate, ch = f.getframerate(), f.getnchannels()
        x = np.frombuffer(f.readframes(f.getnframes()), "<i2").astype(np.float32) / 32768
    return rate, x.reshape(-1, ch).mean(axis=1)


def colors(v):
    """0..1 to a dark-to-hot ramp."""
    stops = np.array([[8, 8, 20], [50, 20, 90], [150, 35, 100], [235, 100, 50], [255, 220, 120], [255, 255, 240]], float)
    p = np.clip(v, 0, 1) * (len(stops) - 1)
    i = np.minimum(p.astype(int), len(stops) - 2)
    f = (p - i)[..., None]
    return (stops[i] * (1 - f) + stops[i + 1] * f).astype(np.uint8)


def cell(path, seconds):
    rate, x = load(path)
    n = 2048 if rate > 30000 else 1024
    t = np.arange(W) / W * seconds * rate
    pad = np.concatenate([np.zeros(n // 2), x, np.zeros(int(seconds * rate) + n)])
    frames = np.stack([pad[int(a):int(a) + n] for a in t]) * np.hanning(n)
    spec = np.abs(np.fft.rfft(frames, axis=1)) ** 2
    f = 50 * (18000 / 50) ** (1 - np.arange(H) / H)
    bins = np.clip(f / rate * n, 0, n // 2).astype(int)
    db = 10 * np.log10(spec[:, bins].T + 1e-9)
    db[f > rate / 2] = -200
    img = Image.fromarray(colors((db - db.max() + 70) / 70))
    out = Image.new("RGB", (W, H + WAVE + PAD), (18, 18, 24))
    out.paste(img, (0, WAVE + PAD))
    d = ImageDraw.Draw(out)
    for c in range(W):
        s = x[int(t[c]):int(t[c] + seconds * rate / W)]
        if len(s):
            m = np.abs(s).max() * WAVE / 2
            d.line([(c, PAD + WAVE / 2 - m), (c, PAD + WAVE / 2 + m)], fill=(120, 190, 255))
    for hz in (100, 1000, 10000):
        y = WAVE + PAD + int(H * (1 - np.log(hz / 50) / np.log(18000 / 50)))
        d.line([(0, y), (6, y)], fill=(255, 255, 255))
    for k in np.arange(0.25, seconds, 0.25):
        c = int(k / seconds * W)
        d.line([(c, WAVE + PAD), (c, WAVE + PAD + (6 if k % 1 else 14))], fill=(255, 255, 255))
    d.text((3, 2), f"{path.parent.name}/{path.stem}  {len(x) / rate:.2f}s", fill=(230, 230, 230))
    return out


def main():
    a = argparse.ArgumentParser()
    a.add_argument("dir")
    a.add_argument("out")
    a.add_argument("--filter", default="")
    a.add_argument("--seconds", type=float, default=1.5)
    a.add_argument("--columns", type=int, default=5)
    a = a.parse_args()
    files = [p for p in sorted(pathlib.Path(a.dir).rglob("*.wav")) if a.filter in p.as_posix()]
    cells = [cell(p, a.seconds) for p in files]
    if not cells:
        raise SystemExit("no sounds")
    cw, ch = W + 6, H + WAVE + PAD + 6
    sheet = Image.new("RGB", (cw * a.columns, ch * -(-len(cells) // a.columns)), (40, 40, 48))
    for i, c in enumerate(cells):
        sheet.paste(c, (i % a.columns * cw, i // a.columns * ch))
    sheet.save(a.out)
    print(len(cells), "sounds ->", a.out)


main()
