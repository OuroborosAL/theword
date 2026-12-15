# theword — World-Simulation Stack

This repository contains the self-contained world-simulation workspace: the kernel runtime, world mechanics/assembly, narrative cognition/simulation chain, and the novel-construction chain. It is the world-sim half of the larger development workspace; the text-extraction half lives in the sibling mirror [OuroborosAL/TXT](https://github.com/OuroborosAL/TXT) (`decon_next`).

## Layout

- `crates/kernel_schema` — kernel data model, validation, digest, IO, port contracts.
- `crates/kernel_engine` — deterministic runtime substrate: clocks with day-coordinate carry, seeded RNG registry, tuning constants.
- `crates/kernel_store` — per-book world object store (atoms / edges / events).
- `crates/world_mech` — world mechanics: worldview constraints, judge, economy, weather, sight/observation faces, degrade ledger.
- `crates/world_asm` — world assembly and the turn machine (`run_round`, multi-world registry, resume).
- `crates/narrative_primitives` — primitive indexing/search/temporal utilities.
- `crates/narrative_core` — narrative cognition core (modes, probability, triggers, material-pack reading).
- `crates/narrative_agent` — agent layer over the narrative core.
- `crates/narrative_sim` — narrative simulation: worldmodel, planning, dialogue, psychodynamics, retrieval, salience.
- `crates/novel` — novel-construction chain: outlines, templates, chapter gates, revision/reconciliation, polish, foreshadow delivery.
- `crates/llm_client` — schema-bound model client and transport boundary.
- `crates/support` — internal test-support crate.

## Verification

```bash
cargo fmt --all --check
cargo test --workspace
cargo check --workspace --all-targets
```

## Mirror scope

The full development workspace additionally contains the extraction pipeline (`decon_next`), the composition-root binary (`app`), the inference-engine crates (`flint_*`), the visualization layer (`face_bevy`), and the gate tooling (`tools`), all of which are deliberately out of this mirror's world-simulation scope. All production code of the mirrored crates is included in full, along with their tests, benches, fixtures, and docs.
