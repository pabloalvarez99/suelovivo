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
| half width of the stated 95 % interval | 7.7 mm/year | 7.1 to 8.2 |
| pixels whose truth the interval contains | **91.4 %** | 83.7 to 96.3 |

So the interval runs a little short here, and after 7 months of data a rate
under about 8 mm/year cannot be told from none.

The interval does not include atmosphere correlated in time or errors of the
reference area.
