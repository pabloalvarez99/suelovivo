# Sudden steps between two passes

## The negative result

A block with a sharp edge that drops by a whole number of cycles (27.7 mm in
line of sight) between two passes leaves every wrapped phase exactly as still
ground does. No processing of one viewing geometry can tell them apart. With 3,
5, 8 or 20 dates, no triplet failed for a sudden step of one or two cycles, and
99.6 to 99.8 % of a two-cycle step read as still
(`cargo run --release -p suelovivo-timeseries --example steps -- 2 <dates>`,
phase-only simulation). More dates do not help.

## Rules fixed before measuring

Written and committed before the programs that apply them were run. Nothing in
them was tuned on their results.

### Two orbits with different incidence

- Two tracks, A at 33 degrees of incidence and B at 43, 38 or 33, looking from
  opposite sides, 8 dates each, the same date indices (real tracks interleave).
- Each track on its own: unwrap, anchor on the still ground of columns 0-23,
  invert. For every split of the dates, the step is the mean displacement after
  minus the mean before, divided by the cosine of the incidence.
- `D` is the step of A minus the step of B. A pixel is flagged if, for any
  split, `|D - median| > 4 * 1.4826 * MAD`, median and MAD taken over columns
  0-23.
- Discovered: share flagged among moved pixels that A alone reads as still.
  False alarms: share flagged in columns 24-47, still ground that played no part
  in the threshold.
- Each date of each track gets its own smooth delay field of 0, 3 or 6 mm rms,
  wavelengths 1 to 4 km, and each interferogram 0.2 rad of noise.

### Loss of coherence as a warning

- Simulated SAR pair, a Gaussian bowl sinking by one or two cycles at its
  centre, radius 300, 100 or 50 m.
- A pixel is low if its coherence is below the 1st percentile of the still
  ground of the same scene. A scene warns if at least 4 pixels within two radii
  of the centre (never less than 150 m) are low.
- False alarms: the same count in a disc of the same size over still ground, and
  in scenes where nothing sank.
