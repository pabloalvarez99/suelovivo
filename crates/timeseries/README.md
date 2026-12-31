# suelovivo-timeseries

Small-baseline inversion of unwrapped interferograms into a displacement series,
robust to unwrapping errors, with a rate fitted together with a yearly cycle, a
95 % interval on the rate (Student's t) and
the number of dates behind each pixel. Also: triplet closure, removal of
stratified atmosphere and orbit tilt, referencing to stable ground, and
vertical/east from ascending plus descending views (assuming no north motion).

Checked only against series with a known answer: recovery despite four
whole-cycle errors, the stated interval covering the truth in 93.5 to 96.5 % of
4000 noisy runs with 5, 7 and 14 dates, and a subsidence bowl kept while delay
and tilt are removed. It has not been run on real data or compared with GPS.

`tests/chain.rs` goes from synthetic images to rates: 16 dates over 360 days,
a bowl of 49 mm/year, new atmosphere and noise on every date, no unwrapping
needed. Over 8 realisations (the test keeps the first 4):

| | mean | range |
|---|---|---|
| rate RMS error, this crate | 2.82 mm/year | 2.4 to 3.6 |
| rate RMS error, consecutive interferograms added up | 3.23 mm/year | 2.7 to 4.6 |
| half width of the stated 95 % interval | 5.5 mm/year | 5.2 to 5.7 |
| pixels whose truth the interval contains | **94.5 %** | 85.9 to 98.1 |

The second row is this crate's fit on a network of consecutive pairs only. With
one year of data a rate under about 5 mm/year cannot be told from none here.

## The margin

The rate is the slope of a line fitted **together with** a yearly sine and
cosine, so that ground or air that rise and fall with the seasons are not read
as a trend. A history that spans under 360 days gets no rate and no margin
(`MIN_RATE_DAYS`; `Series.span` says how long each point's history is): a season
and a trend cannot be told apart in it.

Noise that belongs to one interferogram, not to a date, adds up along the network
like a random walk, and the scatter of the series about its line hardly shows it.
Counting only that scatter, the "95 %" interval of the straight line held the truth in 58 to 93 % of
the points of simulated histories (worst at two years). The margin now adds that
noise, estimated from how much the interferograms disagree among themselves and
scaled by 2.5 (set on seeds 1 to 8 of `examples/detect.rs`); nothing the
simulator injects is given to it. A network with no redundant interferogram
states no margin.

A point where the margin cannot be known (no redundant interferogram, or a date
that only rejected ones tie to the rest) gets no rate either.

On 12 seeds that were not used to set it (9 to 20, `-- 12` with `FIRST=9`), a
pass every 12 days, atmosphere 3 mm rms per pass:

| months | truth inside the 95 % interval | false alarms on still ground | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen | 5, 10 and 20 mm/yr painted |
|---|---|---|---|---|---|---|
| 12 | 94.5 % | 6.2 % | 7 % | 36 % | 83 % | 1 %, 29 %, 81 % |
| 15 | 96.5 % | 3.6 % | 25 % | 78 % | 96 % | 16 %, 65 %, 95 % |
| 18 | 96.3 % | 3.8 % | 38 % | 88 % | 95 % | 17 %, 72 %, 94 % |
| 21 | 96.1 % | 4.8 % | 43 % | 91 % | 95 % | 27 %, 85 %, 94 % |
| 24 | 95.1 % | 5.8 % | 44 % | 98 % | 95 % | 24 %, 94 %, 94 % |
| 30 | 94.0 % | 7.2 % | 65 % | 100 % | 95 % | 48 %, 99 %, 94 % |
| 36 | 94.6 % | 6.9 % | 77 % | 100 % | 99 % | 47 %, 100 %, 97 % |

"Seen" leaves out the points with no margin and compares exact values. "Painted" is what the map shows, asked of
the map's own code (`Grid::painted`): the rate and margin as they are stored, to a tenth of a millimetre, then
compared in whole ones, over every point with a history. No margin, or a mean coherence under 0.3, counts as
not painted. The page quotes "painted".

Under a year there is no rate, so there are no rows for 3, 6 or 9 months.

With seasons added on purpose (seeds 31 to 38, never used before), the truth is
inside the interval in 94.1 % or more of all points, and 93.4 % or more of the
affected ones, from 12 to 36 months, for a sine of 5 to 30 mm and for seasonal
air. The straight line used before fell to 50 % of the affected ones. **It holds
for a regular yearly motion only**: with a half-year harmonic it falls to 77 %
at 12 months. Seeds 51 to 58, drawn later, gave 92.5 % for the sine and 74.4 % for
that harmonic, which are the figures the page quotes
([docs/seasonal-fit.md](../../docs/seasonal-fit.md)).

The interval does not include other terrain-bound delay, a season that changes
from year to year, motion that starts or stops within the history, atmosphere
correlated in time, or errors of the reference area.

## From wrapped pairs

`invert_wrapped` unwraps each pair (`suelovivo-unwrap`), keeps only the region
that holds the ground known to be still, inverts, and withholds what it cannot
know: no history where a triplet fails to close, no rate where the last date is
unresolved. Unknown is NaN, never zero.

No reading is given where the data look missing. A series that never changes, or a
margin that is zero, NaN or infinite, gives no rate. An observation or a wrapped
phase of exactly zero is taken as a filled hole, also before a reference level is
subtracted from it. A zero that stands for no data but has noise added to it, or
was resampled into its neighbours, is not caught by this.

A sharp step through the middle of a grid, moved half 4608 pixels, 4 seeds, 31
dates every 12 days, the least that gives a rate (`cargo run --release -p
suelovivo-timeseries --example steps -- 4`). One cycle is 28 mm. "Right" is within
the margin; "reads as still" is a rate that the page does not paint, right or
wrong.

| step, in cycles | unknown or a triplet fails | right | silently wrong | of all, reads as still |
|---|---|---|---|---|
| 0.3 every 12 days | 100 % | 0 % | 0 % | 0 % |
| 1 or 2 every 12 days | 0 % | 0 % | 100 % | 99.9 % |
| 1.7 or 2.35 every 12 days | 100 % | 0 % | 0 % | 0 % |
| 1.85 or 2.15 every 12 days | 0 % | 0 % | 100 % | 0 % (wrong rate) |
| 0.3 all at once | 0 % | 99.9 % | 0.1 % | 85 % |
| 1 or 2 all at once | 0 % | 0 % | 100 % | 99.9 % |
| 1.7 or 2.35 all at once | 0 % | 0 % | 100 % | 76 to 85 % |
| 1.85 or 2.15 all at once | 0 % | 0 % | 100 % | 98 % |

Triplets catch a step only when pairs of different spans wrap it differently. A
whole number of cycles leaves every wrapped phase as still ground does, so no
processing of these phases can tell them apart. A collapse between two passes
is measured alike by every pair that spans it, so triplets never see it.
More dates do not help: with 31 or 61 (`-- 2 <dates>`), no triplet failed for a
sudden step of 1 or 2 cycles, and 99.9 to 100 % of it still read as still.
Steps that are not whole cycles, a second orbit and loss of coherence are
measured in [`docs/sudden-steps.md`](../../docs/sudden-steps.md).

A narrow bowl that sinks between two passes, on simulated SAR
(`cargo run --release -p suelovivo-timeseries --example unwrap_errors -- 20`).
"Wrong" is a published pixel off by a whole cycle; "kept" is the share that
gets a value at all.

20 scenes per row

| sank, cm | temporal coherence | kept | wrong among kept | scenes with any wrong | near the bowl: kept | near the bowl: wrong among kept | near the bowl: wrong without unwrapping |
|---|---|---|---|---|---|---|---|
| 0 | 0.9 | 96.9 % | 0.000 % | 0/20 | 100.0 % | 0.000 % | 0.0 % |
| 2 | 0.9 | 96.9 % | 0.000 % | 0/20 | 100.0 % | 0.000 % | 12.9 % |
| 5 | 0.9 | 96.9 % | 0.000 % | 0/20 | 100.0 % | 0.000 % | 57.3 % |
| 10 | 0.9 | 96.2 % | 0.000 % | 0/20 | 93.0 % | 0.000 % | 90.2 % |
| 14 | 0.9 | 91.6 % | 0.000 % | 0/20 | 47.8 % | 0.000 % | 99.2 % |
| 17 | 0.9 | 89.6 % | 0.000 % | 0/20 | 29.2 % | 0.000 % | 100.0 % |
| 20 | 0.9 | 88.4 % | 0.000 % | 0/20 | 18.7 % | 0.000 % | 100.0 % |
| 30 | 0.9 | 85.9 % | 0.000 % | 0/20 | 2.6 % | 0.000 % | 100.0 % |
| 0 | 0.6 | 83.7 % | 0.000 % | 0/20 | 86.8 % | 0.000 % | 0.0 % |
| 2 | 0.6 | 83.6 % | 0.000 % | 0/20 | 85.9 % | 0.000 % | 12.8 % |
| 5 | 0.6 | 82.8 % | 0.000 % | 0/20 | 79.0 % | 0.000 % | 57.2 % |
| 10 | 0.6 | 78.2 % | 0.000 % | 0/20 | 36.9 % | 0.000 % | 90.0 % |
| 14 | 0.6 | 75.7 % | 0.000 % | 0/20 | 15.4 % | 0.000 % | 99.0 % |
| 17 | 0.6 | 74.6 % | 0.000 % | 0/20 | 7.7 % | 0.000 % | 100.0 % |
| 20 | 0.6 | 73.7 % | 0.000 % | 0/20 | 3.8 % | 0.000 % | 100.0 % |
| 30 | 0.6 | 71.5 % | 0.000 % | 0/20 | 0.1 % | 0.000 % | 100.0 % |

None of the published pixels was a cycle off in these runs. The price is
coverage: the harder the ground moves, the less of it gets a value. This is one
shape and noise simulated here, not a bound for real images.

## What no margin covers

The interval is the noise left once the whole cycles are right. A cycle belonging
to a date (the same error in every interferogram that uses it) closes every
triplet. An extra cycle on each date, one more than on the date before, reads as
28 mm every pass (0.84 m/year with a pass every 12 days), with no closure
failure
(`cycles_that_belong_to_dates_read_as_motion`). The same holds for real motion
of more than half a cycle, 14 mm toward or away from the satellite, between
neighbouring points from one pass to the next: it is sampled away before
anything here sees it. So a still reading is not proof of stable ground, and a
fast one needs a second source.

## Cost per point

`cargo run --release -p suelovivo-timeseries --example series_cost`, one thread,
each pass tied to the two before it (AMD Ryzen 7 7700X, shared and loaded; measured before the yearly term was
added to the rate):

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
| 12 | suelovivo | 7 % | 60 % | 100 % | 3.0 % | 97.5 % | 8.4 | 4.0 |
| 12 | MintPy | 65 % | 82 % | 100 % | 18.1 % | 82.0 % | 4.5 | 3.7 |
| 24 | suelovivo | 55 % | 99 % | 100 % | 2.3 % | 98.4 % | 3.7 | 2.3 |
| 24 | MintPy | 93 % | 94 % | 100 % | 34.4 % | 70.8 % | 1.6 | 2.1 |
| 36 | suelovivo | 73 % | 99 % | 100 % | 4.9 % | 97.3 % | 2.6 | 1.8 |
| 36 | MintPy | 97 % | 99 % | 100 % | 58.4 % | 47.4 % | 0.9 | 1.7 |

MintPy's rate is as good or slightly better (3.7 against 4.0 mm/yr at twelve
months). Its margin shrinks as if every interferogram were independent, so with
more history more still ground is reported as moving. To compare the two without
their margins' sizes, each margin scaled until it gives 5 % of false alarms
(this needs the truth, so it cannot be done on real data):

| months | method | margin scaled by | 5 mm/yr seen | 10 mm/yr seen | 20 mm/yr seen |
|---|---|---|---|---|---|
| 12 | suelovivo | 0.87 | 12 % | 65 % | 100 % |
| 12 | MintPy | 1.61 | 28 % | 49 % | 100 % |
| 24 | suelovivo | 0.81 | 76 % | 99 % | 100 % |
| 24 | MintPy | 2.90 | 41 % | 90 % | 100 % |
| 36 | suelovivo | 1.00 | 74 % | 99 % | 100 % |
| 36 | MintPy | 4.17 | 51 % | 94 % | 100 % |

Under a year suelovivo gives no rate, and MintPy does; only the straight line we
used before (commit 82b4bce) could be compared there. Fitting the yearly cycle
costs sensitivity: at 12 months and equal false alarms MintPy sees more of the
5 mm/yr bowl than we do, and our straight line saw more than either.

Limits: synthetic data only, and the simulator is ours; the noise it draws is the
noise our margin was designed for (tuned on other seeds, 1 to 8). MintPy has
other options (other weights, bootstrap or covariance propagation) not tried
here, and tools for the atmosphere that need outside data.
