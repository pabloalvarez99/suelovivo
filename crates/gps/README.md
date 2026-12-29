# suelovivo-gps

GPS daily positions and MIDAS velocities (Blewitt et al. 2016), the ground
truth for InSAR rates.

## Against NGL's published velocities

`cargo run --release -p suelovivo-gps --example compare` (usage in the source),
run 2026-12-28 on UDAT TAM3 CNBA OVLL COPO LVI1 PFRJ CMBA ZAPA PEDR, each cut to
the time span NGL used.

- 25 of the 30 components differ by no more than NGL's stated uncertainty.
- The other five: PEDR east (7.7 here, 11.6 ± 2.3 mm/yr at NGL) and up (-0.1
  against -5.3 ± 5.1), TAM3 east (20.1 against 19.5 ± 0.5) and north (20.3
  against 18.8 ± 1.0), PFRJ up (-4.1 against -1.9 ± 2.1).
- The inputs are not identical: the number of days in the span differs from
  NGL's count at several stations (CNBA: 4926 against 4519), so the downloaded
  series are not the ones NGL processed. That is the likely cause, not verified.

A velocity depends on the time window: after the 2010 and 2015 earthquakes these
stations keep relaxing. To validate InSAR, cut the series to the radar dates.

InSAR rates are relative to a reference area, so compare differences between
stations (`Velocity::relative_to`), not the absolute IGS20 rates.
