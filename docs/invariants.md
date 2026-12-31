# What must hold for the person looking at the map

Properties that hold for every input, not for chosen examples. Each is tested
with generated inputs; a counterexample is a defect until shown otherwise.

"Rate" and "margin" are `velocity` and `velocity_ci95` of `Network::invert`.
"Assert" means the page says or draws that the ground moves.

1. **No rate without its margin.** Rate, standard error and margin are all
   present or all absent; the margin is never below 1.95 standard errors; fewer
   than five dates, or less than the shortest span, give neither. A point whose
   own history holds no rate (those two, or the last date unmeasured) is not
   written with one, and the page neither paints nor says it, whoever wrote the
   scene.
2. **More noise never narrows the margin.** The same history with its noise
   multiplied by k > 1 keeps a margin at least as wide, or has none. This holds
   too when the noise is large enough for observations to be rejected.
3. **Removing data never buys certainty the data does not hold.** With dates
   lost at random, a gap in the middle or pairs missing, the margin still holds
   the truth, at least 92 times in 100. Without the last dates the typical margin
   does not narrow. (Elsewhere it may: the remaining dates are tied by longer
   pairs, and the true error falls with it.)
4. **No data is never drawn or said as still.** A date nothing ties to the first
   is missing, never zero; a point with nothing usable has no value; a missing
   value survives encoding as missing and is hatched, not white.
5. **Nothing smaller than its margin is asserted.** After rounding and encoding,
   a movement below its margin is still not stated as a movement.
6. **Sign and units go and come back.** Negating every observation negates the
   rate and keeps the margin; adding a consistent steady motion adds exactly its
   rate; encoding returns each measured value within half a step, with its sign.
   A margin is not a measured value: what is read back is never below what was
   stored, compared exactly in `f32`; it is never stored as zero, and one that is
   not above zero is stored as missing.
7. **A tiny change in the input does not turn the answer around.** Changing
   observations by a micrometre changes rate and margin by little, and never
   turns "towards" into "away".
