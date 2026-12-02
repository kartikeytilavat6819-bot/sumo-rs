# Platoon `gap_count` (0x180386360)

Verdict: **N-1 is correct, 4N-1 was wrong.** `src/platoon.rs` is fixed.

## Decompiled evidence

`D:\ptv-re\decomp\Simulation\functions\0x180386360.c`:

```c
 60    lVar5 = *(longlong *)(this + 0x10);          // recordsEnd
 42    plVar8 = *(longlong **)(this + 8);           // recordsBegin
 64      dVar10 = *(double *)(this + 0x20) -
 65               (dVar11 * dVar11 *
 66               (double)((lVar5 - (longlong)plVar8 >> 3) * -0x3333333333333333 - 1)) /
 67               (dVar10 + dVar10);
```

## Why N-1

- The whole subexpression is `longlong` arithmetic; the `(double)` cast comes last.
  There is no floating `0.8` anywhere, and no high-half product (`SUB168`/`CONCAT`), so
  this is a plain wrapping 64-bit `imul`.
- `-0x3333333333333333` = `0xCCCCCCCCCCCCCCCD` = the inverse of 5 mod 2^64
  (5 * 0xCCCCCCCCCCCCCCCD = 4*2^64 + 1). Multiplying by it divides exactly by 5.
- Records are 0x28 = 40 bytes. `bytes >> 3` = 5N, times 5^-1 = N, minus 1 = **N-1**.
  This is the usual MSVC code for `(end - begin) / sizeof(Record)`, i.e. `size() - 1`.
- The 4N-1 reading treats the constant as "x 4/5". The magic number for x*4/5 needs the
  high half of a 128-bit product plus a shift; the low half used here gives exact division.
  `clean/CMotionCalculatorForLastVehicle_ComputeAcceleration.cpp:37,74` and
  `clean/recovered.cpp:276` carry the same mistake, and so does the "Resolution" section of
  `audit.md`. Those files were not edited.

## Change

- `platoon.rs`: `gap_count = ((bytes >> 3).wrapping_mul(-0x3333333333333333) - 1) as f64`
  (same as `records.len() - 1`). Signature is unchanged.
- Test `last_vehicle_commits_to_the_recovered_hard_brake`: with the old inputs N-1 gives
  brake = 0, so it skips the early return and returns 0.0. `v1.front_coord` 150 -> 190
  (free_dist 10): brake = 2 - 10*10*2/20 = **-8.0**. The old formula gives -10, so the
  test still covers the hard-brake branch and now tells N-1 apart from 4N-1.
- `cargo test -p vissim_w74 --lib platoon`: 3 passed.
