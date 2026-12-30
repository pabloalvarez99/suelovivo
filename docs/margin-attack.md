# Trying to break the rate margin

This measures the straight-line rate, as it was at commit 82b4bce. What
replaced it, and how it does, is in [seasonal-fit.md](seasonal-fit.md).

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

## Result: it does not hold

A simulation, seeds 21 to 26. Share of points whose truth is inside the margin;
"affected" is high or low ground for the air, the moving patch for the ground.

| attack | 6 months: all / affected | 12 months | 24 months |
|---|---|---|---|
| none | 95.6 % | 97.3 % | 98.5 % |
| air follows relief, mild | 95.1 / 94.6 % | 96.6 / 96.6 % | 98.6 / 99.1 % |
| air follows relief, strong | 93.4 / **90.4 %** | 95.4 / 94.1 % | 98.3 / 98.5 % |
| air follows relief, seasonal | **87.5 / 78.0 %** | 93.5 / **89.2 %** | 97.4 / 96.3 % |
| no winter images | 95.5 % | 95.0 % | 97.8 % |
| no winter, 30 % of the rest lost | 97.5 % | 97.5 % | 97.2 % |
| seasonal ground, 5 mm | **91.3 / 71.1 %** | **89.5 / 61.1 %** | 97.9 / 95.7 % |
| seasonal ground, 15 mm | **80.1 / 36.9 %** | **74.1 / 19.8 %** | **92.4 / 65.5 %** |
| all together | **82.0 / 69.1 %** | **88.3 / 83.3 %** | 95.6 / 94.0 % |

Bold is below the 93 % of the rule.

- Missing images do not break it: the margin widens (6 months: 14 to 19 or
  21 mm a year).
- Air that follows the relief breaks it when it changes with the seasons and
  there is a year or less. False alarms on still ground rise from 3.8 to 13.3 %
  at 6 months.
- Ground that moves with the seasons breaks it worst. With a year of images and
  15 mm, only 1 point in 5 of the moving patch has its steady rate inside the
  margin. The rate shown is mostly right about the slope over the dates seen
  (97 to 99 % inside): what fails is reading it as the rate of the years to
  come. A short history cannot tell a season from a trend.
- So 94 to 96 in 100 may only be said of steady motion without seasonal air. It
  must not be quoted for a real place.

Not tried: fewer than 6 months, air correlated from pass to pass without a
yearly cycle, errors of the reference area, and unwrapping errors. The sizes of
the attacks are chosen here, not measured in Chile.

```
for s in 21 22 23 24 25 26; do
  for v in "full" "winter MISSING=0" "thin MISSING=0.3"; do
    set -- $v
    env $2 FIRST=$s PASSES=61 DUMP=dir/$1 \
      cargo run --release -p suelovivo-timeseries --example detect -- 1
  done
done
cargo run --release -p suelovivo-timeseries --example attack -- dir
```
