#!/usr/bin/env python3
"""Writes the small TIFF fixtures of terreno-cog with GDAL.

Pixel values follow a formula that the Rust tests compute on their own, so the
reader is checked against files written by an unrelated implementation.
"""
import pathlib
import numpy as np
from osgeo import gdal, osr

gdal.UseExceptions()
OUT = pathlib.Path(__file__).resolve().parent.parent / "crates/cog/tests/data"
W, H = 70, 45


def values(kind):
    y, x = np.mgrid[0:H, 0:W]
    v = 7 * x + 131 * y + (x * y) % 17
    if kind == "u8":
        return (v % 256).astype(np.uint8)
    if kind == "i16":
        return (v - 3000).astype(np.int16)
    if kind == "u16":
        return (v * 9 % 65536).astype(np.uint16)
    if kind == "i32":
        return (v * 100003 - 2**28).astype(np.int32)
    return (v * 0.125 - 300.0).astype({"f32": np.float32, "f64": np.float64}[kind])


TYPES = {"u8": gdal.GDT_Byte, "i16": gdal.GDT_Int16, "u16": gdal.GDT_UInt16,
         "i32": gdal.GDT_Int32, "f32": gdal.GDT_Float32, "f64": gdal.GDT_Float64}


def write(name, kind, options, nodata=None, sparse=False):
    data = values(kind)
    opts = ["TILED=YES", "BLOCKXSIZE=32", "BLOCKYSIZE=16"] + options
    ds = gdal.GetDriverByName("GTiff").Create(str(OUT / name), W, H, 1, TYPES[kind], opts)
    ds.SetGeoTransform((-72.0, 0.01, 0.0, -38.0, 0.0, -0.02))
    srs = osr.SpatialReference()
    srs.ImportFromEPSG(4326)
    ds.SetProjection(srs.ExportToWkt())
    band = ds.GetRasterBand(1)
    if nodata is not None:
        data = data.copy()
        data[3, 5] = nodata
        band.SetNoDataValue(nodata)
    if sparse:
        band.WriteArray(data[:16, :32], 0, 0)
    else:
        band.WriteArray(data)
    ds = None


for kind in TYPES:
    predictor = 3 if kind.startswith("f") else 2
    write(f"{kind}_deflate.tif", kind, ["COMPRESS=DEFLATE", f"PREDICTOR={predictor}"])
write("f32_plain.tif", "f32", [])
write("i16_plain_big_endian.tif", "i16", ["ENDIANNESS=BIG"])
write("u16_big_endian_bigtiff.tif", "u16",
      ["ENDIANNESS=BIG", "BIGTIFF=YES", "COMPRESS=DEFLATE", "PREDICTOR=2"])
write("f32_big_endian.tif", "f32", ["ENDIANNESS=BIG", "COMPRESS=DEFLATE", "PREDICTOR=3"])
write("i16_nodata.tif", "i16", ["COMPRESS=DEFLATE"], nodata=-32768)
write("i16_sparse.tif", "i16", ["COMPRESS=DEFLATE", "SPARSE_OK=TRUE"], nodata=-32768, sparse=True)
write("u8_lzw.tif", "u8", ["COMPRESS=LZW"])
