#!/usr/bin/env python3
"""Coseismic offsets of the Illapel earthquake (2015-09-16) at nearby GPS stations.

Downloads Nevada Geodetic Laboratory daily solutions (IGS20) once into the
cache directory and prints mean position after minus before.

python3 scripts/gps_offsets.py <cache-dir>
"""
import pathlib
import statistics
import subprocess
import sys

STATIONS = ["CNBA", "LVI1", "PEDR", "PFRJ", "CMBA", "OVLL", "ZAPA", "UDAT"]
BEFORE = ("15SEP12", "15SEP13", "15SEP14", "15SEP15")
AFTER = ("15SEP17", "15SEP18", "15SEP19")  # the radar passes are 09-17 and 09-19
URL = "https://geodesy.unr.edu/gps_timeseries/IGS20/tenv3/IGS20/{}.tenv3"

cache = pathlib.Path(sys.argv[1])
cache.mkdir(parents=True, exist_ok=True)
print("station  latitude  longitude   east_m  north_m     up_m")
for station in STATIONS:
    path = cache / f"{station}.tenv3"
    if not path.exists():
        part = path.with_suffix(".part")
        subprocess.run(["curl", "-fsS", "--retry", "5", "-o", str(part), URL.format(station)], check=True)
        part.rename(path)
    rows = [line.split() for line in path.read_text().splitlines()[1:]]

    def mean(days):
        chosen = [r for r in rows if r[1] in days]
        if not chosen:
            sys.exit(f"{station}: no solutions for {days}")
        return [statistics.mean(float(r[i]) + float(r[i + 1]) for r in chosen) for i in (7, 9, 11)]

    east, north, up = (a - b for a, b in zip(mean(AFTER), mean(BEFORE)))
    print(f"{station:7} {float(rows[0][20]):9.3f} {float(rows[0][21]):10.3f} {east:8.3f} {north:8.3f} {up:8.3f}")
