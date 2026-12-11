<p align="center"><img src="docs/assets/tethys-banner.jpg" width="100%" alt="Tethys concept artwork"></p>

# Tethys

*What if Minecraft generated not just terrain, but the geographical systems responsible for that terrain?*

Follow a river inland from a mangrove coast, past a lake and into a canyon. In Tethys Studio, rewind the canyon's history. Was the river already there when the mountains rose? Did it cut down through resistant rock, turn aside or lose a tributary to another basin? **The Living Watershed** is our first test of that promise.

**Tethys 2.0 is at architecture review.** This independent WIP contains the design, evidence, a small authored sampling example and the experiments that will decide what to build. The banner and logo are original project concept art. The field guide identifies captures from the earlier generator.

- **Explore the world we want.** Active and ancient ranges, mesa country, saline basins, fjords, barrier islands and hotspot chains all have different histories. Ordinary plains, sheltered harbors and buildable terraces give players a reason to stay. [Landform catalogue and Americas analogues](docs/VISION.md)
- **Review the design.** Train a local terrain refiner against real geography and simulated watersheds. Keep water, rock, sediment and the identity of every outlet under explicit geological control. Minecraft, Studio and headless tools read the same saved result. [Architecture](docs/ARCHITECTURE.md) · [Scientific AI](docs/SCIENTIFIC_AI.md)
- **See the engine in pictures.** Follow a river through uplift, refinement and terrain streaming in the [visual explainers](#visual-explainers).
- **Begin implementation after review.** Start with a tiny watershed sample that a CLI and Studio reader can agree on, including a river above sea level. [Milestone and next prompt](docs/plans/PHASE_1_LIVING_WATERSHED.md) · [Roadmap](docs/ROADMAP.md)

## Original design documents

- [Product vision](docs/reference/original-design/VISION.md) — the player journey, landform catalogue and Americas analogues.
- [Technical design](docs/reference/original-design/DESIGN.md) — the original proposal for coupled geology, world scale, and Minecraft integration.
- [Architecture and scientific AI](docs/reference/original-design/ARCHITECTURE_AND_AI.md) — the five geographical levels, shared history clock, model training, and Tethys Studio.

## Visual explainers

Browse the PNG previews on GitHub. For the interactive figures, download the rendered HTML and open it in a browser.

| Presentation | Rendered HTML | PNG previews | Editable source |
|---|---|---|---|
| Living Watershed · v2 field guide | [HTML](docs/visuals/field-guide.html) | [1](docs/visuals/field-guide.sheet.png) · [2](docs/visuals/field-guide.sheet-2.png) · [3](docs/visuals/field-guide.sheet-3.png) | [Source](docs/visuals/field-guide.src.html) |
| Tethys Next · original design conversation | [HTML](docs/reference/original-design/visuals/design-conversation/tethys-next.html) | [1](docs/reference/original-design/visuals/design-conversation/tethys-next.sheet.png) · [2](docs/reference/original-design/visuals/design-conversation/tethys-next.sheet-2.png) · [3](docs/reference/original-design/visuals/design-conversation/tethys-next.sheet-3.png) | [Source](docs/reference/original-design/visuals/design-conversation/tethys-next.src.html) |
| Phase 0 · architecture audit | [HTML](docs/reference/original-design/visuals/phase-0/tethys-new-architecture.html) | [1](docs/reference/original-design/visuals/phase-0/tethys-new-architecture.sheet.png) · [2](docs/reference/original-design/visuals/phase-0/tethys-new-architecture.sheet-2.png) · [3](docs/reference/original-design/visuals/phase-0/tethys-new-architecture.sheet-3.png) | [Source](docs/reference/original-design/visuals/phase-0/tethys-new-architecture.src.html) |

## Project history

The earlier Rust engine, viewer and NeoForge integration are preserved in the [research archive](https://github.com/MuiGoku123432/Tethys-Hybrid/tree/743f5d79e04b045161dec9ff359a29a2b99198c8). Selected results, failures and source locations travel with this branch. [Phase 0 synthesis](docs/research/PHASE_0_SYNTHESIS.md) · [Legacy inventory](docs/research/LEGACY_COMPONENT_INVENTORY.md)

Tethys began with work on a FreeTerraForged fork. Portolan and TerraForged helped frame the original question about generating whole continents. Scientific references and measured comparisons are credited in the relevant chapters. The project uses AI-assisted development and owner-directed art and design. [License](LICENSE) · [Credits and notices](THIRD_PARTY.md)

<p align="center"><img src="docs/assets/tethys-logo.png" width="280" alt="Tethys project logo"></p>
