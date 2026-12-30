#!/usr/bin/env python3
"""Runs MintPy on the observations suelovivo used and scores both the same way.

    DUMP=dir cargo run --release -p suelovivo-timeseries --example detect -- 8
    python scripts/compare_mintpy.py dir

MintPy (GPL-3.0-or-later) is an outside program here: install it apart
(`python -m venv v && v/bin/pip install mintpy==1.6.4`) and run this script with
that Python. The second table removes the difference in how the margins are
sized: each method's margin is scaled until it raises 5 % of false alarms, to
compare what the rates themselves can see. That needs the truth, so it says
nothing about what either would report on real data. Its programs run with their default options, which weight each
interferogram by the variance its coherence implies.
"""

import pathlib
import subprocess
import sys

import h5py
import numpy as np

LOOKS = (4, 16)
# A rate needs a year of history, so nothing shorter is compared.
MONTHS = (12, 24, 36)
MONTH = 30.44


def load(path, *shape):
    return np.fromfile(path, "<f4").reshape(shape)


def date(day):
    return str(np.datetime64("2023-01-01") + np.timedelta64(int(day), "D")).replace("-", "")


def mintpy(seed, months, scripts):
    """MintPy's rate and its standard deviation for one history length."""
    words = (seed / "meta.txt").read_text().split()
    width, height, wavelength, dates = int(words[0]), int(words[1]), float(words[2]), int(words[3])
    days = np.array(words[4 : 4 + dates], float)
    pairs = np.array(words[4 + dates :], int).reshape(-1, 2)
    length = int((days <= months * MONTH).sum())
    count = int((pairs[:, 1] < length).sum())
    observations = load(seed / "observations.f32", -1, height, width)[:count].copy()
    coherence = load(seed / "coherence.f32", -1, height, width)[:count]
    marks = np.fromfile(seed / "marks.u8", np.uint8).reshape(height, width)
    # MintPy refers everything to one pixel: a still one, set to zero, so that
    # both start from the same reference (the median of the still area).
    row, column = np.argwhere(marks & 1)[(marks & 1).sum() // 2]
    observations[:, row, column] = 0

    work = seed / f"mintpy{months}"
    work.mkdir(exist_ok=True)
    with h5py.File(work / "ifgramStack.h5", "w") as f:
        f["unwrapPhase"] = observations * np.float32(-4 * np.pi / wavelength)
        f["coherence"] = coherence
        f["date"] = np.array([[date(days[a]), date(days[b])] for a, b in pairs[:count]], "S8")
        f["bperp"] = np.zeros(count, np.float32)
        f["dropIfgram"] = np.ones(count, bool)
        f.attrs.update(
            FILE_TYPE="ifgramStack",
            LENGTH=str(height),
            WIDTH=str(width),
            WAVELENGTH=str(wavelength),
            ALOOKS=str(LOOKS[0]),
            RLOOKS=str(LOOKS[1]),
            REF_Y=str(row),
            REF_X=str(column),
            UNIT="radian",
            PROCESSOR="isce",
        )
    for program in (
        ["ifgram_inversion.py", "ifgramStack.h5"],
        ["timeseries2velocity.py", "timeseries.h5", "-o", "velocity.h5"],
    ):
        with open(work / "log.txt", "a") as log:
            subprocess.run(
                [sys.executable, scripts / program[0], *program[1:]],
                cwd=work,
                check=True,
                stdout=log,
                stderr=log,
            )
    with h5py.File(work / "velocity.h5") as f:
        return f["velocity"][:], f["velocityStd"][:]


def main():
    root = pathlib.Path(sys.argv[1]).resolve()
    scripts = pathlib.Path(sys.executable).parent
    seeds = sorted(root.glob("seed*"))
    print(
        "| months | method | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen | false alarms "
        "| truth inside the 95 % interval | median half width, mm/yr | rate RMS error, mm/yr |"
    )
    print("|---|---|---|---|---|---|---|---|---|")
    matched = []
    for months in MONTHS:
        both = {"suelovivo": [], "MintPy": []}
        for seed in seeds:
            words = (seed / "meta.txt").read_text().split()
            width, height = int(words[0]), int(words[1])
            inside = (slice(4, height - 4), slice(3, width - 3))
            truth = load(seed / "rate.f32", height, width)[inside]
            marks = np.fromfile(seed / "marks.u8", np.uint8).reshape(height, width)[inside]
            velocity, ci = load(seed / f"months{months}.f32", 2, height, width)
            other, std = mintpy(seed, months, scripts)
            for name, v, half in (
                ("suelovivo", velocity, ci),
                # MintPy states a standard deviation; 1.96 of them is how a
                # 95 % interval is usually read from it.
                ("MintPy", other, 1.96 * std),
            ):
                v, half = v[inside], half[inside]
                # The same points for both: those suelovivo gives a margin, less
                # MintPy's reference pixel, whose margin is zero by definition.
                use = np.isfinite(velocity[inside]) & np.isfinite(ci[inside])
                use &= std[inside] > 0
                both[name].append((v[use], half[use], truth[use], marks[use]))
        for name, parts in both.items():
            v, half, truth, marks = (np.concatenate(p).astype(float) for p in zip(*parts))
            marks = marks.astype(np.uint8)
            seen = [100 * np.mean((v < -half)[marks & (4 << b) > 0]) for b in range(3)]
            print(
                f"| {months} | {name} | {seen[0]:.0f} % | {seen[1]:.0f} % | {seen[2]:.0f} % "
                f"| {100 * np.mean((np.abs(v) > half)[marks & 2 > 0]):.1f} % "
                f"| {100 * np.mean(np.abs(v - truth) <= half):.1f} % "
                f"| {1e3 * np.median(half):.1f} | {1e3 * np.sqrt(np.mean((v - truth) ** 2)):.1f} |"
            )
            scale = np.quantile((np.abs(v) / half)[marks & 2 > 0], 0.95)
            found = [100 * np.mean((v < -scale * half)[marks & (4 << b) > 0]) for b in range(3)]
            matched.append(
                f"| {months} | {name} | {scale:.2f} "
                f"| {found[0]:.0f} % | {found[1]:.0f} % | {found[2]:.0f} % |"
            )
    print("\nBoth at 5 % of false alarms:\n")
    print("| months | method | margin scaled by | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen |")
    print("|---|---|---|---|---|---|")
    print("\n".join(matched))


if __name__ == "__main__":
    main()
