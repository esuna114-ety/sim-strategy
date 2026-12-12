# sim-strategy: technical specification

## 1. Overview

A turn-based strategy game, one turn per year from 1850 to 2100. The game design lives in the design doc linked from the README; this file covers how the code is built and in what order.

The first goal is a **headless simulation** that plays thousands of seeded games with bot nations in seconds, so rules can be tested and balanced from metrics before any graphics exist.

## 2. Principles (non-negotiable)

1. **Headless core.** All rules live in `strategy_core`, with no rendering, windowing, input or audio dependency.
2. **Command boundary.** Nothing outside the core mutates state. Humans, bots and the client push serialisable `SimCommand`s; `SimWorld::end_turn` applies them in order, then runs the rules.
3. **Deterministic.** One `u64` seed fixes everything: the map, hidden deposits, the near-future technology triage, every crisis roll. Same seed + same commands = the same game, bit for bit, on Windows and Linux. Floating-point maths is limited to `+ - * /`, `sqrt` and comparisons (no OS maths library), and a golden state hash pins it in CI.
4. **Fixed rule order.** Rules run as plain functions in a fixed order each turn; nations are visited in id order; no hash-map iteration in rules.
5. **Data, then code.** Technologies, goods, recipes and nations move to data files (RON or JSON) once there are more than a handful of them.

## 3. Why plain Rust in the core, not `bevy_ecs`

A turn-based game has hundreds of objects, not tens of thousands, and resolves a turn rarely. Plain structs and `Vec`s keep the core simple, trivially serialisable (saves, replays), easy to hash for determinism, and fast in batch: with the Phase 2 map, bots and surveys, one core plays about 650 full 250-turn games per second, and the batch runner uses every core. Bevy is used where it shines, in the `game_client` (Phase 7), which reads the core's state after each turn and sends commands. This choice can be revisited if a later phase needs ECS queries in the core.

## 4. Workspace

```text
sim-strategy/
├── Cargo.toml                 # workspace, shared dependencies and profiles
├── docs/ARCHITECTURE.md       # this file
├── deploy/windows/            # self-hosted CI runner setup for the owner's PC
└── crates/
    ├── strategy_core/         # headless rules: SimWorld, SimCommand, map, nations, units, bots
    └── strategy_cli/          # batch runner: speed and balance metrics, CSV output
```

## 5. Phases

Each phase is verified with tests and the batch runner before the next starts.

| Phase | Content | Done when |
| --- | --- | --- |
| 1 | Skeleton: `SimWorld`, seeded RNG, command queue, 1850 to 2100 turn clock, placeholder economy (output, inequality, education, knowledge, emissions), shared emissions commons, bot strategies, batch runner, CI and runners | Tests, golden hash on Windows and Linux, batch benchmark in CI |
| 2 | Map: hex grid (axial coordinates) grouped into regions, surface and hidden subsurface layers, seeded generation with per-nation resource bias, survey units, mines and depletion (section 7) | Generation and survey tests, map stats in the batch runner |
| 3 | Goods and supply chains: goods, recipes, factories, stockpiles, trade between nations; one flagship chain end to end (telegraph) | A chain produces from mine to final good in a headless test |
| 4 | Technology: three domains (energy storage tiers 1 to 3, steel, communication), TRL bands (lab, pilot, deployment), learning curves | Tech progression tests, TRL timings in batch metrics |
| 5 | Society: basic-needs coverage, wealth distribution by income band, trust, talent pool feeding research, unrest ladder; replaces the Phase 1 placeholders | Social metrics respond to policy in tests |
| 6 | Commons and crises: climate track with flood risk, critical-mineral shortage, embargo; Flourishing check and contribution score | Crisis tests, win and loss rates per strategy across 1,000 seeds |
| 7 | Minimal Bevy client: placeholder painted hex map, end turn, build, research, chain view, gazette | Playable 1850 to 1950 game on Windows |

## 6. Batch runner

`strategy_cli` plays `--games` seeded games of `--nations` bot nations on a `--width` x `--height` map, rotating bot strategies across games so each meets every archetype, and prints games per second, map statistics and final metrics per strategy. `--csv` writes one row per nation per game. Games run in parallel on `--threads` threads (default: all cores); each game is deterministic and results are gathered in game order, so the output does not depend on the thread count. CI runs it on Windows in release mode and fails below `BENCH_MIN_GAMES_PER_SEC`.

## 7. Map (Phase 2)

- **Grid.** Pointy-top hexes in a `width` x `height` rectangle, stored row by row ("odd-r" offset), with axial coordinates for distances and neighbours (`hex.rs`). Integer maths only.
- **Generation** (`map.rs`, all from the game seed): random elevation smoothed four times, edges lowered, then terrain by elevation rank so every map is 40% ocean, with wetland near the shore and hills and mountains on top. Land masses are labelled so path checks are instant. About one region per 40 land tiles, each land tile joining the nearest region centre. Capitals are spread by farthest-point placement; each nation owns the land within 4 steps of its capital (nearest capital wins).
- **Hidden deposits.** Each land tile may hold one deposit (coal, iron, copper, zinc, lead, nickel), with chances and resource weights by terrain. Every nation gets a hint of one resource its land is rich in (two for a resource nation): on its land that resource is four times as likely and half as large again. Players only ever see the hint and survey estimates; `Map::true_deposit` is a god view for tests and the batch runner.
- **Surveys.** Each nation starts with one survey team and knows the ground around its capital. A team moves up to 3 steps a turn over land and surveys its tile and the 6 around it; a deposit is reported as a size range that always contains the true size. Knowledge is per nation.
- **Mines and depletion.** A nation can open a mine on its own land where it has found a deposit. Each mine moves up to 2 units a turn into the nation's stockpile until the deposit is empty.
