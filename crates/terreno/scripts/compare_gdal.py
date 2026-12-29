#!/usr/bin/env python3
"""Compares terreno-cog with GDAL on a real file, every level, bit for bit.

    cargo build --release -p terreno-cog --examples
    python3 -I scripts/compare_gdal.py FILE.tif
"""
import pathlib
import subprocess
import sys

from osgeo import gdal

gdal.UseExceptions()
dump = pathlib.Path(__file__).resolve().parent.parent / "target/release/examples/dump"
path = sys.argv[1]
ds = gdal.Open(path)
band = ds.GetRasterBand(1)
failed = False
for level in range(band.GetOverviewCount() + 1):
    b = band if level == 0 else band.GetOverview(level - 1)
    args = [str(dump), path, str(level), "0", "0", str(b.XSize), str(b.YSize)]
    got = subprocess.run(args, check=True, capture_output=True).stdout
    same = got == b.ReadAsArray().astype("<f4").tobytes()
    failed |= not same
    print(f"level {level} {b.XSize}x{b.YSize}: {'identical' if same else 'DIFFERENT'}")
sys.exit(failed)
