# A rate that survives the seasons: the rule

[margin-attack.md](margin-attack.md) shows the straight-line rate failing when
the ground or the air move with the seasons. Written and committed before the
change and its measurement.

## The change

- The rate comes from fitting a line **and** a yearly sine and cosine to the
  history. The margin is carried through that fit: scatter about it, plus the
  noise of the interferograms, with Student's t.
- A history that spans under 360 days gets no rate and no margin: a season and
  a trend cannot be told apart. So does one with fewer than five dates.
- The factor on the interferogram noise stays at 2.5. If the rule below fails,
  it may only be changed with seeds 1 to 8.

## How it is judged

- Histories of `examples/detect.rs`, seeds 31 to 38, never used before; every
  pass every 12 days for three years, and the same without June to August.
  3 mm rms of atmosphere.
- A yearly motion of the patch with 0, 5, 10, 15 and 30 mm of amplitude; air
  following the relief with a yearly cycle; both with the winter gap. Each at
  four phases a quarter of a year apart.
- Two seasons that are not a sine, with the same 15 mm peak: with a half-year
  harmonic of 30 %, and a fall of three months followed by nine of recovery.
- Lengths of 12, 15, 18, 21, 24, 30 and 36 months. At 6 and 9 months there
  must be no rate.
- The truth is the steady rate. It passes if at least 93 % of all points, and
  of the affected ones, have it inside the margin, at every length and phase
  pooled, for every case with a sine or with no season. The two other shapes
  are reported; if they fail, whoever shows the margin must say that it holds
  for a regular yearly motion only.
- Reported too: the worst single phase, the median half width, false alarms on
  still ground, and how often bowls of 5, 10 and 20 mm a year are seen, against
  the straight line on the same histories.
