use criterion::{Criterion, black_box, criterion_group, criterion_main};
use reducto::{
    adapter::{Format, Input},
    engine::{Outcome, Settings, reduce},
};

fn sparse(c: &mut Criterion) {
    for size in [32, 128, 512] {
        let text: String = (0..size).map(|id| format!("item-{id}\n")).collect();
        let needle = format!("item-{}", size / 2);
        let document = Input::parse(Format::Lines, &text).unwrap();
        let oracle = |input: &str| {
            if input.lines().any(|line| line == needle) {
                Outcome::Reproduced
            } else {
                Outcome::Absent
            }
        };
        c.bench_function(&format!("ddmin/sparse/{size}"), |bench| {
            bench.iter(|| {
                black_box(reduce(&document, &text, &oracle, &Settings::default()).unwrap());
            })
        });
    }
}

criterion_group!(benches, sparse);
criterion_main!(benches);
