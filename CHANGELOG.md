# Changelog

## Unreleased

- Skip graph processing when there are no prerequisite edges. Build ddmin subsets from contiguous slices and generate complements only when needed.

## 0.1.1

- Use native Unix process groups and Windows job objects when launching oracles.

## 0.1.0

- Rust CLI and library with external signature oracles, validation, bounded output, process cleanup, and configurable trials.
- Classical ddmin, greedy, dependency-aware, hierarchical, cost-guided, adaptive and small exhaustive search.
- Text, JSON, CSV, event, Rust and AETHER input adapters.
- Run-scoped candidate caching, deterministic parallel batch selection, JSON reports, and recorded experiment lab.
- Proptest, differential tests, Criterion benchmarks, and integration fixtures.
