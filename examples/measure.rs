use reducto::{
    adapter::{Format, Input},
    engine::{Outcome, Settings, Strategy, reduce},
};
use serde_json::{Value, json};
use std::time::Duration;

fn verdict(matches: bool) -> Outcome {
    if matches {
        Outcome::Reproduced
    } else {
        Outcome::Absent
    }
}

fn workload(
    name: &str,
    format: Format,
    source: String,
    oracle: &(impl Fn(&str) -> Outcome + Sync),
    strategies: &[(Strategy, usize)],
    reports: &mut Vec<Value>,
) {
    let input = Input::parse(format, &source).unwrap();
    for &(strategy, workers) in strategies {
        let settings = Settings {
            strategy,
            workers,
            budget: 1200,
            ..Settings::default()
        };
        let rows: Vec<_> = (0..5)
            .map(|_| {
                let report = reduce(&input, &source, oracle, &settings).unwrap();
                assert_eq!(oracle(&report.output), Outcome::Reproduced);
                serde_json::to_value(report).unwrap()
            })
            .collect();
        reports.push(json!({"workload": name, "runs": rows}));
    }
}

fn main() {
    let mut reports = Vec::new();
    let strategies = [
        Strategy::Ddmin,
        Strategy::Greedy,
        Strategy::DependencyAware,
        Strategy::Hierarchical,
        Strategy::CostGuided,
        Strategy::Adaptive,
    ]
    .map(|strategy| (strategy, 1));
    for size in [24_usize, 96] {
        for density in [3_usize, 8] {
            for seed in [11_usize, 29] {
                let trigger = format!("e{}", size - 2);
                let items: Vec<_> = (0..size)
                    .map(|i| {
                        let requires = if i > 0 && (i + seed) % density != 0 {
                            vec![format!("e{}", (i - 1) / 2)]
                        } else {
                            Vec::new()
                        };
                        json!({"id": format!("e{i}"), "requires": requires})
                    })
                    .collect();
                let oracle = |input: &str| {
                    verdict(
                        serde_json::from_str::<Vec<Value>>(input)
                            .unwrap()
                            .iter()
                            .any(|event| event["id"] == trigger),
                    )
                };
                workload(
                    &format!("events-{size}-density-{density}-seed-{seed}"),
                    Format::Events,
                    serde_json::to_string(&items).unwrap(),
                    &oracle,
                    &strategies,
                    &mut reports,
                );
            }
        }
    }
    let text: String = (0..48).map(|id| format!("row-{id}\n")).collect();
    let expensive = |input: &str| {
        std::thread::sleep(Duration::from_millis(4));
        verdict(
            [3, 17, 40]
                .into_iter()
                .all(|id| input.lines().any(|line| line == format!("row-{id}"))),
        )
    };
    workload(
        "latency-simulation-4ms",
        Format::Lines,
        text.clone(),
        &expensive,
        &[
            (Strategy::Ddmin, 1),
            (Strategy::Ddmin, 2),
            (Strategy::Ddmin, 4),
            (Strategy::Ddmin, 8),
        ],
        &mut reports,
    );
    workload(
        "dense-lines",
        Format::Lines,
        text,
        &|input: &str| {
            verdict(
                (0..48)
                    .filter(|id| id % 2 == 0)
                    .all(|id| input.lines().any(|line| line == format!("row-{id}"))),
            )
        },
        &strategies,
        &mut reports,
    );
    workload(
        "nested-json",
        Format::Json,
        json!({"junk":[1,2,3], "branch":{"child":[{"key":"goal","noise":true},42]}}).to_string(),
        &|input: &str| verdict(input.contains("\"key\":\"goal\"")),
        &strategies,
        &mut reports,
    );
    workload(
        "nonmonotone-lines",
        Format::Lines,
        "A\nB\nC\nD\n".to_owned(),
        &|input: &str| verdict(matches!(input, "A\nB\nC\nD\n" | "A\nB\n" | "C\n")),
        &[
            (Strategy::Ddmin, 1),
            (Strategy::Greedy, 1),
            (Strategy::Exhaustive, 1),
        ],
        &mut reports,
    );
    let compiler = std::process::Command::new("rustc")
        .arg("-vV")
        .output()
        .unwrap();
    let result = json!({"platform": std::env::consts::OS, "architecture": std::env::consts::ARCH,
        "cpu": std::env::var("PROCESSOR_IDENTIFIER").ok(), "logical_threads": std::thread::available_parallelism().ok().map(|n| n.get()),
        "rustc":String::from_utf8_lossy(&compiler.stdout), "optimization": if cfg!(debug_assertions) {"debug"} else {"cargo release"},
        "measurements": reports});
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
}
