"""A person whistling through their lips, twice: `assets/sounds/player/whistle_*.ogg`.

The one sound in the game made here rather than recorded (see the
`Made for this game` section of `assets/sounds/SOURCES.md` for why), so
it is made the way a recording would be heard, not the way a synthesiser
would play a note:

* **A lip whistle is nearly a sine** -- the mouth is a Helmholtz resonator
  with one strong mode -- so the tone itself is one partial, with a second
  at a sixteenth of its strength for the lips' asymmetry. What makes it a
  person and not an oscillator is how it moves, not what is added to it:
* **no breath, no air, no hiss.** The first takes had the air through the
  lips in them, band-passed round the pitch, and the owner heard "фон и
  шум" -- in these and in every recording tried ("либо в микрофон дует,
  либо чавкает"). The tone alone, its onsets eased in over forty
  milliseconds so the start is a swell and not a click;
* **not a bird.** The first takes sat at 1.85-2.4 kHz and leapt up into
  the second note in a few hundredths of a second: that is a songbird's
  register and a songbird's gesture. It is the gesture that made the
  bird: these sit lower, where a person whistles to be heard across a
  clearing (1.45-1.95 kHz -- raised from 1.2-1.7, and each note held
  longer, a call of a second and a half, when the owner asked for it
  "длиннее и выше"), and every move between pitches is a slow slide of a
  tenth of a second or more -- no trill, no chirp, no quick turn;
* **no note is held still**: a slow wander of a few cents and a faint,
  slow tremble (a held breath is not a motor), and the second note sinks
  as the breath goes.

The call is the one people use to find each other: a note that slides up
and a longer one that slides down ("эй-ей"). Three takes, each a little
different in pitch and timing, so two whistles in a row are not one clip
played twice -- the bank picks among them as it does any recording's.

Run from the repository root:  python -I tools/sounds/make_whistle.py
It needs numpy and an `ffmpeg` on the path (Vorbis, mono, 32 kHz, -q 3).
"""

import os
import subprocess
import sys
import tempfile
import wave

import numpy as np

RATE = 32000
OUT = os.path.join("assets", "sounds", "player")


def smooth_noise(n, rng, cutoff_samples):
    """Noise low-passed by a moving average: a slow wander, used only to
    move the pitch and the level, never heard as noise itself."""
    raw = rng.standard_normal(n + cutoff_samples)
    kernel = np.ones(cutoff_samples) / cutoff_samples
    return np.convolve(raw, kernel, mode="valid")[:n]


def swell(t, start, attack, hold, release):
    """A note's level: a raised-cosine rise, a hold, a raised-cosine fall."""
    e = np.zeros_like(t)
    a = (t >= start) & (t < start + attack)
    e[a] = 0.5 - 0.5 * np.cos(np.pi * (t[a] - start) / attack)
    h = (t >= start + attack) & (t < start + attack + hold)
    e[h] = 1.0
    r = (t >= start + attack + hold) & (t < start + attack + hold + release)
    e[r] = 0.5 + 0.5 * np.cos(np.pi * (t[r] - start - attack - hold) / release)
    return e


def take(seed):
    rng = np.random.default_rng(seed)
    jitter = lambda spread: 1.0 + spread * (rng.random() * 2.0 - 1.0)
    base = 1550.0 * jitter(0.05)
    top = base * 1.26 * jitter(0.02)
    # Note one slides up from under its pitch to a third over it; a short
    # breath; note two starts at the top and slides down past where note
    # one began. Every slide a tenth of a second or more (see the doc).
    n1_start, n1_attack, n1_hold, n1_release = 0.04, 0.05, 0.34 * jitter(0.12), 0.09
    gap = 0.11 * jitter(0.25)
    n2_start = n1_start + n1_attack + n1_hold + n1_release * 0.5 + gap
    n2_attack, n2_hold, n2_release = 0.05, 0.46 * jitter(0.12), 0.34 * jitter(0.15)
    length = n2_start + n2_attack + n2_hold + n2_release + 0.1
    n = int(length * RATE)
    t = np.arange(n) / RATE

    one_end = n1_start + n1_attack + n1_hold + n1_release
    k1 = np.clip((t - n1_start) / (one_end - n1_start), 0.0, 1.0)
    rise = base * 0.94 + (top * 0.98 - base * 0.94) * (0.5 - 0.5 * np.cos(np.pi * k1))
    k2 = np.clip((t - n2_start) / (n2_attack + n2_hold + n2_release), 0.0, 1.0)
    fall = top - (top - base * 0.9) * k2 ** 1.4
    f = np.where(t < (one_end + n2_start) * 0.5, rise, fall)
    # A held breath is not a motor: a slow wander and a faint slow tremble.
    f *= 1.0 + 0.004 * smooth_noise(n, rng, int(0.08 * RATE)) * 6.0
    f *= 1.0 + 0.002 * np.sin(2.0 * np.pi * 4.5 * jitter(0.2) * t)

    phase = 2.0 * np.pi * np.cumsum(f) / RATE
    tone = np.sin(phase) + 0.06 * np.sin(2.0 * phase + 0.7)
    level = (swell(t, n1_start, n1_attack, n1_hold, n1_release) * 0.85
             + swell(t, n2_start, n2_attack, n2_hold, n2_release) * np.clip(1.0 - 0.4 * k2, 0.0, 1.0))
    level *= 1.0 + 0.03 * smooth_noise(n, rng, int(0.05 * RATE)) * 6.0
    signal = tone * level
    signal /= np.max(np.abs(signal)) + 1e-9
    return (signal * 0.89 * 32767).astype(np.int16)


def main():
    if not os.path.isdir(OUT):
        sys.exit(f"run from the repository root: {OUT} is not here")
    with tempfile.TemporaryDirectory() as tmp:
        for index, seed in enumerate([11, 23, 37], start=1):
            pcm = take(seed)
            wav = os.path.join(tmp, f"whistle_{index}.wav")
            with wave.open(wav, "wb") as out:
                out.setnchannels(1)
                out.setsampwidth(2)
                out.setframerate(RATE)
                out.writeframes(pcm.tobytes())
            ogg = os.path.join(OUT, f"whistle_{index}.ogg")
            subprocess.run(
                ["ffmpeg", "-y", "-loglevel", "error", "-i", wav, "-c:a", "libvorbis", "-q:a", "3", ogg],
                check=True,
            )
            print(ogg, f"{len(pcm) / RATE:.2f} s")


if __name__ == "__main__":
    main()
