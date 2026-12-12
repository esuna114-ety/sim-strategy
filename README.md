# sim-strategy

A turn-based strategy game about guiding a nation from 1850 to 2100 towards technological and social sustainability: real-science technologies with readiness levels, supply chains, crises instead of war, and a world that wins or loses together. Painted in the spirit of 17th-century landscape painting with a Monet palette.

- Design doc: https://claude.ai/artifact/BWgtigouztwBoggQCfvh2X (private to the owner)
- Technical specification and phases: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- Rules for contributors (human or Claude): [CLAUDE.md](CLAUDE.md)

## Play it

```sh
cargo run --release -p game_client
```

You lead Avalen from 1850 to 1950 against two bot nations. Click a tile to select it; WASD or right-drag pans, the wheel zooms; Enter ends the year. Set your budget, pick research, build pilot plants, open mines on surveyed deposits, build factories, and watch the gazette. Orders can be changed or cancelled until you end the turn. F1 opens the encyclopedia (rules and the history of every technology), F5 / F9 save and load (an autosave runs every turn), F3 opens a debug menu that plays several years at once. Each CI run on Windows also uploads a ready-built `sim_strategy.exe` (Actions → the run → Artifacts).

## Run the simulations

```sh
cargo test --workspace
cargo run --release -p strategy_cli -- --games 1000 --nations 4 --csv results.csv
```

The batch runner plays seeded games with bot nations at full speed and prints games per second and how each bot strategy did; `--csv` writes one row per nation per game for balance analysis.

## CI

Every job runs on self-hosted runners on the owner's PC. To add them, run `deploy/windows/setup-ci-runner.ps1` in PowerShell as administrator (see the comments at its top).
