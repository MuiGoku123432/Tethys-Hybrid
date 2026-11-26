# Deferred items (phase 02.2)

## Plan 02.2-02

- **`world_histories_keep_distinct_event_ids_and_trace_thickened_crust` fails its last assertion (`no microcontinent rifted off`) at 98,304 blocks.** It fails identically on the plan 02.2-01 head (a318a29, before any relict code) on seed 1, and no seed scanned at 98,304 blocks (1, 2, 3, 5, 2444543505858278042) rifts a microcontinent off since the 2025-11-25 retuning ("smaller, more numerous continents"). Every assertion before it passes with relict belts (more than 255 events, no reuse, all thickened continental crust traced to a logged event, codes 1, 2, 3 and retro-arc present). Not caused by this plan; the plan's verify list assumed it passed. Left unchanged; to decide is whether the assertion should move to 196,608 blocks (where slivers do appear, survey: 0 to 1 per seed) or be dropped.
