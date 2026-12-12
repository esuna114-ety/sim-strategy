# Working on sim-strategy

`docs/ARCHITECTURE.md` is the specification. Read it before changing anything; this file is the short list of rules. The game design itself lives in the design doc linked from the README.

- Cargo workspace: `strategy_core` (headless simulation), `strategy_cli` (batch runner for speed and balance), `game_client` (Bevy 0.20 frontend, binary `sim_strategy`). Check Bevy APIs against the 0.20 sources or compiler errors, not older versions from memory.
- **Separate from sim-core.** This is a different game. Reuse ideas and scripts from `esuna114-ety/sim-core`, never code paths or crates across the two repos.
- **Windows first.** The game ships for Windows. CI builds and benchmarks everything on Windows and checks the headless crates on Linux too, on the self-hosted runners on Emmanuel's PC (`deploy/windows/setup-ci-runner.ps1`).
- **`strategy_core` stays headless.** Never add `bevy` (full), `bevy_render`, `bevy_window`, `bevy_winit`, `bevy_audio`, `wgpu` or `winit` to it, directly or through another crate. CI's "strategy_core stays headless" job fails if one gets in.
- **The client only reads and pushes commands.** `game_client` never changes `SimWorld` state directly; screen maths (`f32`, trigonometry) is fine there, never in `strategy_core`.
- **The command queue is the only way in.** Players, bots and the future client never change state directly: they push a `SimCommand`, the next `end_turn` applies it.
- **Deterministic.** All randomness comes from the game's seeded RNG; rules run in a fixed order; nations are visited in id order; no wall-clock time, `HashMap` iteration order or thread timing may affect results. `golden_run_is_identical_on_every_platform` must pass on Windows and Linux. If a deliberate rule change moves the golden hash, update it in the same PR and say why.
- **No platform maths in the simulation.** `sin`, `cos`, `tan`, `exp`, `ln`, `powf` and anything built on them come from the OS maths library and differ between Windows and Linux. In `strategy_core` use only `+ - * /`, `sqrt`, `abs`, `min`/`max`/`clamp`, comparisons, or a deterministic replacement (a lookup table, or the `libm` crate).
- **Testing is strict.** Every mechanic ships with a headless test in the same commit: build a `SimWorld`, push `SimCommand`s, run turns, assert the state. Before finishing, run and pass:
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets --locked -- -D warnings`
  - `cargo test --workspace --all-targets --locked`
  - `cargo deny check`
  - `cargo run --release -p strategy_cli` and report games/s when a change touches the turn
- No `.unwrap()` in simulation code: handle it or `debug_assert!`.
- Phases in `docs/ARCHITECTURE.md` go one at a time, each verified with the tests and the batch runner before the next starts.
- All changes go through a pull request; merge only when the **CI passed** check is green. PR titles (squash-merged) and commit messages use conventional commits (`feat:`, `fix:`, `perf:`, `chore:`, `docs:`, `ci:`, `refactor:`, `test:`) because release-please builds versions and the changelog from them.
- Never edit `version.txt` or `CHANGELOG.md` by hand; release-please owns them.
