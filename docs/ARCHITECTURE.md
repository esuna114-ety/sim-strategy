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
    ├── strategy_cli/          # batch runner: speed and balance metrics, CSV output
    └── game_client/           # Bevy 0.20 frontend (binary sim_strategy): map, panels, turn loop
```

## 5. Phases

Each phase is verified with tests and the batch runner before the next starts.

| Phase | Content | Done when |
| --- | --- | --- |
| 1 | Skeleton: `SimWorld`, seeded RNG, command queue, 1850 to 2100 turn clock, placeholder economy (output, inequality, education, knowledge, emissions), shared emissions commons, bot strategies, batch runner, CI and runners | Tests, golden hash on Windows and Linux, batch benchmark in CI |
| 2 | Map: hex grid (axial coordinates) grouped into regions, surface and hidden subsurface layers, seeded generation with per-nation resource bias, survey units, mines and depletion (section 7) | Generation and survey tests, map stats in the batch runner |
| 3 | Goods and supply chains: goods, recipes, factories, stockpiles, treasury, trade between nations; one flagship chain end to end (telegraph) (section 8) | A chain produces from mine to final good in a headless test |
| 4 | Technology: three domains (energy storage tiers 1 to 3, steel, communication), TRL bands (lab, pilot, deployment), learning curves (section 9) | Tech progression tests, TRL timings in batch metrics |
| 5 | Society: basic-needs coverage, wealth distribution by income band, trust, talent pool feeding research, unrest ladder; replaces the Phase 1 placeholders (section 10) | Social metrics respond to policy in tests |
| 6 | Commons and crises: climate track with flood risk, critical-mineral shortage, embargo; Flourishing check and contribution score (section 11) | Crisis tests, win and loss rates per strategy across 1,000 seeds |
| 7 | Minimal Bevy client: placeholder painted hex map, end turn, build, research, chain view, gazette (section 12) | Playable 1850 to 1950 game on Windows |

## 6. Batch runner

`strategy_cli` plays `--games` seeded games of `--nations` bot nations on a `--width` x `--height` map, rotating bot strategies across games so each meets every archetype, and prints games per second, map statistics and final metrics per strategy. `--csv` writes one row per nation per game. Games run in parallel on `--threads` threads (default: all cores); each game is deterministic and results are gathered in game order, so the output does not depend on the thread count. CI runs it on Windows in release mode and fails below `BENCH_MIN_GAMES_PER_SEC`.

## 7. Map (Phase 2)

- **Grid.** Pointy-top hexes in a `width` x `height` rectangle, stored row by row ("odd-r" offset), with axial coordinates for distances and neighbours (`hex.rs`). Integer maths only.
- **Generation** (`map.rs`, all from the game seed): random elevation smoothed four times, edges lowered, then terrain by elevation rank so every map is 40% ocean, with wetland near the shore and hills and mountains on top. Land masses are labelled so path checks are instant. About one region per 40 land tiles, each land tile joining the nearest region centre. Capitals are spread by farthest-point placement; each nation owns the land within 6 steps of its capital (nearest capital wins).
- **Hidden deposits.** Each land tile may hold one deposit (coal, iron, copper, zinc, lead, nickel), with chances and resource weights by terrain. Every nation gets a hint of one resource its land is rich in (two for a resource nation): on its land that resource is four times as likely and half as large again. Players only ever see the hint and survey estimates; `Map::true_deposit` is a god view for tests and the batch runner.
- **Surveys.** Each nation starts with one survey team and knows the ground around its capital. A team moves up to 3 steps a turn over land and surveys its tile and the 6 around it; a deposit is reported as a size range that always contains the true size. Knowledge is per nation.
- **Mines and depletion.** A nation can open a mine on its own land where it has found a deposit. Deposits hold 100 to 500 units (half as much again for hinted resources). Each mine moves up to 2 units a turn into the nation's stockpile until the deposit is empty.

## 8. Economy (Phase 3)

- **Goods** (`economy.rs`): the six raw resources (sharing `Resource` indices), then pig iron, copper wire, zinc-copper cells and telegraph line. Each nation has one national stockpile; there is no transport yet.
- **Factories**: one recipe per kind, built on a free owned land tile (no mine, no factory) for a treasury price. Each turn, in build order, a factory runs its recipe up to once, or the fraction its inputs allow; `last_runs` shows when it sat idle.

| Factory | Takes per run | Makes | Cost |
| --- | --- | --- | --- |
| Iron works | 2 iron, 1 coal | 1 pig iron | 20 |
| Wire mill | 2 copper, 0.5 coal | 1 copper wire | 25 |
| Cell works | 1 zinc, 1 copper | 2 zinc-copper cells | 25 |
| Telegraph works | 2 copper wire, 1 cell, 1 pig iron | 1 telegraph line | 40 |

- **Treasury**: every nation earns 10% of its yearly output; it pays for factories and purchases.
- **Exchange**: nations keep standing buy and sell orders (one per good and side). Each turn, good by good, buyers and sellers in nation order are matched at fixed base prices; a seller never sells more than it holds, a buyer never spends more than it has, and nobody trades with itself. Every fill is recorded as seller, buyer, good, amount and price, so embargoes (Phase 6) can block pairs of nations and prices can become dynamic later.
- **Infrastructure** held by a nation (telegraph line, steel, batteries, telephones, radios, each with a weight) adds a little to its output growth.
- **Turn order**: mining, taxes, exchange, pilot plants, production, society, research, economy, lab research, commons.
- **Scenario setup**: `SimWorld::scenario_set_stock` and `scenario_set_treasury` exist for tests and hand-made scenarios only; players change stocks through mines, factories and trade.

## 9. Technology (Phase 4)

`tech.rs` holds the tree; each nation has a `NationTech` (research focus plus a `TechProgress` per technology). Every technology climbs TRL 1 to 9 in three bands, each driven by something different, so a nation can be strong in science and weak in industry, or the reverse:

| Band | TRL | Driven by | Command |
| --- | --- | --- | --- |
| Lab | 1 to 3 | Research points: `RESEARCH_SPEED` (2.5) x research budget x sqrt(talent), spent on the focus, a third of the lab cost per level. x4/3 once another nation has deployed it (TRL 7+). | `SetResearch` (prerequisites at TRL 3+) |
| Pilot | 4 to 6 | A pilot plant paid from the treasury, consuming its inputs every turn it runs; 3 running turns per level. Closes at TRL 6. | `BuildPilot` (at TRL 3) |
| Deployment | 7 to 9 | Cumulative output of the technology's product in the nation's own factories since TRL 6: 3, 12 and 40 units. | Build factories (allowed from TRL 6) |

**Learning curve**: each doubling of a technology's cumulative output past 10 units multiplies the inputs per run of the factories it unlocks by 0.85, down to 0.5. The 1850 technologies count from the start.

| Domain | Technology (real year) | Prerequisites | Lab | Pilot (cost, inputs per turn) | Effect |
| --- | --- | --- | --- | --- | --- |
| Energy storage | Daniell cell (1836) | 1850 start, TRL 9 | | | Cell works |
| | Lead-acid battery (1859) | Daniell cell | 8 | 20; 1 lead | Lead-acid works |
| | Nickel-iron battery (1901) | Lead-acid, Bessemer | 30 | 40; 0.5 nickel, 0.5 steel | Nickel-iron works |
| Steel | Puddling furnace (1784) | 1850 start, TRL 9 | | | Iron works |
| | Bessemer converter (1856) | Puddling | 6 | 25; 1 pig iron | Steel works |
| | Open-hearth furnace (1865) | Bessemer | 12 | 30; 1 pig iron, 0.5 coal | Steel works make x1.25 (from TRL 7) |
| Communication | Electric telegraph (1837) | 1850 start, TRL 9 | | | Wire mill, telegraph works |
| | Telephone (1876) | Telegraph | 16 | 30; 0.5 wire, 0.5 cell | Telephone works |
| | Radio (1895) | Telephone, lead-acid | 36 | 45; 0.5 wire, 0.5 lead-acid battery | Radio works |

| New factory | Takes per run | Makes | Cost |
| --- | --- | --- | --- |
| Steel works | 1 pig iron, 1 coal | 1 steel | 35 |
| Lead-acid works | 3 lead | 1 lead-acid battery | 30 |
| Nickel-iron works | 1 nickel, 1 steel | 1 nickel-iron battery | 40 |
| Telephone works | 1 copper wire, 1 cell, 0.5 pig iron | 1 telephone set | 40 |
| Radio works | 1 copper wire, 1 lead-acid battery, 1 steel | 1 radio set | 50 |

- **Bots** research the technology with the least lab work left, build a pilot when the treasury allows, buy pilot inputs, sell any non-final surplus, mine what their factories need, and skip factory kinds that already sit idle.
- **Batch runner** prints, per technology, the share of nations reaching TRL 3, 6 and 9 and the mean year they did; the CSV adds each nation's final TRLs.
- **Scenario setup**: `SimWorld::scenario_set_trl` is for tests and hand-made scenarios.

## 10. Society (Phase 5)

`society.rs`; each nation has a `Society`. It replaces the Phase 1 placeholder inequality and talent rules.

- **Income bands**: five equal-sized bands (quintiles), each with a share of national output (summing to 1). Social spending pulls the shares towards equal (3% of the gap per turn at a fully social budget); industrial spending pulls them towards a Gilded Age profile (2/4/8/16/70%, 1.5% per turn). `inequality` is the Gini index of the bands (0 to 0.8). Archetypes start at Gini 0.25 (social), 0.35 (tech), 0.41 (resource).
- **Basic needs**: a band's coverage is its income per person plus public services (30% of output per person x social share, the same for everyone), divided by the basic need of 0.8, capped at 1. Coverage is absolute: growth eventually covers everyone, but a poor, concentrated nation leaves its poorest band without.
- **Education** drifts up towards mean coverage with social spending, and falls back if coverage drops below it. **Talent** = population x education x mean coverage, so unmet needs waste talent and slow research. **Population** grows faster when needs are met and slower with education (demographic transition).
- **Trust** (0 to 1, starts 0.5) rises with coverage above 0.7, falls with Gini above 0.35 and during riots. Taxes are x(0.75 + 0.5 x trust).
- **Unrest**: pressure = unmet needs + 3 x (Gini − 0.35 if above) + 0.5 x (0.5 − trust). The unrest score follows the pressure by 20% a turn, so unrest builds and calms over years. The ladder:

| Rung | Score from | Research | Growth | Factory work |
| --- | --- | --- | --- | --- |
| Calm | 0 | x1 | | 100% |
| Grumbling | 0.15 | x0.85 | −0.3% | 100% |
| Strikes | 0.3 | x0.7 | −0.6% | 80% |
| Riots | 0.45 | x0.55 | −0.9% | 60% |
| Uprising | 0.6 | x0.4 | −1.2% | 30% |

- **Growth** from industry is now limited by domestic demand: x(1 − Gini), since wealth held at the top is saved rather than spent. Knowledge counts twice as much as before (0.0004 x sqrt).
- **Bots**: every style switches to a social-heavy budget while riots last.
- **Batch runner**: per strategy, mean coverage, trust and years spent at strikes or worse; the CSV adds them per nation.
- **Scenario setup**: `SimWorld::scenario_set_society` sets bands and output per person, for tests and hand-made scenarios.
- **Turn order** within the society step: bands, coverage, education, population, trust and unrest; then research and growth use the new unrest rung.

## 11. Commons, crises and the Flourishing victory (Phase 6)

`commons.rs`; each nation has a `Standing`. The budget gains a fourth share, **green** (clean energy and adaptation); `Budget::EVEN` is now a quarter each, and an old budget without `green` still loads.

- **Clean energy and adaptation**: each turn, clean share += 0.04 x green x (1 + knowledge / 200) x (1 − clean share); adaptation += 0.04 x green x (1 − adaptation). Emissions are multiplied by (1 − clean share).
- **Climate track**: warming = cumulative world emissions / 1,500 per degree. At 3 degrees (the tipping point) the climate collapses: the game ends at once and everyone loses.
- **Floods**: exposure is the share of a nation's land on the coast or in wetland, fixed by the map. Yearly flood chance = 0.15 x warming x exposure (at most 0.9). A flood destroys 4% x (1 − adaptation) of output per person. Every nation rolls every turn, in id order, so the random stream never depends on the risks.
- **Critical-mineral shortage** (copper, zinc, lead, nickel): risk = 0.015 x 2 x (top producer's share of world mining − 0.5), zero at half or less. A shortage stops the top producer's mines of that mineral for 5 years; importers' chains starve. Protection: stockpiles, other suppliers, own deposits.
- **Embargo**: risk = 0.012 x 2 x (top partner's share of a nation's imports by value − 0.5), when imports are worth at least 5. The partner cuts all trade with it for 6 years. Players can impose and lift their own embargoes (`SimCommand::Embargo`); each costs its author 0.01 trust and 2 contribution per turn.
- **Turn order**: crises expire, mining, taxes, exchange, pilot plants, production, society, research, economy (with clean energy), lab research, climate, floods, crisis rolls, standings (tipping point, Flourishing, collapse, embargo costs).
- **Flourishing** (the first victory, design doc thresholds): coverage at least 0.95, Gini under 0.30, trust at least 0.6, unrest no worse than grumbling, clean energy at least 90%, held 10 turns in a row while warming is under the 2-degree ceiling. The circular-economy condition waits for recycling.
- **Outcome** (`SimWorld::outcome`): climate collapse, or at the end year a **shared win** for every nation that flourished (and did not collapse) if warming is under the ceiling, otherwise time ran out.
- **National collapse**: 15 cumulative years at uprising; that nation can no longer win.
- **Contribution score**: 0.1 per unit of emissions avoided by clean energy, 0.01 per unit of export value, 0.5 per turn shared among nations whose deployed technology speeds another's research, 5 per year flourishing, −2 per year of an imposed embargo.
- **Events** (`SimWorld::last_events`): floods, shortages and embargoes starting, nations flourishing or collapsing, climate collapse; for the gazette, the batch runner and tests.
- **Bots**: each style has a green share (industrial 0.05 to balanced and social 0.15) and adds more green spending as warming passes one degree (half as much for the industrial style).
- **Batch runner**: warming, floods, shortages and embargoes per game; shared win, climate collapse and time-out rates; per strategy the clean share, the share that flourished, the share that won, and the contribution score.
- **Scenario setup**: `scenario_set_emissions` and `scenario_set_standing`, for tests and hand-made scenarios.

## 12. Game client (Phase 7)

`crates/game_client`, Bevy 0.20, binary `sim_strategy`. It owns a `SimWorld` (3 nations, 1850 to 1950), reads it after every turn and pushes `SimCommand`s; nothing in it changes the simulation directly.

- **Map** (`hexmap.rs`): pointy-top hexes in one mesh with vertex colours, a soft painterly palette per terrain, owned land tinted with its nation's colour, borders drawn along shared edges, and markers rebuilt after each turn (capitals, deposits the player knows, mines, factories dimmed when idle, survey teams). Screen maths is `f32` and stays in the client.
- **Camera** (`camera.rs`): WASD or arrows, or drag with the right or middle mouse button, to pan; one zoom step per wheel notch; left click selects a tile (ignored over panels).
- **Display** (`display.rs`): laid out for a 1080-pixel-high window and scaled with its height (UI and world), so a 3440x1440 ultrawide or a 4K screen looks the same; the window opens maximised.
- **Plan** (`game.rs`): during a turn the player's orders sit in a `Plan` (one research choice, one survey destination, pilot plants, at most one build per tile), each line cancellable; a second click replaces, never stacks. Nothing reaches the simulation until the turn ends.
- **Turn loop** (`game.rs`): you play the first nation. End turn (button, Enter or Space) sends your budget, your plan as commands (`Plan::commands`), the trade ministry's orders (`bots::assist_trade`) and, unless you sent the team yourself or turned it off, the survey ministry's (`bots::assist_survey`); bots play the other nations (`bots::play_turn_except`); then the turn resolves.
- **Panels** (`ui.rs`), rebuilt when something changes. Left: your nation's numbers (treasury, output, needs, Gini, trust, unrest, warming, flood risk, clean energy, Flourishing streak, contribution), End turn, budget with plus and minus buttons (other shares adjust so the total stays 100%), research focus and pilot plants, this year's orders, auto-survey, and the selected tile (terrain, owner, survey result, mine or factory, Send survey team, Open mine, Build a factory of any unlocked kind). Right: the supply chain (stockpile, factories per kind with idle counts and missing inputs), all nations, crises in force, and the gazette (TRL milestones, floods, shortages, embargoes, Flourishing, the outcome).
- **Encyclopedia** (`help.rs`, F1 or the book buttons): every system explained, and the real history of each technology; game numbers are read from `strategy_core` so the text cannot drift from the rules.
- **Icons** (`icons.rs`, `fonts.rs`): Noto Sans and monochrome Noto Emoji (SIL OFL, `assets/fonts/`) compiled into the exe; every text uses the pair, so icons sit inside any label. A test checks every icon is in the font. Unsurveyed land is drawn under a haze.
- **Saves** (`save.rs`, F5 / F9): the whole `Game` (the `SimWorld` with its RNG, the plan, budget, gazette) as JSON in `%APPDATA%\sim-strategy\saves` (XDG data folder elsewhere); an autosave at every new turn. Both the client and the core carry a format number; a save from another version is refused, not misread.
- **Debug** (F3): play 1, 5, 10, 25 years or to the end in one click; shows the state hash and the save folder.
- **Seed**: a new map every launch; `SIM_STRATEGY_SEED=<n>` replays one.
- **CI** builds the client in release on Windows and uploads `sim_strategy.exe` as a run artifact; releases add it to the zip.

## 13. Saves and multiplayer

`SimWorld` is `Serialize + Deserialize`, random generator and queued commands included: `SimWorld::save` / `SimWorld::load` (JSON, numbers written to round-trip exactly) restore a game that plays on bit-identically, which `tests/save.rs` checks. `SAVE_FORMAT` is bumped whenever `State` changes shape.

Multiplayer is not built yet, but the design is meant for it from the start:

- **Lockstep on turns.** Each player's turn is a list of `SimCommand`s (the client's `Plan::commands` plus the budget). A host collects every player's list, then each machine pushes them in nation-id order and calls `end_turn`. Because the core is deterministic on every platform, all copies stay identical without sending the state.
- **Desync check.** After each turn every machine reports `state_hash`; a mismatch is a bug, and the host resends its save.
- **Joining and resuming** use the same save snapshot.
- **Transport** can start as simple as a direct TCP connection to the host's IP (or a LAN), one small message per player per turn; a relay or Steam can come later without touching the core.
- Bots fill the nations nobody plays, exactly as now.

