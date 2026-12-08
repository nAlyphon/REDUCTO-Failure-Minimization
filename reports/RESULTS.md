# REDUCTO 0.1.0 verification and measurements

The recorded machine ran Windows x64 on an AMD Ryzen 7 7735HS. The locked optimized Rust build used rustc 1.100.1 with LLVM 23.1.5. The main benchmark records five repetitions per configuration and a budget of 1,200 oracle trials. The raw dataset records the compiler output, every elapsed time, cost, cache hit count, invalid candidate count and reported guarantee.

## Dependence and search

The synthetic trace family varies event count (24 and 96), dependency pattern (parameters 3 and 8), and generator offset (11 and 29). A designated event is the failure trigger. The event validator checks prerequisite membership before the oracle runs.

| Selected workload | Strategy | Output units | Trials | Invalid | Median ms |
| --- | --- | ---: | ---: | ---: | ---: |
| 96 events, parameter 8, offset 29 | ddmin | 7 | 35 | 304 | 1.20 |
| 96 events, parameter 8, offset 29 | dependency-aware | 7 | 72 | 0 | 1.38 |
| 96 events, parameter 8, offset 29 | adaptive | 7 | 87 | 0 | 5.34 |
| Nested JSON | ddmin | 1 | 2 | 0 | <0.01 |
| Nested JSON | hierarchical | 1 | 20 | 0 | 0.08 |
| Nested JSON | cost-guided | 1 | 17 | 0 | 0.07 |

The three event strategies reached the same seven-event output. The dependency-aware strategy rejected fewer structurally invalid candidates and executed more oracle trials, since a candidate can survive the cheaper graph filter and still fail to reproduce the target. For the nested JSON workload, structured edits reduce the 68-byte original to 37 bytes. The event comparison gives no evidence that adaptive selection is faster. Exhaustive search finds one retained line on the nonmonotone predicate, compared with two for ddmin and four for greedy deletion. These are specific workloads with deterministic in-process predicates.

## Parallel latency simulation

Each oracle trial sleeps for 4 ms and performs the same three-line check. Every run retains three of 48 lines. The sleep models latency and excludes executable startup and CPU contention.

| Workers | Trials | Median ms | Speedup |
| ---: | ---: | ---: | ---: |
| 1 | 69 | 296.64 | 1.00× |
| 2 | 74 | 187.87 | 1.58× |
| 4 | 86 | 125.60 | 2.36× |
| 8 | 96 | 108.97 | 2.72× |

Criterion separately measures sparse in-process ddmin. Its central estimates are 18.947 µs for 32 lines, 53.658 µs for 128 lines, and 170.66 µs for 512 lines using 15 samples. CPU time and peak resident memory were not instrumented.

## External oracle recordings

| Case | Units | Bytes | Trials | Invalid |
| --- | ---: | ---: | ---: | ---: |
| AETHER VM division by zero | 8 → 2 | 146 → 49 | 13 | 8 |
| AXIOM synthetic conservation mismatch | 6 → 3 | 713 → 217 | 14 | 0 |
| CAISSA synthetic perft mismatch | 8 → 4 | 444 → 114 | 13 | 7 |
| Lab fixture with ddmin | 8 → 2 | 426 → 54 | 12 | 29 |
| Lab fixture with dependency-aware search | 8 → 2 | 426 → 54 | 13 | 0 |

The tested upstream revisions were AETHER `b0f1e66`, AXIOM `55ce136`, and CAISSA `4d89f4f`. All three minimized integration cases reproduced on a fresh replay. The real AXIOM and CAISSA binaries ran beneath explicitly labeled synthetic perturbations. The AETHER case exercises an expected VM runtime diagnostic. See [integration commands](../adapters/README.md) and the raw reports for [AETHER](aether.json), [AXIOM](axiom.json), [CAISSA](caissa.json), and the [lab fixture](fixture.json).

## Reproduce

```sh
cargo test --locked
cargo build --locked --release
python3 research/differential.py
cargo run --locked --release --example measure > reports/measurements.json
cargo bench --locked --bench reduction -- --warm-up-time 0.1 --measurement-time 0.3 --sample-size 15
```

[Raw macrobenchmark](measurements.json) · [Criterion output](criterion.txt) · [Criterion raw samples](criterion/)
