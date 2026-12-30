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

## Result

It passes. Every history of 6 and 9 months got no rate. From 12 to 36 months,
the lowest share over the cases that decide (no season, sine of 5 to 30 mm,
seasonal air; all passes and winter gap; phases pooled):

| months | all points | affected points | half width, mm/yr: yearly fit | straight line |
|---|---|---|---|---|
| 12 | 94.8 % | 93.4 % | 8.2 | 6.3 |
| 15 | 94.1 % | 93.4 % | 5.0 | 4.9 |
| 18 | 95.1 % | 95.5 % | 4.2 | 4.2 |
| 21 | 94.8 % | 94.6 % | 3.9 | 3.7 |
| 24 | 95.8 % | 95.8 % | 3.6 | 3.4 |
| 30 | 95.9 % | 94.6 % | 2.8 | 2.8 |
| 36 | 96.0 % | 95.9 % | 2.6 | 2.5 |

(Half widths are medians with no season and every pass.) On the same histories
the straight line goes down to 74.6 % of all points and 50.0 % of the affected
ones at 12 months, and 51.4 % at 24. Its worst single phase reaches 0 %.

The two seasons that are not a sine:

| 15 mm peak, affected points | 12 months, all passes | 12 months, winter gap | 15 to 36 months | worst single phase |
|---|---|---|---|---|
| with a half-year harmonic | **77.2 %** | **87.3 %** | 94.4 % or more | 58.1 % |
| fast fall, slow recovery | 95.6 % | 96.0 % | 93.5 % or more | 87.2 % |

So, as the rule says: **the margin holds for a regular yearly motion only.**

The price is what one year of data can see. With every pass and 12 months, a
bowl of 5 mm a year is seen at 4.2 % of its points (36.6 % with the straight
line) and one of 10 mm at 83.8 % (88.8 %). From 15 months the two are within
6 points of each other when no pass is missing.

What this does not test:

- The five sine amplitudes give the same figures, and so do the four phases. The
  season is added to the simulated displacements and a yearly sine and cosine
  remove it exactly, so this is one check, not five. The season never goes
  through unwrapping: a motion fast enough to break it is not covered here.
- A season that changes from year to year, or a motion that starts, stops or
  speeds up within the history.
- Real images.

To repeat it, with `dir/full` and `dir/winter` made by the `detect` example:

    DUMP=dir/full   FIRST=31 cargo run --release -p suelovivo-timeseries --example detect -- 8
    DUMP=dir/winter FIRST=31 MISSING=0 cargo run --release -p suelovivo-timeseries --example detect -- 8
    cargo run --release -p suelovivo-timeseries --example attack -- dir

The straight-line figures come from the same `attack` program built against
commit 82b4bce.

## The share said on the page

Histories never used before (seeds 51 to 58 of `examples/detect.rs`) lowered it.
At 36 months with a winter gap and a yearly sine of 15 mm, the truth was inside
the margin at 92.5 % of the affected points, and the 93 % of the rule was not
met. With a half-year harmonic of 30 % and 12 months it was 74.4 %. The page
therefore says "at least 92 times in 100" only for the swing it was tested with,
a sine once a year, and beside it that a trial with another swing gave 74.
