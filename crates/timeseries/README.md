# suelovivo-timeseries

Small-baseline inversion of unwrapped interferograms into a displacement series,
robust to unwrapping errors, with a 95 % interval on the rate (Student's t) and
the number of dates behind each pixel. Also: triplet closure, removal of
stratified atmosphere and orbit tilt, referencing to stable ground, and
vertical/east from ascending plus descending views (assuming no north motion).

Checked only against series with a known answer: recovery despite four
whole-cycle errors, the stated interval covering the truth in 93.5 to 96.5 % of
4000 noisy runs with 3, 5 and 14 dates, and a subsidence bowl kept while delay
and tilt are removed. It has not been run on real data or compared with GPS.

`tests/chain.rs` goes from synthetic images to rates: 10 dates over 216 days,
a bowl of 49 mm/year, new atmosphere and noise on every date, no unwrapping
needed. Over 8 realisations (the test keeps the first 4):

| | mean | range |
|---|---|---|
| rate RMS error, this crate | 4.15 mm/year | 3.3 to 6.4 |
| rate RMS error, consecutive interferograms added up | 5.31 mm/year | 3.7 to 7.4 |
| half width of the stated 95 % interval | 8.1 mm/year | 7.8 to 8.7 |
| pixels whose truth the interval contains | **93.0 %** | 86.1 to 97.6 |

So the interval runs a little short here, and after 7 months of data a rate
under about 8 mm/year cannot be told from none.

## The margin

Noise that belongs to one interferogram, not to a date, adds up along the network
like a random walk, and the scatter of the series about its line hardly shows it.
Counting only that scatter, the "95 %" interval held the truth in 58 to 93 % of
the points of simulated histories (worst at two years). The margin now adds that
noise, estimated from how much the interferograms disagree among themselves and
scaled by 2.5 (set on seeds 1 to 8 of `examples/detect.rs`); nothing the
simulator injects is given to it. A network with no redundant interferogram
states no margin.

A point where the margin cannot be known (no redundant interferogram, or a date
that only rejected ones tie to the rest) gets no rate either.

On 12 seeds that were not used to set it (9 to 20, `-- 12` with `FIRST=9`), a
pass every 12 days, atmosphere 3 mm rms per pass:

| months | truth inside the 95 % interval | false alarms on still ground | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen |
|---|---|---|---|---|---|
| 3 | 96.4 % | 3.4 % | 0 % | 10 % | 5 % |
| 6 | 95.6 % | 5.3 % | 2 % | 24 % | 62 % |
| 12 | 94.1 % | 5.3 % | 15 % | 46 % | 94 % |
| 24 | 93.9 % | 6.6 % | 43 % | 98 % | 94 % |

The interval does not include atmosphere correlated in time, a seasonal or
terrain-bound delay, or errors of the reference area: the simulator has none of
the first two, so real data will do worse.

## What no margin covers

The interval is the noise left once the whole cycles are right. A cycle belonging
to a date (the same error in every interferogram that uses it) closes every
triplet. In a stack of four dates 12 days apart, one extra cycle per date fits
exactly as 0.84 m/year, with an interval a hair wide and no closure failure
(`cycles_that_belong_to_dates_read_as_motion`). The same holds for real motion
of more than half a cycle, 14 mm toward or away from the satellite, between
neighbouring points from one pass to the next: it is sampled away before
anything here sees it. So a still reading is not proof of stable ground, and a
fast one needs a second source.

## Cost per point

`cargo run --release -p suelovivo-timeseries --example series_cost`, one thread,
each pass tied to the two before it (AMD Ryzen 7 7700X, shared and loaded):

| passes | µs per point, dense solver | µs per point, now |
|---|---|---|
| 31 | 106 | 43 |
| 61 | 613 | 117 |
| 91 | 2446 | 230 |

A whole scene is about 14 million points after averaging, so at 61 passes its
series takes about 27 core-minutes (extrapolated, not run). `invert_stack`
spreads the points over the cores; the result does not depend on how many.

## Against MintPy

[MintPy](https://github.com/insarlab/MintPy) 1.6.4 (GPL-3.0-or-later; run as an
outside program, no code taken) on the same observations, referenced to the same
still area, with its default options (inverse-variance weights; the velocity
margin from the fit residuals, read as 1.96 standard deviations). Eight
synthetic histories of three years, 3 mm rms of atmosphere per pass, each pass
tied to the two before it; three bowls of 5, 10 and 20 mm/year.

    DUMP=dir FIRST=21 cargo run --release -p suelovivo-timeseries --example detect -- 8
    python scripts/compare_mintpy.py dir    # with a Python that has mintpy==1.6.4

As each one states its result:

| months | method | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen | false alarms | truth inside the 95 % interval | median half width, mm/yr | rate RMS error, mm/yr |
|---|---|---|---|---|---|---|---|---|
| 6 | suelovivo | 3 % | 5 % | 64 % | 3.6 % | 96.2 % | 14.1 | 6.8 |
| 6 | MintPy | 11 % | 14 % | 77 % | 10.9 % | 89.0 % | 11.4 | 6.8 |
| 12 | suelovivo | 29 % | 62 % | 100 % | 3.4 % | 96.5 % | 6.4 | 4.1 |
| 12 | MintPy | 65 % | 82 % | 100 % | 18.1 % | 82.0 % | 4.5 | 3.7 |
| 24 | suelovivo | 62 % | 99 % | 100 % | 2.7 % | 98.2 % | 3.6 | 2.3 |
| 24 | MintPy | 93 % | 94 % | 100 % | 34.4 % | 70.8 % | 1.6 | 2.1 |
| 36 | suelovivo | 76 % | 99 % | 100 % | 5.3 % | 97.2 % | 2.6 | 1.8 |
| 36 | MintPy | 97 % | 99 % | 100 % | 58.4 % | 47.4 % | 0.9 | 1.7 |

MintPy's rate is as good or slightly better (3.7 against 4.1 mm/yr at twelve
months). Its margin shrinks as if every interferogram were independent, so with
more history more still ground is reported as moving. To compare the two without
their margins' sizes, each margin scaled until it gives 5 % of false alarms
(this needs the truth, so it cannot be done on real data):

| months | method | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen |
|---|---|---|---|---|
| 6 | suelovivo | 4 % | 6 % | 69 % |
| 6 | MintPy | 3 % | 10 % | 56 % |
| 12 | suelovivo | 39 % | 72 % | 100 % |
| 12 | MintPy | 28 % | 49 % | 100 % |
| 24 | suelovivo | 77 % | 99 % | 100 % |
| 24 | MintPy | 41 % | 90 % | 100 % |
| 36 | suelovivo | 76 % | 99 % | 100 % |
| 36 | MintPy | 51 % | 94 % | 100 % |

Limits: synthetic data only, and the simulator is ours; the noise it draws is the
noise our margin was designed for (tuned on other seeds, 1 to 8). MintPy has
other options (other weights, bootstrap or covariance propagation) not tried
here, and tools for the atmosphere that need outside data.
