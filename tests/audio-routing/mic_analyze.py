#!/usr/bin/env python3
"""Microphone test signal and analysis for verify.sh (section 11).

  mic_analyze.py gen <out.wav>                  a call: fan noise throughout, two
                                                stretches of real speech with pauses
  mic_analyze.py measure <in.wav> <rec.wav> [<mic.wav>]
                                                JSON: noise reduction in the pauses and
                                                voice level change of the recording
                                                against the test signal; with <mic.wav>,
                                                a recording of the real microphone made
                                                at the same time, also Tonelynx's delay

The speech is src-tauri/tests/fixtures/speech-48k.wav (public domain, see the
README there). Everything is 48 kHz mono.
"""
import json
import os
import sys
import wave

import numpy as np

SR = 48000
HERE = os.path.dirname(os.path.abspath(__file__))
SPEECH = os.path.join(HERE, "..", "..", "src-tauri", "tests", "fixtures", "speech-48k.wav")
# Where things are in the test signal, in seconds.
SPEECH_AT = [(1.5, 4.5), (6.0, 9.0)]
PAUSES_AT = [(0.8, 1.5), (5.0, 6.0), (9.5, 10.3)]  # half a second after speech ends
LENGTH = 10.5


def read(path):
    with wave.open(path) as w:
        n, width, ch = w.getnframes(), w.getsampwidth(), w.getnchannels()
        raw = w.readframes(n)
    if width == 2:
        x = np.frombuffer(raw, dtype="<i2").astype(np.float32) / 32768.0
    elif width == 4:
        x = np.frombuffer(raw, dtype="<f4").astype(np.float32)
    else:
        sys.exit(f"unsupported sample width {width}")
    return x.reshape(-1, ch).mean(axis=1)


def write(path, x):
    pcm = (np.clip(x, -1, 1) * 32767).astype("<i2")
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())


def fan(n, level, seed=11):
    rng = np.random.default_rng(seed)
    white = rng.standard_normal(n).astype(np.float32)
    # Roughly pink: sum of three one-pole lowpasses, like a fan's hum and hiss.
    out = np.zeros(n, dtype=np.float32)
    b = [0.0, 0.0, 0.0]
    for i, w in enumerate(white):
        b[0] = 0.997 * b[0] + 0.029 * w
        b[1] = 0.985 * b[1] + 0.032 * w
        b[2] = 0.950 * b[2] + 0.048 * w
        out[i] = b[0] + b[1] + b[2] + 0.02 * w
    return out / np.sqrt(np.mean(out**2)) * level


def gen(path):
    speech = read(SPEECH)
    clean = np.zeros(int(LENGTH * SR), dtype=np.float32)
    clean[int(1.5 * SR):int(4.5 * SR)] = speech[:3 * SR]
    clean[int(6.0 * SR):int(9.0 * SR)] = speech[3 * SR:6 * SR]
    write(path, clean + fan(len(clean), 0.012))  # -38 dBFS, ~13 dB under the voice


def rms_db(x):
    return float(20 * np.log10(max(np.sqrt(np.mean(np.square(x))), 1e-9)))


def take(x, ranges, offset):
    parts = [x[int(a * SR) + offset:int(b * SR) + offset] for a, b in ranges]
    return np.concatenate([p for p in parts if len(p)])


def lag_of(a, b):
    """Samples by which `b` lags `a`, from their speech envelopes (robust to
    the processing changing the waveform)."""
    env = lambda s: np.convolve(np.abs(s), np.ones(480) / 480, mode="same")[::48]
    ea, eb = env(a), env(b)
    corr = np.correlate(eb - eb.mean(), ea - ea.mean(), mode="full")
    return (int(np.argmax(corr)) - (len(ea) - 1)) * 48


def measure(src, rec, mic=None):
    x, y = read(src), read(rec)
    if len(y) < SR:
        print(json.dumps({"error": "the recording is empty"}))
        return
    lag = lag_of(x, y)
    if lag < 0 or lag + len(x) > len(y) + SR:
        print(json.dumps({"error": f"could not align (lag {lag}): the recording started late or missed the speech"}))
        return
    y = np.concatenate([y, np.zeros(max(0, lag + len(x) - len(y)), dtype=np.float32)])
    result = {}
    if mic:
        # Both recordings started together, so their offset is Tonelynx's delay.
        result["delay_ms"] = round(lag_of(read(mic), read(rec)) / SR * 1000, 1)
    result.update({
        "pause_reduction_db": round(rms_db(take(x, PAUSES_AT, 0)) - rms_db(take(y, PAUSES_AT, lag)), 1),
        "voice_change_db": round(rms_db(take(y, SPEECH_AT, lag)) - rms_db(take(x, SPEECH_AT, 0)), 1),
    })
    print(json.dumps(result))


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "gen":
        gen(sys.argv[2])
    elif len(sys.argv) in (4, 5) and sys.argv[1] == "measure":
        measure(*sys.argv[2:])
    else:
        sys.exit(__doc__)
