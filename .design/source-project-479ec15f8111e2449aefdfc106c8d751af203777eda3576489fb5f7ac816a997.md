# Findings: mantle swell and hotspot targets (Phase 02.4)

**Question:** how high and wide should mantle-driven swells be, and what does a continental hotspot such as Yellowstone leave behind?
**Date:** 2026-11-28. **Status:** first pass; targets for Phase 02.4 to tune toward.

**Evidence tags:**
- **(R)** *read in the Tethys repo* this session.
- **(D)** *from abstracts, search excerpts or page summaries*. No paper was read in full.
- **(E)** *my estimate or judgement*.

Nothing was built.

## Short answer

- **Swells are broad and gentle.** They steer rivers and decide what erodes; they are not scenery underfoot.
- **In a physical model these are targets, not settings.** Swell size comes out of plume strength, plate speed and the softness of the upper mantle. Tune those until the outputs land in the ranges below.
- **A swell needs a rate and an age,** not only a height, or Phase 3 erosion has nothing to respond to.
- **Continental hotspots are missing today.** A plume under a continent builds nothing.
- **Calderas, hotspot lava plains, geysers and hot springs stay deferred until after the POC** (user, 2026-11-28). Phase 02.4 keeps a hotspot track record on continents so they can be added later.

## 1. Swell targets

| Kind | Real Earth | Tethys target (E) |
|---|---|---|
| Broad swells and basins | Peak amplitudes about +/-1 km at wavelengths near 1,000 km, from oceanic residual depth (Hoggard, White and Al-Attar 2016) (D). Models had predicted about +/-2 km at 10,000 km; the observed amplitude at that wavelength is smaller, about +/-500 m per the intraplate findings (D) | 300-1,000 m high, 400-1,000 km across |
| Ocean hotspot swells | 500-1,200 m high, 1,000-1,500 km wide (Crough 1983, via King and Adam 2014) (D); Hawaii about 1 km high and 1,000 km wide (D) | 400-800 m high, 300-600 km across, stretched downstream of the plume |
| Continental hotspot bulge | Yellowstone: about 600 m high over a region about 600 km wide, centred on the caldera (D) | Same class as the row above |
| Growth rate | 50-150 m/Myr (African and Arabian uplift, `2026-11-28-intraplate-uplift-findings.md`) (D) | Unchanged |

The Tethys column is scaled to continents of 1,000-2,500 km.

At 25 m per block across and 5 m per block up, a 600 m swell is 120 blocks of height over about 24,000 blocks of ground: a slope near 1 in 170, invisible on foot (E). What it does (E):

- Rivers run off a swell in all directions and pool in the basins between swells.
- A rising swell makes rivers cut down, which is the route to canyon country and to Ozark-type dissected uplands in Phase 3.

## 2. What a continental hotspot leaves (Yellowstone)

| Feature | Value | Tag |
|---|---|---|
| Track | A line of silicic volcanic centres, older to the southwest, about 800 km long and 16-17 Myr old | D |
| Plate speed | About one inch per year, so roughly 25 km (1,000 blocks) per Myr | D, E for the conversion |
| Eruptions | Dozens over 16.5 Myr, each leaving a caldera up to a few tens of miles wide; many overlap | D |
| Recent calderas | Yellowstone caldera 85 x 45 km (0.64 Ma); Henry's Fork 16 km (1.3 Ma); a 75-95 x 40-60 km set of segments (2.1 Ma) | D |
| Sinking behind | Elevation falls about 1,300 m in total along the Snake River Plain, measured from the raised active end, as the plate cools after passing the hotspot. Most of that fall is the bulge going away; it is not 1,300 m below the surrounding ground | D; the reading is E |
| Lava plain | The older calderas are buried under younger basalt and sediment. The eastern Snake River Plain is a low corridor that cuts across the surrounding ranges, parallel to plate motion | D |
| Bow wave | A parabola of high ground and earthquakes wraps around the low plain | D |
| Start of the track | The oldest calderas formed 16.5-15.5 Ma in the waning stage of flood basalt volcanism | D |

Caldera sizes in general (D): above about 1 km, the largest tens of km; shield-volcano calderas 1-5 km; resurgent calderas 15-100 km. Crater Lake has 600 m of water with caldera walls another 600 m above it. Valles Caldera's resurgent dome stands about 1,000 m above the caldera floor.

In blocks (E): the Yellowstone caldera is about 3,400 x 1,800 blocks with rim walls of 40-120 blocks.

**Tethys target for the track (E; corrected 2026-11-29, user-approved):**

| Quantity | Target |
|---|---|
| Sink below normal ground | About 400 m, reached with the square root of age by about 16 Myr and held after that |
| Ribbon width | About 100 km in total (half-width 50 km); the real plain is roughly that wide, from memory |
| Cap | Never more than half the ground's height above sea level, and nothing at or below sea level. This is the rule `swell_at` already uses, so a track cannot take land under water |
| Total fall along the track | About 1,000-1,200 m, from a 600-800 m bulge at the active end down to the sunken old track |

The first version of this note gave only the 1,300 m figure. The Phase 02.4 plan read it as a sink below normal ground, 300 km wide and never recovering, which would have cut seaways through continents. Plan 02.4-04 and 02.4-RESEARCH.md were corrected with this note.

Why it matters for the four rules (E):

- *Routes exist:* a hotspot lava plain is a flat, low corridor through mountain country, a natural railway route.
- *Reads from the air:* a caldera with a lake, a bulge and an ageing trail is legible from altitude.

## 3. Tethys today (R)

- 3 to 8 plumes per world, fixed in the world frame (`features.rs`, `PLUMES`).
- A plume drops a volcano on the passing plate every 2 Myr (`PLUME_INTERVAL_MYR`), 15-50 km across (`HOTSPOT_SIZE_KM`), so a moving plate carries a chain that ages away from the plume.
- A plume under continental crust builds no edifice (`2026-11-28-intraplate-uplift-findings.md`, section 5).
- The continental swell is noise near a 1,000 km wavelength, added to elevation with no rate, age or cause (same source).

## 4. Scope

| Item | Where |
|---|---|
| Swells with a rate and an age; plume positions plates drift over; the bulge at the active end; sinking along the track | Phase 02.4 (mantle solve) |
| Hotspot track record on continental crust: position and age, drawn by nothing yet | Phase 02.4, so later work has what it needs |
| Calderas, hotspot lava plains, flood basalt plateaus, geysers, hot springs | Deferred until after the POC (register family V20; user 2026-11-28) |

How the deferred items can be added later (E):

- As a process, not a stamp: a plume under a continent accumulates a magma budget; when it is full it erupts, the roof collapses in proportion to the volume erupted, and later lava fills older calderas. That keeps the no-scene-specific-code rule.
- As a new stage or pass placed before erosion, so rivers respond to it.
- Cost of adding it later: world bytes change, so worlds made before it regenerate.

## Sources

- Hoggard, White, Al-Attar (2016). *Global dynamic topography observations reveal limited influence of large-scale mantle flow.* Nature Geoscience. https://core.ac.uk/download/44296225.pdf
- Hoggard et al., *Oceanic residual depth measurements, the plate cooling model and global dynamic topography.* JGR. https://www.repository.cam.ac.uk/handle/1810/263081
- King, Adam (2014). *Hotspot swells revisited.* PEPI. https://vtechworks.lib.vt.edu/handle/10919/103026
- Hawaiian swell scaling laws (about 1 km high, 1,000 km wide). https://durham-repository.worktribe.com/OutputFile/1572226
- *The Yellowstone hotspot*, journal abstract received 1993 (800 km track, 600 m bulge over 600 km, 1,300 m topographic decay). Probably Smith and Braile, 1994; the authors were not shown on the page read. https://www.slideshare.net/geottico/the-yellowstone-hotspot-63618744
- USGS Yellowstone Volcano Observatory. *A window into Yellowstone's interior, part I.* https://www.usgs.gov/observatories/yvo/news/window-yellowstones-interior-part-i-how-yellowstone-shapes-western-usa ; *Summary of Yellowstone eruption history.* https://www.usgs.gov/volcanoes/yellowstone/science/summary-yellowstone-eruption-history ; map of the hotspot path. https://www.usgs.gov/media/images/map-showing-path-yellowstone-hotspot
- Wikipedia, *Yellowstone hotspot* (Snake River Plain, Nevada-Oregon calderas). https://en.wikipedia.com/wiki/Yellowstone_hotspot
- US National Park Service, *Calderas* and *Resurgent calderas.* https://home.nps.gov/articles/000/calderas.htm ; https://home.nps.gov/articles/000/resurgent-calderas.htm
- San Diego State University, *Calderas* (Crater Lake, shield calderas). https://volcanoes.sdsu.edu/Calderas.html
- National Geographic, *Types of calderas* (resurgent calderas 15-100 km). https://education.nationalgeographic.org/resource/types-calderas/
- Tethys repo: `tethys-engine/src/stages/tectonics/features.rs`, `stages/crust.rs`.
