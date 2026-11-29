# New engine section (Phases 02.4 to 02.8): decisions so far

Running log of Connor's decisions for the physical tectonic engine. Research: `research/2026-11-28-tectonic-engine-options-findings.md`. Roadmap: repo `.planning/ROADMAP.md`, Phases 02.4 to 02.8.

## Decided by Connor

| # | Date | Decision |
|---|---|---|
| 1 | 2026-11-28 | **Try the physical simulation route.** Swap the plate history for a physics-based one, in the same repo. This invokes the fallback DEC-P12-01 reserved. |
| 2 | 2026-11-28 | **Front-runner model:** real physics for plates and continents (force-balanced plates, thin viscous sheet) over a mantle solved per depth layer. True 3D convection is parked on cost. |
| 3 | 2026-11-28 | **Feel:** realistic, with a fantastical feel. Getting somewhere should feel like travel, and the world should look epic from afar for players with Voxy. |
| 4 | 2026-11-28 | **Gameplay to design for:** Create Aeronautics airships, Create-heavy play, trains and Loconautics. |
| 5 | 2026-11-28 | **Ambition:** proper geography as in the phased plan, with the grandness of Earth: fjords, deltas, mesas, plateaus, huge mountains. The landform list is the vision register (`.planning/VISION-REGISTER.md`, 629 items). |
| 6 | 2026-11-28 | **Four judging rules approved:** horizon rule (the next big landform is visible before it is reached); walls, not spikes (ranges rise as high fronts out of flat ground); routes exist (every range can be crossed, every basin reached); reads from the air (the geography makes sense as one system from altitude). |
| 7 | 2026-11-28 | **Passes promoted.** Register item V15.004 (saddles, cols, passes, notches and gaps) moves from undecided to committed. |
| 8 | 2026-11-28 | **Ozark-type and Appalachian-type ranges and foothills are wanted.** |
| 9 | 2026-11-28 | **Roadmap:** Phases 02.4 onward become the new engine section and replace the earlier Phase 02.4 (mountain belts and Minecraft-scale relief). |
| 10 | 2026-11-28 | **No full adapter at the swap.** Fields that are already physical pass straight through (crust type, thickness, age, strain, fold direction, closing and shear rates, boundary distance, deformation age, sediment cover). A permanent belt classifier supplies belt type and the event log. The rule leftovers (`wedge_position`, `belt_pos`, `belt_fill`, regime codes) are uprooted, and fold and foothill placement reads strain. Accepted cost: the first A/B flyover compares two changes at once. |
| 11 | 2026-11-28 | **Calderas, hotspot lava plains, geysers and hot springs stay deferred until after the POC** (register family V20), on the condition that they can be added later. To keep that true, Phase 02.4 records hotspot tracks on continental crust (position and age) even though nothing draws them yet. Swell and hotspot targets: `research/2026-11-28-mantle-swell-and-hotspot-targets.md`. |

## Proposed by Claude, not yet confirmed

| Proposal | Where |
|---|---|
| Phase split: 02.4 layered mantle and subduction on today's history; 02.5 lithosphere spike with a go or no-go; 02.6 history swap (pass-through, belt classifier, A/B flyover); 02.7 belts, foothills and old ranges (carries the earlier 02.4 goal, baseline and criteria); 02.8 lithosphere with memory, optional | ROADMAP |
| The kinematic history stays selectable as the baseline until the physical one wins a flyover, and keeps its own fold placement while it does. If the spike fails, the section continues as physics modules on the kinematic history | ROADMAP 02.4 shared context, 02.6 |
| Keep distances near today's; spend the effort on belt height and sharp mountain fronts, since long views make closeness less necessary | chat |
| Appalachian type: old collision belts keep a decayed root, fold grain and hard and soft rock bands in 02.7; Phase 3 erosion cuts the ridges and valleys | ROADMAP 02.7 |
| Ozark type: broad domes and arches that are not fold belts in 02.7; Phase 3 dissects them into hill country | ROADMAP 02.7 |
| Foothills: a foreland fold-thrust belt at each active belt front in 02.7 | ROADMAP 02.7 |
| Belt continuity restored in 02.7 from the earlier Phase 02.4 text: one continuous high body along strike with saddles in it, not a broken chain | ROADMAP 02.7 |

## Still open

- Does a coarse erosion and sediment step go inside the history, or does the orogen size law take a fixed erosional efficiency until Phase 3?
- May the 10 minute creation bar loosen? It sets the resolution the continent solve can afford.
- Does relief inside a 400 m cell stay in 02.7 or follow Phase 3 drainage, as the sub-cell findings recommend?
- Is physics modules on the kinematic history an acceptable outcome if the spike fails?
- Numbers for the passes check (saddle depth and spacing).
- The baseline sampling scripts for the flatness and belt measurements are kept outside the repo; they are needed for the before-and-after check in 02.7.
