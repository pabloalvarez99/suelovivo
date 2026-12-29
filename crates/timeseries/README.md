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

The interval does not include atmosphere correlated in time or errors of the
reference area.
