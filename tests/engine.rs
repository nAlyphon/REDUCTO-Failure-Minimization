use proptest::prelude::*;
use reducto::{
    adapter::{Dependencies, Format, Input, Unit, rust_valid},
    engine::{Outcome, Settings, Strategy, evaluate, reduce},
};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

fn interested(x: bool) -> Outcome {
    if x {
        Outcome::Reproduced
    } else {
        Outcome::Absent
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]
    #[test]
    fn keeps_necessary_units_and_order(required in proptest::collection::btree_set(0..32_u8, 0..15)) {
        let original: String = (0..32).map(|id| format!("{id}\n")).collect();
        let input = Input::parse(Format::Lines, &original).unwrap();
        let oracle = |text: &str| interested(required.iter().all(|id| text.lines().any(|line| line == id.to_string())));
        let report = reduce(&input, &original, &oracle, &Settings::default()).unwrap();
        let result = report.output.lines().map(|line| line.parse::<u8>().unwrap()).collect::<Vec<_>>();
        prop_assert_eq!(result, required.into_iter().collect::<Vec<_>>());
        prop_assert!(report.stats.oracle_executions <= report.budget);
    }

    #[test]
    fn dependency_closure_matches_fixed_point(edges in proptest::collection::vec((0..10_usize, 0..10_usize), 0..50), removed in 0..10_usize) {
        let graph = Dependencies::from_edges(10, &edges).unwrap();
        let mut expected = std::collections::HashSet::from([removed]);
        loop {
            let count = expected.len();
            for &(a,b) in &edges {
                if expected.contains(&b) { expected.insert(a); }
            }
            if expected.len() == count {break;}
        }
        let closed = graph.deletion_closure([removed]);
        prop_assert_eq!(&closed, &expected);
        let kept = (0..10_usize).filter(|i| !closed.contains(i)).map(|id| Unit {id, text: String::new()}).collect::<Vec<_>>();
        prop_assert!(graph.valid(&kept));
    }
}

#[test]
fn cycles_are_removed_together() {
    let source = r#"[{"id":"a","requires":["b"]},{"id":"b","requires":["a"]},{"id":"c","requires":["b"]},{"id":"goal"}]"#;
    let input = Input::parse(Format::Events, source).unwrap();
    assert!(
        input
            .deps
            .components()
            .iter()
            .any(|component| component.len() == 2)
    );
    let report = reduce(
        &input,
        source,
        &|s: &str| interested(s.contains("goal")),
        &Settings {
            strategy: Strategy::DependencyAware,
            ..Settings::default()
        },
    )
    .unwrap();
    assert_eq!(report.output, r#"[{"id":"goal"}]"#);
    assert_eq!(report.stats.invalid, 0);
}

#[test]
fn nonmonotone_exhaustive_finds_smaller_reproducer() {
    let source = "A\nB\nC\nD\n";
    let input = Input::parse(Format::Lines, source).unwrap();
    let oracle = |s: &str| interested(matches!(s, "A\nB\nC\nD\n" | "A\nB\n" | "C\n"));
    let ddmin = reduce(&input, source, &oracle, &Settings::default()).unwrap();
    let exact = reduce(
        &input,
        source,
        &oracle,
        &Settings {
            strategy: Strategy::Exhaustive,
            ..Settings::default()
        },
    )
    .unwrap();
    assert_eq!(ddmin.output, "A\nB\n");
    assert_eq!(exact.output, "C\n");
    assert_eq!(exact.guarantee, "global over valid subsequences");
}

#[test]
fn budget_and_parallel_selection_are_deterministic() {
    let source = "a\nb\nc\nd\n";
    let input = Input::parse(Format::Lines, source).unwrap();
    let oracle = |s: &str| interested(s.contains('a') || s.contains('d'));
    let serial = reduce(&input, source, &oracle, &Settings::default()).unwrap();
    for workers in [2, 4, 8] {
        let parallel = reduce(
            &input,
            source,
            &oracle,
            &Settings {
                workers,
                ..Settings::default()
            },
        )
        .unwrap();
        assert_eq!(parallel.output, serial.output);
    }
    let limited = reduce(
        &input,
        source,
        &oracle,
        &Settings {
            budget: 1,
            workers: 4,
            ..Settings::default()
        },
    )
    .unwrap();
    assert_eq!(limited.output, source);
    assert_eq!(limited.guarantee, "budget-limited");
    assert_eq!(limited.stats.oracle_executions, 1);
}

#[test]
fn repeated_trials_disable_cache_and_report_uncertainty() {
    let source = "a\nb\nc\n";
    let input = Input::parse(Format::Lines, source).unwrap();
    let calls = AtomicUsize::new(0);
    let flaky = |s: &str| {
        calls.fetch_add(1, Ordering::Relaxed);
        interested(s.contains('b'))
    };
    let report = reduce(
        &input,
        source,
        &flaky,
        &Settings {
            trials: 3,
            required: 2,
            ..Settings::default()
        },
    )
    .unwrap();
    assert_eq!(report.output, "b\n");
    assert_eq!(
        report.stats.oracle_executions,
        calls.load(Ordering::Relaxed)
    );
    assert_eq!(report.stats.cache_hits, 0);
    assert_eq!(report.guarantee, "empirical only");
    assert!(report.final_evaluation.wilson95.unwrap()[0] < 1.0);
    assert_eq!(
        evaluate(&|_: &str| Outcome::Timeout, "", 3, 2).outcome,
        Outcome::Inconclusive
    );
}

#[test]
fn timed_out_neighborhood_is_inconclusive() {
    let input = Input::parse(Format::Chars, "abc").unwrap();
    let oracle = |s: &str| {
        if s == "abc" {
            Outcome::Reproduced
        } else {
            Outcome::Timeout
        }
    };
    let report = reduce(&input, "abc", &oracle, &Settings::default()).unwrap();
    assert_eq!(report.guarantee, "inconclusive");
}

#[test]
fn candidate_cache_is_exact_and_per_run() {
    let input = Input::parse(Format::Lines, "q\nq\ntarget\n").unwrap();
    let oracle = |s: &str| interested(s.contains("target"));
    let cached = reduce(&input, "q\nq\ntarget\n", &oracle, &Settings::default()).unwrap();
    let cold = reduce(
        &input,
        "q\nq\ntarget\n",
        &oracle,
        &Settings {
            cache: 0,
            ..Settings::default()
        },
    )
    .unwrap();
    assert_eq!(cached.output, cold.output);
    assert!(cached.stats.cache_hits > 0);
    assert!(cached.stats.oracle_executions < cold.stats.oracle_executions);
    assert!(
        reduce(
            &input,
            "q\nq\ntarget\n",
            &|_: &str| Outcome::Absent,
            &Settings::default()
        )
        .is_err()
    );
}

#[test]
fn hierarchical_json_handles_single_array_and_object() {
    for source in [
        r#"{"noise":400,"found":{"goal":"yes","junk":true}}"#,
        r#"[{"goal":"yes","junk":true}]"#,
    ] {
        let input = Input::parse(Format::Json, source).unwrap();
        let oracle = |s: &str| interested(s.contains("\"goal\":\"yes\""));
        let minimized = reduce(
            &input,
            source,
            &oracle,
            &Settings {
                strategy: Strategy::Hierarchical,
                ..Settings::default()
            },
        )
        .unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&minimized.output).unwrap();
        let expected = if source.starts_with('[') {
            json!([{"goal":"yes"}])
        } else {
            json!({"found":{"goal":"yes"}})
        };
        assert_eq!(parsed, expected);
    }
}

#[test]
fn ast_reduction_keeps_valid_rust() {
    let source = "fn unused() {}\nfn check() { let temp = 10 + 31; println!(\"goal\"); }\n";
    let input = Input::parse(Format::Rust, source).unwrap();
    let result = reduce(
        &input,
        source,
        &|s: &str| interested(s.contains("goal")),
        &Settings {
            strategy: Strategy::Hierarchical,
            ..Settings::default()
        },
    )
    .unwrap();
    assert!(rust_valid(&result.output));
    assert!(!result.output.contains("unused"));
    assert!(!result.output.contains("temp"));
}

#[test]
fn csv_preserves_header_and_quoted_field_boundaries() {
    let source = "label,value\nnegative,stuff\ngoal,\"a,b\"\n";
    let input = Input::parse(Format::Csv, source).unwrap();
    let result = reduce(
        &input,
        source,
        &|s: &str| interested(s.contains("goal,\"a,b\"")),
        &Settings {
            strategy: Strategy::Hierarchical,
            ..Settings::default()
        },
    )
    .unwrap();
    assert_eq!(result.output, "label,value\ngoal,\"a,b\"\n");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]
    #[test]
    fn malformed_structured_inputs_fail_cleanly_or_validate(text in ".{0,80}") {
        for format in [Format::Json, Format::Csv, Format::Events, Format::Rust, Format::Chars, Format::Tokens] {
            if let Ok(parsed) = Input::parse(format, &text) {
                let serialized = parsed.render(&parsed.units).unwrap();
                prop_assert!(parsed.valid(&parsed.units, &serialized));
                if matches!(format, Format::Chars | Format::Tokens) {
                    prop_assert_eq!(serialized, text.as_str());
                }
            }
        }
    }
}
