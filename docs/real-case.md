# A real case to test against: the coast of central Chile

**This is to check the program; it is not a danger warning for those places.**
(Esto es para comprobar el programa; no es un aviso de peligro para esos
lugares.)

Nothing here has been tested yet: it needs Sentinel-1 bursts, which need a NASA
Earthdata account.

## The case

GPS stations on the coast of central Chile sink slowly while stations inland
rise. From the Nevada Geodetic Laboratory MIDAS velocities (whole record, IGS20
frame, vertical, mm a year):

| station | place | record | vertical |
|---|---|---|---|
| NAVI | Navidad, coast | 2010-2024 | -10.8 ± 1.3 |
| QTAY | Quintay, coast | 2016-2024 | -5.2 ± 0.8 |
| VALN | Valparaíso | 2013-2023 | -4.5 ± 1.3 |
| TRPD | Valparaíso | 2016-2024 | -4.8 ± 0.9 |
| TLGT | inland, near Talagante | 2014-2024 | +8.2 ± 0.8 |
| ROB1 | inland | 2016-2024 | +5.4 ± 1.2 |

Independently, Orellana, Hormazábal, Montalva and Moreno (2022), *Remote Sensing*
14(7) 1611, doi:10.3390/rs14071611, CC BY, report from Sentinel-1 (2018-2021)
and continuous GNSS a zone of about 50 km of this coast sinking by more than
20 mm a year. Only its abstract was read here (the full text refused automated
download), so none of its station figures are used.

## Rule of comparison, written before any image

- Window: 2018-01-01 to 2021-12-31. Stacks: every Sentinel-1 track that covers
  a pair of stations, each judged on its own.
- Pairs, sinking station minus reference: NAVI-TLGT, QTAY-ROB1, VALN-ROB1.
  Null control: VALN-TRPD, neighbours that should not differ.
- InSAR at a station: median of the pixels with a value within 200 m. Fewer
  than 5: unknown. The reference station is the only tie to the ground; no
  ramp, offset or mask is fitted with GPS.
- GPS at the same dates: each radar date takes the mean of the daily positions
  within 3 days, its three components projected on that track's line of sight
  at that station. Both series go through the same rate estimator, so
  earthquakes and equipment steps are in both or in neither.
- A pair agrees if |InSAR - GPS| <= sqrt(InSAR ci95² + (2 GPS sigma)²).
  It is detected if the InSAR difference exceeds its own ci95.
- The chain passes if every pair that can be judged agrees, at least one is
  detected with a ci95 no larger than half its GPS difference, and the null
  control is not detected. A margin wide enough to agree with anything does not
  pass.
- The sum of interferograms (the simple method) is reported next to ours.
  Whatever comes out is published.

## The GPS side, 2018-2021 (preliminary)

`python3 -I scripts/gps_rates.py <cache-dir>`, computed after the rule above was
committed, with a nominal line of sight.

| pair | view | GPS difference, mm/yr | one sigma | days |
|---|---|---|---|---|
| NAVI-TLGT | up | -15.3 | 0.6 | 721 |
| NAVI-TLGT | ascending | -11.5 | 0.5 | 721 |
| NAVI-TLGT | descending | -14.5 | 0.5 | 721 |
| QTAY-ROB1 | up | -10.9 | 0.5 | 533 |
| QTAY-ROB1 | ascending | -11.9 | 0.4 | 533 |
| QTAY-ROB1 | descending | -6.3 | 0.4 | 533 |
| VALN-ROB1 | up | -8.7 | 0.5 | 819 |
| VALN-ROB1 | ascending | -11.1 | 0.4 | 819 |
| VALN-ROB1 | descending | -3.7 | 0.5 | 819 |
| VALN-TRPD | up | 0.9 | 0.4 | 907 |
| VALN-TRPD | ascending | 0.8 | 0.3 | 907 |
| VALN-TRPD | descending | 0.9 | 0.4 | 907 |

The pairs sink 9 to 15 mm a year in the vertical, and the neighbours of the null
control differ by under 1 mm a year. The sigmas treat quarters of the record as
independent and are probably too small. In line of sight the difference ranges
from 4 to 14 mm a year: several pairs are near or below what a few years of
radar dates resolved in simulation.

## What it cannot show

The pairs are tens of kilometres apart, where atmosphere and orbit errors are
large and the movement is small: failing to detect is likely and would not show
that the chain misses a local sinking. The motion includes what followed the
2010 and 2015 earthquakes. No map of this coast, which is inhabited, is
published from it without a geologist's review.

## Data and licences

- GPS: Nevada Geodetic Laboratory, <https://geodesy.unr.edu>. Cite Blewitt et
  al. 2018, doi:10.1029/2018EO104623, and 2016, doi:10.1002/2015JB012552 (MIDAS).
  No redistribution terms found: derived figures are quoted, raw series are not
  committed.
- Radar: Copernicus Sentinel-1, "Contains modified Copernicus Sentinel data
  [year]".
