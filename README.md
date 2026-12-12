# sim-strategy

A turn-based strategy game about guiding a nation from 1850 to 2100 towards technological and social sustainability: real-science technologies with readiness levels, supply chains, crises instead of war, and a world that wins or loses together. Painted in the spirit of 17th-century landscape painting with a Monet palette.

- Design doc: https://claude.ai/artifact/BWgtigouztwBoggQCfvh2X (private to the owner)
- Technical specification and phases: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- Rules for contributors (human or Claude): [CLAUDE.md](CLAUDE.md)

## Run it

```sh
cargo test --workspace
cargo run --release -p strategy_cli -- --games 1000 --nations 4 --csv results.csv
```

The batch runner plays seeded games with bot nations at full speed and prints games per second and how each bot strategy did; `--csv` writes one row per nation per game for balance analysis.

## CI

Every job runs on self-hosted runners on the owner's PC. To add them, run `deploy/windows/setup-ci-runner.ps1` in PowerShell as administrator (see the comments at its top).
