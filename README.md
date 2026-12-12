# REDUCTO

REDUCTO is a Rust command-line tool that reduces failure-inducing inputs while preserving a specified failure signature. Give it a failing input and an oracle. It proposes smaller candidates, checks their structure, and keeps only candidates that reproduce the configured outcome.

## Windows installer

Download the Windows x64 setup from [GitHub Releases](https://github.com/nAlyphon/REDUCTO-Failure-Minimization/releases). The guided installer lets you choose an installation directory and optionally adds `reducto` to your user PATH. REDUCTO is then used from the terminal.

[Installation and uninstallation guide](docs/windows-install.md)

## Install

Use a current stable Rust toolchain. Python 3 is needed for the bundled integration examples and process tests.

```sh
cargo install --locked --git https://github.com/nAlyphon/REDUCTO-Failure-Minimization --tag v0.2.1
reducto --version
```

From a clone, run `cargo build --locked --release` and use the binary under `target/release`.

## Try it

Run from the repository root in a POSIX shell. On Windows, use an absolute path for `fixtures/oracle.py` and substitute your Python executable if needed.

```sh
reducto reduce fixtures/events.json --format events --strategy dependency-aware \
  --oracle python --oracle-arg "$PWD/fixtures/oracle.py" --json-signature synthetic-trigger \
  --budget 100 --threads 4 --trace --output minimized.json --report reduction.json

reducto replay minimized.json --oracle python \
  --oracle-arg "$PWD/fixtures/oracle.py" --json-signature synthetic-trigger

reducto inspect reduction.json
reducto validate minimized.json --format events
```

Use `reducto compare` with `--strategies ddmin,dependency-aware,adaptive` to compare independent runs of the same oracle. See `reducto COMMAND --help` for the supported options.

| Format | Reduction unit and optional edits |
| --- | --- |
| `lines` | Lines with original terminators |
| `tokens` | Non-whitespace runs with adjacent whitespace |
| `chars` | Unicode scalar values |
| `json` | Top-level array elements, nested members and primitive values |
| `csv` | Rows with a fixed header, plus field clearing |
| `events` | Ordered JSON events with explicit prerequisites, plus edits to `params`, `payload` and `group` |
| `rust` | Whole file with Tree-sitter-checked subtree removal and expression replacement |
| `aether` | Lines, with syntax and type checking supplied by the AETHER oracle |

Select `hierarchical`, `cost-guided` or `adaptive` to enable structured edits. `ddmin` tests subsets and complements at progressively finer granularities. `dependency-aware` applies reverse dependency closure before validating each candidate. `greedy` scans single closed deletions. `cost-guided` gives priority to lower-cost proposals. `adaptive` uses a UCB1-inspired score to order deletion and simplification. `exhaustive` enumerates valid subsequences of at most 18 units.

The cost is the lexicographic pair `(retained units, serialized UTF-8 bytes)`. Each accepted edit strictly lowers this cost from the verified starting representation. JSON arrays, events, and CSV can change layout during serialization. REDUCTO first verifies the input bytes as provided and independently verifies the serialized baseline if it differs.

## Guarantees and limits

A completed deterministic ddmin run checks single-unit deletions from the final valid candidate. Dependency-aware search checks single deletions enlarged by reverse closure. The structured strategies reach a local minimum over their configured operators. Exhaustive search certifies the cheapest valid subsequence only within its unit space. Arbitrary invalid or nonmonotone predicates can prevent local searches from finding the global minimum. Budget limits, uncertain oracle results, and repeated-trial mode change the report's guarantee.

Parallel runs resolve a batch in candidate order and take one winner. A batch that has already started is joined before the next candidate wave. Outputs match sequential search for stable oracles with sufficient budget. Trial counts can increase due to speculation. Each trial consumes one budget unit, including baseline and normalization trials. A trial invokes a validator first when configured, so actual process launches can exceed the trial count.

The in-memory cache is scoped to one reduction and stores bounded exact-byte keys in FIFO order. Run without caching (`--cache 0`) if single executions may vary. `--trials N --required K` disables the cross-batch cache and reports the observed hits and Wilson 95% interval when all trials returned definitive outcomes. The interval describes the observed experiment under independent, identically distributed trials. Repeated testing and adaptive selection limit inferential use of the interval.

External oracles inherit the caller's environment. Consult the [oracle and adapter guides](docs/usage.md) for executable invocation, resource limits, validation, and dependency semantics.

## Experiments and integrations

- [Benchmark results and reproduction commands](reports/RESULTS.md)
- [AETHER, AXIOM and CAISSA demos](adapters/README.md)
- [Recorded Reduction Lab](https://nalyphon.github.io/REDUCTO-Failure-Minimization/)
- [Technical paper](paper/reducto.pdf) · [LaTeX source](paper/reducto.tex)

Run `cargo test --locked` for Proptest and external-oracle regressions, and `cargo bench --locked` for Criterion. The CI counterexample job uploads the minimized fixture and its report as an artifact.

## Scope of 0.1

Rust is the only Tree-sitter source grammar. The AETHER adapter uses line edits with the real compiler as validator. CSV keeps its header and column shape. REDUCTO has no persistent oracle cache, coverage-guided fuzz campaign, WebAssembly runtime, or control over already-running speculative trials. The lab replays checked-in reports. See [Contributing](CONTRIBUTING.md) and [Changelog](CHANGELOG.md). Released under the [MIT license](LICENSE).
