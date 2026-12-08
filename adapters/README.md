# Integration examples

Build REDUCTO in release mode. Commands assume a POSIX shell and run from the REDUCTO root. Use absolute paths to engine binaries. The corresponding reports and reduced files live in [reports](../reports/RESULTS.md).

## AETHER

[AETHER](https://github.com/nAlyphon/AETHER-Programming-Language) checks candidate syntax and types through `aether check`. The real VM then produces its floating-point division-by-zero diagnostic. This reproduces a deliberate runtime error in the example.

```sh
reducto reduce adapters/aether/division.ae --format aether --oracle python3 \
  --oracle-arg "$PWD/adapters/aether/oracle.py" --oracle-arg "$AETHER" \
  --json-signature aether-float-division --timeout-ms 6000 --output shortened.ae
```

Replay by replacing `reduce adapters/aether/division.ae --format aether` with `replay shortened.ae` and omitting `--output`.

## AXIOM

The runner uses [AXIOM's](https://github.com/nAlyphon/AXIOM-Matching-Engine) production matching engine. The experimental harness alters the observed canceled quantity after a genuine partial market fill. The injected mismatch stays in the harness. Event IDs differ from order IDs. Explicit dependencies preserve the experiment's required limit order and injection marker, and the runner checks cancellation references. AXIOM has no modify-quantity operation in its public API.

```sh
cmake -S "$AXIOM_SRC" -B "$AXIOM_SRC/build" -DCMAKE_BUILD_TYPE=Release
cmake --build "$AXIOM_SRC/build" --config Release
c++ -std=c++20 -I "$AXIOM_SRC/include" adapters/axiom/runner.cpp \
  "$AXIOM_SRC/build/libaxiom_core.a" -o "$PWD/axiom-runner"
reducto reduce adapters/axiom/orders.json --format events --strategy dependency-aware \
  --oracle python3 --oracle-arg "$PWD/adapters/axiom/oracle.py" --oracle-arg "$PWD/axiom-runner" \
  --json-signature axiom-synthetic-conservation --timeout-ms 6000 --output axis.json
```

With Visual Studio, compile the runner with `cl /std:c++20 /EHsc /MD` using the equivalent header directory and `build/Release/axiom_core.lib`.

## CAISSA

The wrapper independently replays legal UCI moves with python-chess, calls [CAISSA](https://github.com/nAlyphon/CAISSA-Chess-Engine) on the resulting FEN, and compares perft counts with python-chess. It accepts a JSON string containing a standalone FEN for independent position validation. It does not derive legal piece edits for standalone positions. The bundled example enables an explicitly synthetic one-node perturbation when en passant is legal. The recorded original position has matching counts with perturbation disabled.

```sh
python3 -m pip install -r adapters/caissa/requirements.txt
reducto reduce adapters/caissa/moves.json --format events --strategy dependency-aware \
  --oracle python3 --oracle-arg "$PWD/adapters/caissa/oracle.py" --oracle-arg=--synthetic \
  --oracle-arg "$CAISSA" --json-signature caissa-synthetic-perft --timeout-ms 6000 \
  --output moves-minimized.json
```

For a real perft differential, omit `--oracle-arg=--synthetic` and use signature `caissa-perft-mismatch`. Supply `--oracle-arg=--fen` followed by the starting FEN as another oracle argument to replay from a custom position.
