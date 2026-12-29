# Trying to break the rate margin

The page says the truth falls inside the margin in about 95 of 100 points. That
was measured with atmosphere drawn afresh on every pass, a pass every 12 days
and steady motion. This tries what that left out.

## Rule, written and committed before the program

- Simulated SAR histories of `examples/detect.rs`, seeds 21 to 26, never used
  to set or to report the margin; 61 passes, 3 mm rms of atmosphere per pass.
  The margin code is not touched.
- Each attack is added to the observations, per date, and referenced to the
  still area like the rest.
- Humid air that follows the relief: a delay proportional to the height of the
  point, per pass. Mild: random, 2 mm per 100 m. Strong: random, 5 mm per
  100 m. Seasonal: a yearly cycle of 3 mm per 100 m plus the mild one.
- Missing images: every pass of June to August (day 0 is 1 January); and that
  plus 30 % of the rest lost at random.
- Ground that moves with the seasons: a yearly cycle of 5 or 15 mm over a patch
  of 600 m radius. The truth is the steady rate, which is what a reader takes
  "sinking x mm a year" to mean; the slope that the true motion has over the
  dates used is reported too.
- All together: mild and seasonal air, the winter gap and 5 mm of seasonal
  ground.
- Reported at 6, 12 and 24 months: share of points whose truth is inside the
  margin, over all points and over the affected ones (100 m or more above or
  below the still area; inside the moving patch), and false alarms on still
  ground.
- The margin holds under an attack if that share is at least 93 % at every
  length, for all points and for the affected ones. Otherwise the page must not
  quote 94 to 96 for that situation.
