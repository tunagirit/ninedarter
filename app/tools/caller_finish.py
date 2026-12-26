#!/usr/bin/env python3
"""Finishes the raw takes of the recorded caller: cuts the silence, sets the loudness and adds a small hall.
  python3 app/tools/caller_finish.py <folder with raw .mp3> <folder for the clips, e.g. caller/en>
Needs numpy and ffmpeg. The names are those of `node app/tools/caller.mjs list`: 26.mp3, match.mp3, ..."""
import subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import numpy as np

SR = 44100
LEVEL = {'game-shot': 4200, 'match': 4300, 'no-score': 3000, 'bust': 3200, 'draw': 3200, 'require': 3100}


def level(name):
    """The higher the score, the louder"""
    if name in LEVEL: return LEVEL[name]
    if name.startswith('left-'): return 3100
    if name[:4] in ('leg-', 'set-'): return LEVEL['game-shot']
    n = int(name)
    return 3000 + n * 2.5 if n < 100 else 3900 + (n - 100) * 7.5


def read(f):
    p = subprocess.run(['ffmpeg', '-v', 'error', '-i', f, '-f', 's16le', '-ac', '1', '-ar', str(SR), '-'], capture_output=True, check=True)
    return np.frombuffer(p.stdout, np.int16).astype(float)


def clean(x, rms):
    g = np.where(abs(x) > abs(x).max() * .02)[0]
    x = x[max(0, g[0] - 1500):g[-1] + 5000]
    a, b = min(600, len(x)), min(3000, len(x))
    x[:a] *= np.linspace(0, 1, a); x[-b:] *= np.linspace(1, 0, b)
    loud = x[abs(x) > abs(x).max() * .05]
    return x * min(rms / np.sqrt((loud ** 2).mean()), 28000 / abs(x).max())


def echo(seed, time=.9, before=.018, first=10):
    """A made-up hall: a few first reflections, then noise that dies away, the high notes first"""
    r = np.random.default_rng(seed); n = int(time * 1.25 * SR); t = np.arange(n) / SR; h = np.zeros(n); fr = np.fft.rfftfreq(n, 1 / SR)
    for lo, hi, k in ((180, 500, 1), (500, 1500, 1), (1500, 3500, .72), (3500, 7500, .42)):
        b = np.fft.irfft(np.fft.rfft(r.normal(0, 1, n)) / (1 + (lo / np.maximum(fr, 1)) ** 6) / (1 + (fr / hi) ** 6), n)
        h += b / np.sqrt((b ** 2).mean()) * 10 ** (-3 * t / (time * k)) * (.55 if lo >= 1500 else 1)
    h = np.r_[np.zeros(int(before * SR)), h * np.clip(t / .02, 0, 1)]; h /= np.sqrt((h ** 2).sum())
    e = np.zeros(len(h))
    for _ in range(first):
        p = r.uniform(.008, before + .05); e[int(p * SR)] += r.choice([-1, 1]) * (1 - p * 6)
    h += .6 * e / np.sqrt((e ** 2).sum())
    return h / np.sqrt((h ** 2).sum())


HALL = [echo(1), echo(2)]  # left and right


def hall(x, db=-11):
    out = []
    for h in HALL:
        n = len(x) + len(h); m = 1 << (n - 1).bit_length()
        w = np.fft.irfft(np.fft.rfft(x, m) * np.fft.rfft(h, m), m)[:n]
        w *= np.sqrt((x ** 2).sum() / (w ** 2).sum()) * 10 ** (db / 20); w[:len(x)] += x; out.append(w)
    y = np.stack(out, 1); a = abs(y).max(1); y = y[:np.where(a > a.max() * .006)[0][-1]]
    f = min(len(y), SR // 4); y[-f:] *= np.linspace(1, 0, f)[:, None]
    return y * min(1, 29000 / abs(y).max())


def finish(src, dst):
    y = hall(clean(read(src), level(src.stem)))
    if src.stem == 'require':  # a number follows at once
        y = y[:-int(.3 * SR)]; f = SR // 10; y[-f:] *= np.linspace(1, 0, f)[:, None]
    subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 's16le', '-ac', '2', '-ar', str(SR), '-i', '-', '-b:a', '64k' if src.stem.startswith('left-') else '80k', '-map_metadata', '-1', dst / src.name], input=y.astype(np.int16).tobytes(), check=True)
    return len(y) / SR


if __name__ == '__main__':
    src, dst = map(Path, sys.argv[1:3]); dst.mkdir(parents=True, exist_ok=True); files = sorted(src.glob('*.mp3'))
    with ThreadPoolExecutor(4) as p: s = list(p.map(lambda f: finish(f, dst), files))
    print(f'{len(files)} clips, {sum(s):.0f} s, {sum(f.stat().st_size for f in dst.glob("*.mp3")) / 1024:.0f} KB')
