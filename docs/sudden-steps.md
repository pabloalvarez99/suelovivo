# Sudden steps between two passes

The `steps` and `sudden` tables here were measured with the straight-line rate,
at commit 82b4bce, and reproduce there. Since then a history under 360 days gets
no rate at all, so on these short stacks the program no longer says "still".

## The negative result

A block with a sharp edge that drops by a whole number of cycles (27.7 mm in
line of sight) between two passes leaves every wrapped phase exactly as still
ground does. No processing of one viewing geometry can tell them apart. With 3,
5, 8 or 20 dates, no triplet failed for a sudden step of one or two cycles, and
99.6 to 99.8 % of a two-cycle step read as still
(`cargo run --release -p suelovivo-timeseries --example steps -- 2 <dates>`,
phase-only simulation). More dates do not help.

## Limit: a second orbit does not find most of them

Looking from a second orbit with another incidence does **not** discover most
hidden steps. With 3 mm rms of delay per date, the best case tried found 10 %
of a two-cycle step and every other case about 1 %, close to its own false
alarms (table below). A sudden step that reads as still should be assumed to
stay that way, with one orbit or two.

## Limit: one jump is given a yearly rate

Still ground that drops 20 mm once, half way through a year and a half, gets a
yearly rate beyond its margin, as if it had been sinking all along
(`one_sudden_jump_is_given_a_rate` in `crates/timeseries/src/tests.rs`). There is
no detector for it. So every reading of a rate says that it is an average, which
one sudden jump can also give, and to believe new cracks over the map.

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

## Results

Simulations only; 2 threads. None of this is a bound for real images.

### Steps that are not whole cycles

`cargo run --release -p suelovivo-timeseries --example sudden -- 4`, a sharp block, 8 dates, phase only.

| cycles | real | air rms, mm | shown, median | shown, 5-95 % | wrong direction |
|---|---|---|---|---|---|
| 0.3 | 8.3 | 0 | 8.3 | 7.2 to 9.4 | 0 % |
| 0.3 | 8.3 | 3 | 8.3 | 5.0 to 11.8 | 0 % |
| 0.5 | 13.9 | 0 | 13.5 | -0.7 to 15.0 | 13 % |
| 0.5 | 13.9 | 3 | 8.3 | -2.6 to 16.5 | 23 % |
| 0.7 | 19.4 | 0 | -8.3 | -9.4 to -7.2 | 100 % |
| 0.7 | 19.4 | 3 | -8.3 | -11.7 to -4.8 | 100 % |
| 1.3 | 36.1 | 0 | 8.3 | 7.2 to 9.4 | 0 % |
| 1.3 | 36.1 | 3 | 8.3 | 5.0 to 11.8 | 0 % |
| 1.5 | 41.6 | 0 | 13.5 | -0.7 to 15.0 | 13 % |
| 1.5 | 41.6 | 3 | 8.3 | -2.6 to 16.5 | 23 % |
| 1.7 | 47.1 | 0 | -8.3 | -9.4 to -7.2 | 100 % |
| 1.7 | 47.1 | 3 | -8.3 | -11.7 to -4.8 | 100 % |
| 2.4 | 66.6 | 0 | 11.1 | 10.0 to 12.2 | 0 % |
| 2.4 | 66.6 | 3 | 11.1 | 7.7 to 14.6 | 0 % |

Beyond half a cycle (13.9 mm) a sudden sharp step shows as something else:
never more than about 15 mm in these runs, whether the ground dropped 36 or
67 mm, and at 0.7 and 1.7 cycles it shows as **uplift**. "It can look much
smaller than it was" is true, and it can also look like it moved the other way.
A step under half a cycle comes out right.

### A second orbit

Same command, rules above.

| cycles seen by A | B, degrees | air rms, mm | read as still by A | of those, discovered | false alarms |
|---|---|---|---|---|---|
| 1 | 43 | 0 | 100 % | 49.2 % | 0.04 % |
| 1 | 43 | 3 | 98 % | 1.4 % | 1.16 % |
| 1 | 43 | 6 | 97 % | 0.8 % | 1.61 % |
| 1 | 38 | 0 | 100 % | 1.6 % | 0.04 % |
| 1 | 38 | 3 | 98 % | 0.5 % | 1.05 % |
| 1 | 38 | 6 | 97 % | 0.6 % | 1.52 % |
| 1 | 33 | 0 | 100 % | 0.0 % | 0.04 % |
| 1 | 33 | 3 | 98 % | 0.6 % | 1.02 % |
| 1 | 33 | 6 | 97 % | 0.7 % | 1.48 % |
| 2 | 43 | 0 | 100 % | 100.0 % | 0.04 % |
| 2 | 43 | 3 | 98 % | 10.3 % | 1.16 % |
| 2 | 43 | 6 | 97 % | 2.0 % | 1.61 % |
| 2 | 38 | 0 | 100 % | 35.7 % | 0.04 % |
| 2 | 38 | 3 | 98 % | 1.0 % | 1.05 % |
| 2 | 38 | 6 | 97 % | 0.7 % | 1.52 % |
| 2 | 33 | 0 | 100 % | 0.0 % | 0.04 % |
| 2 | 33 | 3 | 98 % | 0.6 % | 1.02 % |
| 2 | 33 | 6 | 97 % | 0.7 % | 1.48 % |

It works only with no atmosphere, which does not exist. With 3 mm rms of delay
per date it discovers 10 % of a two-cycle step at 43 degrees, 1 % at 38, and
about as many as it raises false alarms on still ground in the other cases.
Not worth putting in the viewer as it stands.

### Loss of coherence as a warning

`cargo run --release -p suelovivo-timeseries --example edge_coherence -- 8`,
simulated SAR, rules above.

| radius, m | cycles | scenes that warn | control discs that warn | low pixels in the disc | pixels in the disc |
|---|---|---|---|---|---|
| 300 | 0 | 0/8 | 1/8 | 1.2 | 311 |
| 300 | 1 | 8/8 | 1/8 | 9.4 | 311 |
| 300 | 2 | 8/8 | 2/8 | 97.0 | 311 |
| 100 | 0 | 0/8 | 0/8 | 0.1 | 34 |
| 100 | 1 | 8/8 | 0/8 | 23.5 | 34 |
| 100 | 2 | 8/8 | 0/8 | 33.8 | 34 |
| 50 | 0 | 0/8 | 0/8 | 0.0 | 18 |
| 50 | 1 | 8/8 | 0/8 | 12.1 | 18 |
| 50 | 2 | 8/8 | 0/8 | 15.2 | 18 |

For narrow but smooth bowls of one or two cycles, every scene warned, none did
when nothing sank, and 4 of 72 control discs did (all at the largest size, where
the disc holds 311 pixels). It says that something changed, not how much.

Two limits. A block with a sharp edge and a whole number of cycles has, away
from the edge itself, the phase of still ground, so this loses nothing there;
simulated below: no scene warned. And real images lose coherence for many
other reasons (vegetation, snow, water, works), none of them simulated: false
alarms will be far more common than here.

## Making the coherence warning face other causes

Rule written and committed before the program. The detector is the one above,
unchanged: a pixel is low below the 1st percentile of the still ground of its
scene, and a disc warns with 4 low pixels.

- 8 simulated pairs. Each cause is put at the centre of the scene and judged in
  a disc there of radius 300 m (200 m for the 100 m bowls, as before).
- Vegetation: the second pass keeps 0.7 or 0.4 of its likeness over a patch of
  radius 150 or 600 m, fading out at its edge.
- Rain: likeness 0.6 over the whole scene, or over a cell of radius 600 m.
- Works: a square of 150 m side whose surface is new in the second pass.
- Sharp blocks: a square of 300 m side whose phase moves by 0.25, 0.5, 1 or 2
  cycles and nothing else changes.
- Sinking: Gaussian bowls of radius 100 m, one or two cycles, alone, under rain
  over the whole scene (0.6) and inside a patch of vegetation (600 m, 0.7).
- A new surface is the speckle of an independent simulated scene, mixed in so
  that the likeness is the number given.
- The warning tells causes apart only if every kind of sinking warns in at least
  80 % of scenes and every cause that is not sinking in at most 10 %. Otherwise
  it may only say: "here the signal changed; it can be vegetation, rain or
  works; look at the place".

### Results against other causes

`cargo run --release -p suelovivo-timeseries --example other_causes -- 8`,
simulated SAR.

| cause | sinking | scenes that warn |
|---|---|---|
| nothing | no | 0/8 |
| vegetation, radius 150 m, likeness 0.7 | no | 8/8 |
| vegetation, radius 150 m, likeness 0.4 | no | 8/8 |
| vegetation, radius 600 m, likeness 0.7 | no | 8/8 |
| vegetation, radius 600 m, likeness 0.4 | no | 8/8 |
| rain everywhere | no | 0/8 |
| rain cell, radius 600 m | no | 8/8 |
| works, 150 m square | no | 8/8 |
| sharp block sinking 0.25 cycles | yes | 8/8 |
| sharp block sinking 0.5 cycles | yes | 8/8 |
| sharp block sinking 1 cycles | yes | 0/8 |
| sharp block sinking 2 cycles | yes | 0/8 |
| bowl of 1 cycles | yes | 8/8 |
| bowl of 1 cycles under rain | yes | 4/8 |
| bowl of 1 cycles in vegetation | yes | 8/8 |
| bowl of 2 cycles | yes | 8/8 |
| bowl of 2 cycles under rain | yes | 8/8 |
| bowl of 2 cycles in vegetation | yes | 8/8 |

**It does not tell causes apart.** Vegetation, a rain cell and works warned in
every scene, as sinking did; the criterion fails by far. A warning is to be
read only as "the signal changed here".

It also misses: a sharp block of one or two whole cycles never warned, and rain
over the whole scene hid a one-cycle bowl in half of them. No warning is not
evidence that nothing moved. The wording shown should therefore keep the ground
among the possible causes: a list of only vegetation, rain and works would let
a reader rule out movement.
