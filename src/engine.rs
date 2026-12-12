use crate::adapter::{Format, Input, Unit, edit_candidates};
use anyhow::{Result, ensure};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Reproduced,
    Absent,
    Invalid,
    Timeout,
    ExecutionError,
    Inconclusive,
}

pub trait Oracle: Sync {
    fn evaluate(&self, input: &str) -> Outcome;
}

impl<F: Fn(&str) -> Outcome + Sync> Oracle for F {
    fn evaluate(&self, input: &str) -> Outcome {
        self(input)
    }
}

#[derive(Clone, Copy, Debug, clap::ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Strategy {
    Ddmin,
    Greedy,
    DependencyAware,
    Hierarchical,
    CostGuided,
    Adaptive,
    Exhaustive,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub strategy: Strategy,
    pub budget: usize,
    pub workers: usize,
    pub cache: usize,
    pub trials: usize,
    pub required: usize,
    pub trace: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            strategy: Strategy::Ddmin,
            budget: 1000,
            workers: 1,
            cache: 512,
            trials: 1,
            required: 1,
            trace: false,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Evaluation {
    pub outcome: Outcome,
    pub hits: usize,
    pub trials: usize,
    pub wilson95: Option<[f64; 2]>,
}

pub fn evaluate(oracle: &impl Oracle, text: &str, trials: usize, required: usize) -> Evaluation {
    let mut hits = 0;
    let mut misses = 0;
    let mut first = Outcome::Inconclusive;
    for _ in 0..trials {
        first = oracle.evaluate(text);
        match first {
            Outcome::Reproduced => hits += 1,
            Outcome::Absent => misses += 1,
            _ => {}
        }
    }
    let outcome = if trials == 1 {
        first
    } else if hits >= required {
        Outcome::Reproduced
    } else if hits + (trials - hits - misses) < required {
        Outcome::Absent
    } else {
        Outcome::Inconclusive
    };
    let wilson95 = (trials > 1 && hits + misses == trials).then(|| wilson(hits, trials));
    Evaluation {
        outcome,
        hits,
        trials,
        wilson95,
    }
}

fn wilson(hits: usize, trials: usize) -> [f64; 2] {
    let n = trials as f64;
    let p = hits as f64 / n;
    let z = 1.959_963_984_540_054_f64;
    let scale = 1.0 + z * z / n;
    let center = (p + z * z / (2.0 * n)) / scale;
    let margin = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / scale;
    [(center - margin).max(0.0), (center + margin).min(1.0)]
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub candidates: usize,
    pub oracle_executions: usize,
    pub cache_hits: usize,
    pub invalid: usize,
    pub uncertain: usize,
    pub accepted: usize,
}

#[derive(Debug, Serialize)]
pub struct Step {
    pub phase: &'static str,
    pub units: usize,
    pub bytes: usize,
    pub retained_ids: Vec<usize>,
    pub outcome: Outcome,
    pub accepted: bool,
    pub cached: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub format: Format,
    pub strategy: Strategy,
    pub input_units: usize,
    pub input_bytes: usize,
    pub output_units: usize,
    pub output_bytes: usize,
    pub budget: usize,
    pub workers: usize,
    pub elapsed_ms: f64,
    pub guarantee: &'static str,
    pub baseline: Evaluation,
    pub final_evaluation: Evaluation,
    pub stats: Stats,
    pub steps: Vec<Step>,
    #[serde(skip)]
    pub output: String,
}

struct Candidate {
    units: Vec<Unit>,
    text: String,
}

struct Search<'a, O> {
    input: &'a Input,
    oracle: &'a O,
    settings: &'a Settings,
    pool: Option<rayon::ThreadPool>,
    stats: Stats,
    cache: HashMap<String, Evaluation>,
    fifo: VecDeque<String>,
    steps: Vec<Step>,
    final_eval: Evaluation,
    budget_limited: bool,
}

impl<O: Oracle> Search<'_, O> {
    fn remember(&mut self, text: String, evaluation: Evaluation) {
        if self.settings.cache == 0
            || self.settings.trials > 1
            || !matches!(
                evaluation.outcome,
                Outcome::Reproduced | Outcome::Absent | Outcome::Invalid
            )
            || self.cache.contains_key(&text)
        {
            return;
        }
        if self.cache.len() == self.settings.cache {
            self.cache.remove(&self.fifo.pop_front().unwrap());
        }
        self.fifo.push_back(text.clone());
        self.cache.insert(text, evaluation);
    }

    fn trace(
        &mut self,
        phase: &'static str,
        candidate: &Candidate,
        outcome: Outcome,
        accepted: bool,
        cached: bool,
    ) {
        if self.settings.trace {
            self.steps.push(Step {
                phase,
                units: candidate.units.len(),
                bytes: candidate.text.len(),
                retained_ids: candidate.units.iter().map(|u| u.id).collect(),
                outcome,
                accepted,
                cached,
            });
        }
    }

    fn first(
        &mut self,
        phase: &'static str,
        current: &[Unit],
        proposals: impl IntoIterator<Item = Vec<Unit>>,
        cost_guided: bool,
    ) -> Result<Option<Vec<Unit>>> {
        let current_cost = (current.len(), self.input.render(current)?.len());
        let mut seen = HashSet::new();
        let mut candidates = Vec::new();
        for units in proposals {
            let text = self.input.render(&units)?;
            if (units.len(), text.len()) >= current_cost {
                continue;
            }
            let key = (
                units.iter().map(|unit| unit.id).collect::<Vec<_>>(),
                text.clone(),
            );
            if seen.insert(key) {
                candidates.push(Candidate { units, text });
            }
        }
        if cost_guided {
            candidates.sort_by_key(|candidate| (candidate.units.len(), candidate.text.len()));
        }
        for band in candidates.chunks(self.settings.workers) {
            let mut scheduled = Vec::new();
            let mut results = vec![None; band.len()];
            let mut pending = HashMap::new();
            let mut followers = Vec::new();
            for (position, candidate) in band.iter().enumerate() {
                if !self.input.valid(&candidate.units, &candidate.text) {
                    self.stats.candidates += 1;
                    self.stats.invalid += 1;
                    self.trace(phase, candidate, Outcome::Invalid, false, false);
                    continue;
                }
                if let Some(result) = self.cache.get(&candidate.text) {
                    self.stats.candidates += 1;
                    self.stats.cache_hits += 1;
                    results[position] = Some((result.clone(), true));
                    continue;
                }
                if self.settings.trials == 1
                    && self.settings.cache > 0
                    && let Some(&leader) = pending.get(candidate.text.as_str())
                {
                    self.stats.candidates += 1;
                    self.stats.cache_hits += 1;
                    followers.push((position, leader));
                    continue;
                }
                if self.settings.budget - self.stats.oracle_executions < self.settings.trials {
                    self.budget_limited = true;
                    break;
                }
                self.stats.candidates += 1;
                self.stats.oracle_executions += self.settings.trials;
                pending.insert(candidate.text.as_str(), position);
                scheduled.push((position, candidate));
            }
            let trial = |(position, candidate): &(usize, &Candidate)| {
                (
                    *position,
                    evaluate(
                        self.oracle,
                        &candidate.text,
                        self.settings.trials,
                        self.settings.required,
                    ),
                )
            };
            let evaluated: Vec<_> = if let Some(pool) = &self.pool {
                pool.install(|| scheduled.par_iter().map(trial).collect())
            } else {
                scheduled.iter().map(trial).collect()
            };
            for (position, evaluation) in evaluated {
                self.remember(band[position].text.clone(), evaluation.clone());
                results[position] = Some((evaluation, false));
            }
            for (position, leader) in followers {
                results[position] = results[leader]
                    .clone()
                    .map(|(evaluation, _)| (evaluation, true));
            }
            let mut winner = None;
            for (position, result) in results.into_iter().enumerate() {
                if let Some((evaluation, cached)) = result {
                    let accept = evaluation.outcome == Outcome::Reproduced && winner.is_none();
                    if matches!(
                        evaluation.outcome,
                        Outcome::Timeout | Outcome::ExecutionError | Outcome::Inconclusive
                    ) {
                        self.stats.uncertain += 1;
                    }
                    if evaluation.outcome == Outcome::Invalid {
                        self.stats.invalid += 1;
                    }
                    self.trace(phase, &band[position], evaluation.outcome, accept, cached);
                    if accept {
                        self.stats.accepted += 1;
                        self.final_eval = evaluation;
                        winner = Some(band[position].units.clone());
                    }
                }
            }
            if winner.is_some() || self.budget_limited {
                return Ok(winner);
            }
        }
        Ok(None)
    }
}

fn partition(current: &[Unit], groups: usize, complement: bool) -> Vec<Vec<Unit>> {
    (0..groups)
        .map(|group| {
            let start = group * current.len() / groups;
            let end = (group + 1) * current.len() / groups;
            if complement {
                current[..start]
                    .iter()
                    .chain(&current[end..])
                    .cloned()
                    .collect()
            } else {
                current[start..end].to_vec()
            }
        })
        .collect()
}

fn closed(input: &Input, current: &[Unit], proposals: Vec<Vec<Unit>>) -> Vec<Vec<Unit>> {
    if !input.deps.has_edges() {
        return proposals;
    }
    proposals
        .into_iter()
        .map(|proposal| {
            let kept: HashSet<_> = proposal.iter().map(|u| u.id).collect();
            let removed = input.deps.deletion_closure(
                current
                    .iter()
                    .filter(|u| !kept.contains(&u.id))
                    .map(|u| u.id),
            );
            current
                .iter()
                .filter(|u| !removed.contains(&u.id))
                .cloned()
                .collect()
        })
        .collect()
}

fn ddmin<O: Oracle>(
    search: &mut Search<O>,
    mut current: Vec<Unit>,
    dependencies: bool,
) -> Result<Vec<Unit>> {
    let mut granularity = 2;
    while !current.is_empty() && !search.budget_limited {
        let n = granularity.min(current.len());
        let input = search.input;
        let proposals = |complement| {
            let items = partition(&current, n, complement);
            if dependencies {
                closed(input, &current, items)
            } else {
                items
            }
        };
        if let Some(candidate) = search.first("subset", &current, proposals(false), false)? {
            current = candidate;
            granularity = 2;
        } else if search.budget_limited {
            break;
        } else if let Some(candidate) =
            search.first("complement", &current, proposals(true), false)?
        {
            current = candidate;
            granularity = n.saturating_sub(1).max(2);
        } else if n < current.len() {
            granularity = n.saturating_mul(2).min(current.len());
        } else {
            break;
        }
    }
    Ok(current)
}

fn single_edits(input: &Input, units: &[Unit]) -> Result<Vec<Vec<Unit>>> {
    let mut proposals = Vec::new();
    for (index, unit) in units.iter().enumerate() {
        for replacement in edit_candidates(input.format, &unit.text)? {
            let mut candidate = units.to_vec();
            candidate[index].text = replacement;
            proposals.push(candidate);
        }
    }
    Ok(proposals)
}

fn local<O: Oracle>(search: &mut Search<O>, mut current: Vec<Unit>) -> Result<Vec<Unit>> {
    let strategy = search.settings.strategy;
    let structural = !matches!(strategy, Strategy::Greedy);
    let cost_guided = matches!(strategy, Strategy::CostGuided);
    let adaptive = matches!(strategy, Strategy::Adaptive);
    let mut pulls = [0_usize; 2];
    let mut rewards = [0.0; 2];
    while !search.budget_limited && !current.is_empty() {
        let score = |i: usize| {
            if pulls[i] == 0 {
                return f64::INFINITY;
            }
            let n = pulls[i] as f64;
            rewards[i] / n + (2.0 * ((pulls[0] + pulls[1]) as f64).ln() / n).sqrt()
        };
        let order = if adaptive && score(1) > score(0) {
            [1, 0]
        } else {
            [0, 1]
        };
        let mut improved = None;
        for op in order {
            if search.budget_limited || (op == 1 && !structural) {
                break;
            }
            let prior = search.stats.oracle_executions;
            let (phase, candidates) = if op == 0 {
                (
                    "delete",
                    closed(
                        search.input,
                        &current,
                        partition(&current, current.len(), true),
                    ),
                )
            } else {
                ("simplify", single_edits(search.input, &current)?)
            };
            improved = search.first(phase, &current, candidates, cost_guided)?;
            pulls[op] += 1;
            if let Some(candidate) = &improved {
                let saved = search
                    .input
                    .render(&current)?
                    .len()
                    .saturating_sub(search.input.render(candidate)?.len());
                let attempts = (search.stats.oracle_executions - prior).max(1);
                rewards[op] += (saved as f64 / attempts as f64).ln_1p();
                break;
            }
        }
        if let Some(candidate) = improved {
            current = candidate;
        } else {
            break;
        }
    }
    Ok(current)
}

pub fn reduce(
    input: &Input,
    original: &str,
    oracle: &impl Oracle,
    settings: &Settings,
) -> Result<Report> {
    ensure!(
        settings.workers > 0 && settings.workers <= 128,
        "workers must be between 1 and 128"
    );
    ensure!(
        settings.trials > 0 && settings.required > 0 && settings.required <= settings.trials,
        "expected 1 <= required <= trials"
    );
    ensure!(
        settings.budget >= settings.trials,
        "budget cannot cover baseline trials"
    );
    if matches!(settings.strategy, Strategy::Exhaustive) {
        ensure!(
            input.units.len() <= 18,
            "exhaustive strategy is limited to 18 units"
        );
    }
    let start = Instant::now();
    let baseline = evaluate(oracle, original, settings.trials, settings.required);
    ensure!(
        baseline.outcome == Outcome::Reproduced,
        "original input failed baseline: {:?}",
        baseline.outcome
    );
    let canonical = input.render(&input.units)?;
    let mut search = Search {
        input,
        oracle,
        settings,
        pool: if settings.workers > 1 {
            Some(
                rayon::ThreadPoolBuilder::new()
                    .num_threads(settings.workers)
                    .build()?,
            )
        } else {
            None
        },
        stats: Stats {
            oracle_executions: settings.trials,
            ..Stats::default()
        },
        cache: HashMap::new(),
        fifo: VecDeque::new(),
        steps: Vec::new(),
        final_eval: baseline.clone(),
        budget_limited: false,
    };
    if canonical != original {
        ensure!(
            settings.budget - search.stats.oracle_executions >= settings.trials,
            "budget cannot cover canonical input trials"
        );
        let evaluation = evaluate(oracle, &canonical, settings.trials, settings.required);
        search.stats.oracle_executions += settings.trials;
        ensure!(
            evaluation.outcome == Outcome::Reproduced,
            "canonical input changes target outcome: {:?}",
            evaluation.outcome
        );
        search.final_eval = evaluation;
    }
    search.remember(canonical, search.final_eval.clone());
    let mut current = input.units.clone();
    match settings.strategy {
        Strategy::Ddmin => current = ddmin(&mut search, current, false)?,
        Strategy::DependencyAware => current = ddmin(&mut search, current, true)?,
        Strategy::Greedy | Strategy::CostGuided | Strategy::Adaptive => {
            current = local(&mut search, current)?
        }
        Strategy::Hierarchical => {
            current = ddmin(&mut search, current, true)?;
            current = local(&mut search, current)?;
        }
        Strategy::Exhaustive => {
            let count = input.units.len();
            'sizes: for size in 0..count {
                let mut candidates = Vec::new();
                for mask in 0..(1_usize << count) {
                    if mask.count_ones() as usize != size {
                        continue;
                    }
                    candidates.push(
                        input
                            .units
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| mask & (1 << i) != 0)
                            .map(|(_, unit)| unit.clone())
                            .collect(),
                    );
                }
                if let Some(result) = search.first("exhaustive", &current, candidates, true)? {
                    current = result;
                    break 'sizes;
                }
                if search.budget_limited {
                    break;
                }
            }
        }
    }
    let guarantee = if search.budget_limited {
        "budget-limited"
    } else if search.stats.uncertain != 0 {
        "inconclusive"
    } else if settings.trials > 1 {
        "empirical only"
    } else {
        match settings.strategy {
            Strategy::Exhaustive => "global over valid subsequences",
            Strategy::Ddmin => "1-minimal among valid single deletions",
            Strategy::DependencyAware | Strategy::Greedy => "closed-deletion local minimum",
            _ => "local minimum under configured operators",
        }
    };
    let output = input.render(&current)?;
    Ok(Report {
        format: input.format,
        strategy: settings.strategy,
        input_units: input.units.len(),
        input_bytes: original.len(),
        output_units: current.len(),
        output_bytes: output.len(),
        budget: settings.budget,
        workers: settings.workers,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        guarantee,
        baseline,
        final_evaluation: search.final_eval,
        stats: search.stats,
        steps: search.steps,
        output,
    })
}
