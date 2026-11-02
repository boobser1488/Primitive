"""A person whistling through their lips, twice: `assets/sounds/player/whistle_*.ogg`.

The one sound in the game made here rather than recorded (see the
`Made for this game` section of `assets/sounds/SOURCES.md` for why), so
it is made the way a recording would be heard, not the way a synthesiser
would play a note:

* **A lip whistle is nearly a sine** -- the mouth is a Helmholtz resonator
  with one strong mode -- so the tone itself is one partial, with a second
  at a tenth of its strength for the lips' asymmetry. What makes it a
  person and not an oscillator is everything around it:
* **the breath**: air noise through the lips, band-passed round the pitch
  (the resonator colours it) and a broad hiss under it, louder at each
  onset where the air starts before the tone catches;
* **no note is held still**: each slides into its pitch and away from it,
  with a slow wander and a faint quick tremble (a held breath is not a
  motor);
* **the two notes are joined** by a glide, the way the tongue moves
  between them, not cut apart.

The call is the one people use to find each other: a short rising note and
a longer one that falls away ("fwee-fyoo"). Three takes, each a little
different in pitch, timing and breath, so two whistles in a row are not one
clip played twice -- the bank picks among them as it does any recording's.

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
    """Noise low-passed by a moving average: a slow wander."""
    raw = rng.standard_normal(n + cutoff_samples)
    kernel = np.ones(cutoff_samples) / cutoff_samples
    return np.convolve(raw, kernel, mode="valid")[:n]


def bandpass_noise(n, rng, centre_hz, width_hz):
    """White noise through a two-pole resonator at `centre_hz` -- the mouth
    colouring the air that goes through it. `centre_hz` may be an array (a
    resonance that follows the pitch)."""
    centre = np.broadcast_to(np.asarray(centre_hz, dtype=float), (n,))
    r = np.exp(-np.pi * width_hz / RATE)
    x = rng.standard_normal(n)
    y = np.zeros(n)
    y1 = y2 = 0.0
    for i in range(n):
        c = 2.0 * r * np.cos(2.0 * np.pi * centre[i] / RATE)
        v = x[i] + c * y1 - r * r * y2
        y[i] = v
        y2, y1 = y1, v
    return y / (np.max(np.abs(y)) + 1e-9)


def envelope(t, start, attack, hold, release):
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
    base = 1850.0 * jitter(0.04)
    # Note one: short, sliding up into its pitch. Note two: longer, starting
    # a little over the first and falling away.
    n1_start, n1_attack, n1_hold, n1_release = 0.03, 0.05 * jitter(0.2), 0.16 * jitter(0.15), 0.06
    gap = 0.07 * jitter(0.3)
    n2_start = n1_start + n1_attack + n1_hold + gap
    n2_attack, n2_hold, n2_release = 0.04, 0.26 * jitter(0.15), 0.22 * jitter(0.2)
    length = n2_start + n2_attack + n2_hold + n2_release + 0.12
    n = int(length * RATE)
    t = np.arange(n) / RATE

    # The pitch line: a rise into note one, a glide up to note two's top,
    # and note two falling away by most of a fourth as the breath goes.
    f = np.full(n, base)
    one_end = n1_start + n1_attack + n1_hold
    in_one = t < one_end + gap * 0.5
    k1 = np.clip((t - n1_start) / (n1_attack + n1_hold), 0.0, 1.0)
    f[in_one] = base * (0.9 + 0.12 * np.sin(0.5 * np.pi * k1[in_one]))
    top = base * 1.32 * jitter(0.03)
    k2 = np.clip((t - n2_start) / (n2_attack + n2_hold + n2_release), 0.0, 1.0)
    fall = top * (1.0 - 0.27 * k2 ** 1.6)
    glide = (t >= one_end + gap * 0.5) & (t < n2_start + 0.02)
    k_g = np.clip((t - (one_end + gap * 0.5)) / (gap * 0.5 + 0.02), 0.0, 1.0)
    f[glide] = base * 1.02 + (top - base * 1.02) * (0.5 - 0.5 * np.cos(np.pi * k_g[glide]))
    f[t >= n2_start + 0.02] = fall[t >= n2_start + 0.02]
    # A held breath is not a motor: a slow wander and a faint tremble.
    f *= 1.0 + 0.008 * smooth_noise(n, rng, int(0.06 * RATE)) * 6.0
    f *= 1.0 + 0.0025 * np.sin(2.0 * np.pi * 5.5 * jitter(0.2) * t)

    phase = 2.0 * np.pi * np.cumsum(f) / RATE
    tone = np.sin(phase) + 0.1 * np.sin(2.0 * phase + 0.7)

    e1 = envelope(t, n1_start, n1_attack, n1_hold, n1_release)
    e2 = envelope(t, n2_start, n2_attack, n2_hold, n2_release) * 0.92
    # The second note fades as the breath runs out, not at a constant level.
    e2 *= np.clip(1.0 - 0.35 * k2, 0.0, 1.0)
    # The tone catches a moment after the air starts.
    catch1 = envelope(t, n1_start + 0.015, n1_attack, n1_hold, n1_release)
    catch2 = envelope(t, n2_start + 0.012, n2_attack, n2_hold, n2_release * 0.9) * 0.92 * np.clip(1.0 - 0.35 * k2, 0.0, 1.0)
    tone_env = catch1 + catch2
    air_env = np.maximum(e1, e2)
    # A gust at each onset, where the lips are still finding the note.
    onset = envelope(t, n1_start, 0.01, 0.0, 0.06) + envelope(t, n2_start, 0.01, 0.0, 0.05) * 0.8
    coloured = bandpass_noise(n, rng, f, 260.0)
    hiss = rng.standard_normal(n)
    hiss = np.convolve(hiss, [0.25, 0.5, 0.25], mode="same")
    # Amplitude wander, as a breath is not even.
    wobble = 1.0 + 0.06 * smooth_noise(n, rng, int(0.03 * RATE)) * 6.0

    signal = (tone * tone_env * wobble * 0.82
              + coloured * air_env * 0.10
              + hiss * (air_env * 0.018 + onset * 0.05))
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
