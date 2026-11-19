# Phase 01.2 deferred items

Out-of-scope discoveries logged during execution. They are not fixed here.

## From plan 06

- **Seafloor-age step at plate boundaries (offshore, not coastal).** Where young
  and old oceanic crust meet at a plate boundary, the upsampled `tectonics/crust_age`
  gives a crust elevation step of about 390 m per 400 m cell (seed 1 at 16384
  blocks, at an ocean-ocean subduction front, without the trench). With the trench
  it is 402 m. The coastal-step check does not cover it (it is far from any coast).
  The trench term itself steps at most 187 m. Candidate owner: a later relief or
  ocean plan, if offshore steps start to matter.
- **High `crust.te_m` can push elevation out of range.** At the default
  `flow_length_m` (100 km), `te_m` near its 80 km cap stiffens the plate so much
  that 75 km belts could exceed the 9000 m `crust/elevation` cap. Generate then
  fails with a range error and writes nothing wrong. `te_m` keeps the plan's
  5000..=80000 range. Revisit if a survey needs high Te.
- **Coastal-step limit is at the 400 m cap.** The proposed L is exactly 400 m
  (S0 171.3 m). If plan 11's 24-seed survey finds S0 above 200 m, L would be
  450 m, over the cap. The plan-06 gate then applies (stop and report).
