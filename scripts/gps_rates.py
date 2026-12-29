#!/usr/bin/env python3
"""Preliminary GPS rate differences for docs/real-case.md, 2018-2021.

The median of the changes over exactly one year (as MIDAS does, without its
trimming) and a nominal line of sight; the comparison itself will use the radar
dates and geometry.

python3 scripts/gps_rates.py <cache-dir>
"""
import math
import pathlib
import statistics
import subprocess
import sys

PAIRS = [("NAVI", "TLGT"), ("QTAY", "ROB1"), ("VALN", "ROB1"), ("VALN", "TRPD")]
URL = "https://geodesy.unr.edu/gps_timeseries/IGS20/tenv3/IGS20/{}.tenv3"
# East, north, up of the unit vector toward the satellite at 37 degrees of incidence.
LOOKS = {"up": (0, 0, 1), "ascending": (-0.59, -0.11, 0.80), "descending": (0.59, -0.11, 0.80)}
FIRST, LAST = 58119, 59579  # MJD of 2018-01-01 and 2021-12-31


def load(cache, station):
    path = cache / f"{station}.tenv3"
    if not path.exists():
        part = path.with_suffix(".part")
        subprocess.run(["curl", "-fsS", "--retry", "5", "-o", str(part), URL.format(station)], check=True)
        part.rename(path)
    days = {}
    for line in path.read_text().splitlines()[1:]:
        f = line.split()
        day = int(f[3])
        if FIRST <= day <= LAST:
            days[day] = tuple(float(f[i]) + float(f[i + 1]) for i in (7, 9, 11))
    return days


def rate(series):
    """mm a year and its standard error."""
    changes = [(series[d + 365] - series[d]) * 1000 for d in series if d + 365 in series]
    if not changes:
        return math.nan, math.nan, 0
    middle = statistics.median(changes)
    mad = statistics.median(abs(c - middle) for c in changes)
    return middle, 1.2533 * 1.4826 * mad / math.sqrt(len(changes) / 4), len(changes)


def main():
    cache = pathlib.Path(sys.argv[1])
    cache.mkdir(parents=True, exist_ok=True)
    names = {s for pair in PAIRS for s in pair}
    stations = {s: load(cache, s) for s in sorted(names)}
    print("| pair | view | GPS difference, mm/yr | one sigma | days |")
    print("|---|---|---|---|---|")
    for low, reference in PAIRS:
        for view, unit in LOOKS.items():
            # Station coordinates are metres; a difference on shared days.
            a, b = stations[low], stations[reference]
            shared = sorted(a.keys() & b.keys())
            series = {d: sum(u * (a[d][k] - b[d][k]) for k, u in enumerate(unit)) for d in shared}
            value, sigma, count = rate(series)
            print(f"| {low}-{reference} | {view} | {value:.1f} | {sigma:.1f} | {count} |")


main()
