# theword — World-Simulation Stack

This repository contains the self-contained world-simulation workspace: the kernel runtime, world mechanics/assembly, and narrative cognition/simulation primitives. The novel-construction chain (`novel`) has been split out to the `storygen` handoff package; the text-extraction half lives in the sibling repo [OuroborosAL/decon](https://github.com/OuroborosAL/decon).

## Layout

- `crates/kernel_schema` — kernel data model, validation, digest, IO, port contracts (incl. cross-midnight 24h turn invariant).
- `crates/kernel_engine` — deterministic runtime substrate: clocks with day-coordinate carry, seeded RNG registry, tuning constants.
- `crates/kernel_store` — per-book world object store (atoms / edges / events), read-only `edges(&self)` export.
- `crates/world_mech` — world mechanics: worldview constraints, judge, economy, weather, sight/observation faces, degrade ledger.
- `crates/world_asm` — world assembly and the turn machine (`run_round`, `clock`/`cfg` checkpoint partitions, `place_count` persistence, causal edges, economy settle, cumulative cost deltas, append-only degrade ledger, FNV-1a `snapshot_dir`).
- `crates/narrative_primitives` — primitive indexing/search/temporal utilities.
- `crates/narrative_core` — narrative cognition core (modes, probability, material-pack reading).
- `crates/narrative_agent` — agent persona & Jungian evolution layer.
- `crates/narrative_sim` — narrative simulation: worldmodel, drives, planning, intents, graphops, retrieval, salience.
- `crates/llm_client` — schema-bound model client and transport boundary.
- `crates/support` — internal test-support crate.

## Verification

```bash
cargo fmt --all --check
cargo test --workspace
cargo check --workspace --all-targets
```

## Mirror scope

`crates/novel` (`storygen`), extraction pipeline (`decon_next` / `psychepipe`), visualization layer (`face_bevy`), deferred combat modules (`combat`, `combat_mc`, `combat_plan`, `mini_goap`, `psychodynamics`), composition-root binary (`app`), and gate tooling (`tools`) are excluded from this mirror.
