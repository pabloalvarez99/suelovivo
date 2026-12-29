# The Illapel command

```sh
cargo run --release -p suelovivo-illapel --bin illapel -- OUTPUT_DIR [CACHE_DIR]
```

It searches the ASF catalogue for the Sentinel-1 bursts along the coast of the
2015-09-16 Illapel earthquake, takes the last pass before and the first after it
(2015-08-24 and 09-17 descending, 08-26 and 09-19 ascending), downloads them
once, and writes `illapel-ascending.png` and `illapel-descending.png` with a text
report each.

The search and the terrain model need no account. The radar bursts need a free
NASA Earthdata login in `~/.netrc`:

```
machine urs.earthdata.nasa.gov login USER password PASSWORD
```

`curl` reads it; the program never sees it. There are 11 burst pairs, about
155 MB per file, so around 3.5 GB.

## What the images are

Wrapped phase. One colour cycle is 27.7 mm of change in distance to the
satellite along its line of sight. It is not vertical motion, carries no margin
of error, includes the atmosphere of both dates and has not been compared with
GPS. Orbits are the ones in the product annotation, not the precise ones, which
may leave a gentle ramp. They are for looking at locally, not for publishing as
measurements.

## What has been checked

`tests/simulated.rs` runs the same path on simulated files in the format ASF
serves (burst metadata XML around the annotation, one `CInt16` TIFF per burst),
two consecutive bursts per direction, and compares the result with the injected
ground motion: 0.11 rad rms, more than two rings, both directions.

Not checked: any real burst file. The wrapper layout follows the reader in ASF's
[burst2safe](https://github.com/ASFHyP3/burst2safe); the first real run may
still find differences. The simulation has no atmosphere, orbit error or water.
