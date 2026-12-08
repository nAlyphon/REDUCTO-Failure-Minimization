# Oracle and adapter guide

## Process oracle

Provide at least one of `--exit-code`, `--stdout-regex`, `--stderr-regex`, or `--json-signature`. All supplied conditions must match. Exit code alone is appropriate when a dedicated oracle reserves that code for the exact target. Broad patterns can accidentally match an unrelated failure. Prefer exact JSON signatures or specific anchored diagnostics.

REDUCTO creates a fresh temporary candidate file per trial. Each exact `{input}` argument is replaced by the file path. Otherwise REDUCTO appends the path. Pass one fixed argument per `--oracle-arg`. Use absolute paths for scripts and other resources, or set a working directory with `--cwd`. The default working directory is the trial's own temporary directory. The candidate uses the original filename extension when it is alphanumeric.

The process protocol accepts one JSON object on stdout. Return exit status zero unless an explicit exit code was configured.

```json
{"outcome":"reproduced","signature":"example:incorrect-sum"}
```

Other outcomes are `absent`, `invalid`, `timeout`, `execution_error` and `inconclusive`. Treat malformed or truncated signature output as inconclusive. The optional `--validator` uses exit status 0 for valid, 1 for invalid, and any other status for execution error. Supply fixed validator arguments with `--validator-arg`.

Pass `--config oracle.json` to store process settings. CLI flags override supplied fields. Paths in the configuration are interpreted relative to the invocation directory.

```json
{
  "program": "python",
  "args": ["/absolute/path/to/verify.py", "{input}"],
  "json_signature": "example:incorrect-sum",
  "timeout_ms": 2000,
  "output_limit": 65536
}
```

## Resource and trust boundary

Use trusted executables and scripts. Windows batch files are rejected as oracle executables. REDUCTO passes individual process arguments and provides an isolated working path by default. It executes with the caller's filesystem, network, and environment permissions. Use an OS sandbox or container for evaluating untrusted code. Output capture retains at most `--output-limit` bytes per stream and drains surplus data. A real-time deadline applies separately to the validator and oracle. Unix process groups and Windows job objects handle normal descendants, including descendants left after the direct child returns. A Unix descendant that explicitly detaches can escape the group. `--cpu-seconds` adds a per-process Unix CPU limit. Reducto does not enforce a memory or disk quota.

## Adapters and dependencies

The public Rust entry point is `reducto::engine::reduce`. A Rust caller implements `Oracle` or supplies a synchronous closure. `Input::parse` chooses the adapter, `Dependencies::from_edges` can construct an explicit graph for custom ordered units, and `Report` is serializable except for the minimized text, which has its own output.

In event format, each event has a unique string `id` and may have a `requires` array of IDs. A directed edge points from the dependent event to its prerequisite. A candidate is valid when it contains every prerequisite of every retained event. Ordering stays fixed, and a dependency is a membership constraint. A forward reference can be acceptable for some domains. For earlier-only relationships, use an oracle validator. Cyclic prerequisites are retained together or removed together. The validate command reports the number of strongly connected components.

Use a domain-specific external validator for semantic checks. Tree-sitter only checks Rust syntax. AETHER uses its real checker. The CAISSA wrapper replays the candidate through python-chess to validate legal transitions. Domain adapters can use the JSON protocol without changing the engine.

If a predicate is flaky, choose a fixed number of trials and a required hit count. Keep the system state independent across trials before interpreting the Wilson interval. A successful replay is independent of the search cache.
