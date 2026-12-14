# Backlog

What is in the code and was not run on a device, or not far enough to
say that it works, and what was put off. Take an entry out when it was
seen on a device, and write what was seen where it belongs in `docs/`.

## Not tried on a device

Time base and trigger:

- The check of `bak` at the slow time bases (`Fpga::wrong_post`): a
  capture whose end is not `bak` after its trigger is dropped and `pre`
  and `bak` are written again. Move the trigger left and right a few
  times at 200 ms/div; the console says `written again` when it acts,
  and the capture after that has to have its edge at the mark.
- The second start, 20 ms after one that came after other writes: that
  it is heard is a guess.
- The normal sweep at 200 ms/div and slower with the trigger moved: the
  edge at the mark in every capture. Only the auto sweep was run there,
  which goes on without a trigger when the signal is slower than about
  2 Hz.
- `Enter` after `Time` (the trigger back in the middle) and after `Trig`
  (the level half way up the signal).
- The trigger nine divisions from the middle, and a move of it while
  the scope is stopped.
- The trigger on a signal on CH2; it was run with nothing connected
  there.
- Both channels in the scan and in the roll.
- Time bases slower than 1 s/div.
- The sample rates of 2 us/div, 10 us/div to 200 us/div and 2 ms/div to
  50 ms/div: captures came, the rate was not measured.
- How the two halves of the ADC differ on CH2 with the interleaved
  sampling, and its correction from the calibration.

## Known and not done

- A start that is not heard below 1 ms/div, where a capture is shorter
  than the 20 ms after which it is looked for: the capture of before is
  read once more.
- A write of a register other than `06` and `08` that is not heard is
  not found out, see "A write may not be heard either" in
  `docs/quirks.md`.
- In the roll the marks of the trigger stay on the screen and mean
  nothing.
- The line of the console once a second still has `first edge` and
  `even less odd`, which were for finding out the interleaved sampling.
