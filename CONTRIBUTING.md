# Contributing

Run `cargo fmt --all -- --check`, `cargo test --locked`, and `cargo build --locked --release`. Validate the CLI against the Python reference with `python research/differential.py`.

Include a synthetic fixture with an explicit signature when changing an adapter. Report any benchmark changes with compiler, platform, worker count, seed, budget, and raw measurements. For the browser lab, run `node visualization/build.cjs` after editing its TypeScript source.
