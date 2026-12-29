# `s1b-iw1-vv-20210401.xml`

Annotation of a Sentinel-1B IW1 SLC product acquired on 2021-04-01.
Contains modified Copernicus Sentinel data 2021.

Taken from the test data of
[xarray-sentinel](https://github.com/bopen/xarray-sentinel), commit
`1034e4a971d02e52110b64431da0d0e5b9c77101`, file
`tests/data/S1B_IW_SLC__1SDV_20210401T052622_20210401T052650_026269_032297_EFA4.SAFE/annotation/s1b-iw1-slc-vv-20210401t052624-20210401t052649-026269-032297-004.xml`,
distributed under the Apache License 2.0 (full text in `LICENSE-Apache-2.0`).
That commit has no `NOTICE` file.

## This copy was modified

`trim.py` made it smaller. It removed:

- from the root: `qualityInformation`, `antennaPattern`,
  `coordinateConversion`, `swathMerging`;
- from `generalAnnotation`: `downlinkInformationList`, `attitudeList`,
  `rawDataAnalysisList`, `replicaInformationList`, `noiseList`,
  `terrainHeightList`;
- from `imageAnnotation`: `processingInformation`;
- from each `dcEstimate`: `geometryDcPolynomial`, `dataDcRmsError`,
  `dataDcRmsErrorAboveThreshold`, `fineDceAzimuthStartTime`,
  `fineDceAzimuthStopTime`, `fineDceList`;
- from `swathTiming/burstList`: all bursts after the first two (9 to 2), with
  `count` updated.

No value that remains was changed. The XML was written again by Python's
`ElementTree`, and a comment at the top says that the file was modified.
