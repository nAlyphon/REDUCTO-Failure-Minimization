use anyhow::{Context, Result, ensure};
use clap::{Args, Parser, Subcommand};
use reducto::{
    adapter::{Format, Input},
    engine::{Outcome, Settings, Strategy, evaluate, reduce},
    oracle::{ProcessConfig, ProcessOracle},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Reduce an input and optionally save a JSON report.
    Reduce {
        #[command(flatten)]
        input: InputArgs,
        #[command(flatten)]
        oracle: OracleArgs,
        #[arg(long, default_value = "ddmin")]
        strategy: Strategy,
        #[arg(long)]
        output: Option<PathBuf>,
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Compare strategies using independent evaluation budgets.
    Compare {
        #[command(flatten)]
        input: InputArgs,
        #[command(flatten)]
        oracle: OracleArgs,
        #[arg(
            long,
            value_delimiter = ',',
            default_value = "ddmin,greedy,dependency-aware,adaptive"
        )]
        strategies: Vec<Strategy>,
        #[arg(long)]
        report: Option<PathBuf>,
    },
    /// Re-evaluate the exact input with a fresh process for each trial.
    Replay {
        input: PathBuf,
        #[command(flatten)]
        oracle: OracleArgs,
    },
    /// Print a saved JSON report.
    Inspect { report: PathBuf },
    /// Parse an input and validate built-in structural constraints.
    Validate {
        input: PathBuf,
        #[arg(long, default_value = "events")]
        format: Format,
    },
}

#[derive(Args)]
struct InputArgs {
    input: PathBuf,
    #[arg(long, default_value = "lines")]
    format: Format,
    #[arg(long, default_value_t = 1000)]
    budget: usize,
    #[arg(long, default_value_t = 1)]
    threads: usize,
    #[arg(long, default_value_t = 512)]
    cache: usize,
    #[arg(long)]
    trace: bool,
    #[arg(short, long)]
    verbose: bool,
}

#[derive(Args)]
struct OracleArgs {
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long)]
    oracle: Option<PathBuf>,
    #[arg(long, allow_hyphen_values = true)]
    oracle_arg: Vec<String>,
    #[arg(long)]
    cwd: Option<PathBuf>,
    #[arg(long)]
    validator: Option<PathBuf>,
    #[arg(long, allow_hyphen_values = true)]
    validator_arg: Vec<String>,
    #[arg(long, allow_hyphen_values = true)]
    exit_code: Option<i32>,
    #[arg(long)]
    stdout_regex: Option<String>,
    #[arg(long)]
    stderr_regex: Option<String>,
    #[arg(long)]
    json_signature: Option<String>,
    #[arg(long)]
    timeout_ms: Option<u64>,
    #[arg(long)]
    output_limit: Option<usize>,
    #[arg(long)]
    cpu_seconds: Option<u64>,
    #[arg(long, default_value_t = 1)]
    trials: usize,
    #[arg(long)]
    required: Option<usize>,
}

impl OracleArgs {
    fn build(&self, input: &Path) -> Result<ProcessOracle> {
        let mut config: ProcessConfig = if let Some(path) = &self.config {
            serde_json::from_str(&read(path)?).context("invalid oracle configuration")?
        } else {
            ProcessConfig::default()
        };
        if let Some(oracle) = &self.oracle {
            config.program = oracle.clone();
        }
        if !self.oracle_arg.is_empty() {
            config.args.clone_from(&self.oracle_arg);
        }
        if !self.validator_arg.is_empty() {
            config.validator_args.clone_from(&self.validator_arg);
        }
        config.cwd = self.cwd.clone().or(config.cwd);
        config.validator = self.validator.clone().or(config.validator);
        config.exit_code = self.exit_code.or(config.exit_code);
        config.stdout = self.stdout_regex.clone().or(config.stdout);
        config.stderr = self.stderr_regex.clone().or(config.stderr);
        config.json_signature = self.json_signature.clone().or(config.json_signature);
        config.timeout_ms = self.timeout_ms.or(config.timeout_ms);
        config.output_limit = self.output_limit.or(config.output_limit);
        config.cpu_seconds = self.cpu_seconds.or(config.cpu_seconds);
        if config.suffix.is_none() {
            config.suffix = input
                .extension()
                .and_then(|extension| extension.to_str())
                .filter(|extension| extension.bytes().all(|b| b.is_ascii_alphanumeric()))
                .map(|extension| format!(".{extension}"));
        }
        ensure!(
            (1..=self.trials).contains(&self.required()),
            "expected 1 <= required <= trials"
        );
        ProcessOracle::new(config)
    }

    fn required(&self) -> usize {
        self.required.unwrap_or(self.trials)
    }
}

impl InputArgs {
    fn settings(&self, strategy: Strategy, oracle: &OracleArgs) -> Settings {
        Settings {
            strategy,
            budget: self.budget,
            workers: self.threads,
            cache: self.cache,
            trials: oracle.trials,
            required: oracle.required(),
            trace: self.trace || self.verbose,
        }
    }
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).with_context(|| format!("read {}", path.display()))
}

fn write(path: &Path, content: impl AsRef<[u8]>) -> Result<()> {
    fs::write(path, content).with_context(|| format!("write {}", path.display()))
}

fn different(left: &Path, right: &Path) -> bool {
    fn normalize(path: &Path) -> PathBuf {
        path.canonicalize().unwrap_or_else(|_| {
            let parent = path
                .parent()
                .filter(|path| !path.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            parent
                .canonicalize()
                .unwrap_or_else(|_| parent.to_path_buf())
                .join(path.file_name().unwrap_or_default())
        })
    }
    let left = normalize(left);
    let right = normalize(right);
    if cfg!(windows) {
        !left
            .to_string_lossy()
            .eq_ignore_ascii_case(&right.to_string_lossy())
    } else {
        left != right
    }
}

fn show(report: &reducto::engine::Report, verbose: bool) {
    eprintln!(
        "{} → {} units, {} → {} bytes, {} trials, {} invalid, {:.2} ms ({})",
        report.input_units,
        report.output_units,
        report.input_bytes,
        report.output_bytes,
        report.stats.oracle_executions,
        report.stats.invalid,
        report.elapsed_ms,
        report.guarantee
    );
    if verbose {
        for step in &report.steps {
            eprintln!(
                "{}: {} units {:?}{}{}",
                step.phase,
                step.units,
                step.outcome,
                if step.accepted { " accepted" } else { "" },
                if step.cached { " cached" } else { "" }
            );
        }
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Reduce {
            input,
            oracle,
            strategy,
            output,
            report,
        } => {
            for path in output.iter().chain(report.iter()) {
                ensure!(
                    different(&input.input, path),
                    "refusing to overwrite the input"
                );
            }
            if let (Some(a), Some(b)) = (&output, &report) {
                ensure!(different(a, b), "output and report must be different files");
            }
            let text = read(&input.input)?;
            let document = Input::parse(input.format, &text)?;
            let result = reduce(
                &document,
                &text,
                &oracle.build(&input.input)?,
                &input.settings(strategy, &oracle),
            )?;
            if let Some(path) = report {
                write(&path, serde_json::to_string_pretty(&result)?)?;
            }
            if let Some(path) = output {
                write(&path, &result.output)?;
            } else {
                print!("{}", result.output);
            }
            show(&result, input.verbose);
        }
        Command::Compare {
            input,
            oracle,
            strategies,
            report,
        } => {
            if let Some(path) = &report {
                ensure!(
                    different(&input.input, path),
                    "refusing to overwrite the input"
                );
            }
            let text = read(&input.input)?;
            let document = Input::parse(input.format, &text)?;
            let process = oracle.build(&input.input)?;
            let results = strategies
                .into_iter()
                .map(|strategy| {
                    eprintln!("{strategy:?}");
                    let result = reduce(
                        &document,
                        &text,
                        &process,
                        &input.settings(strategy, &oracle),
                    )?;
                    show(&result, input.verbose);
                    Ok(result)
                })
                .collect::<Result<Vec<_>>>()?;
            let json = serde_json::to_string_pretty(&results)?;
            if let Some(path) = report {
                write(&path, json)?;
            } else {
                println!("{json}");
            }
        }
        Command::Replay { input, oracle } => {
            let result = evaluate(
                &oracle.build(&input)?,
                &read(&input)?,
                oracle.trials,
                oracle.required(),
            );
            println!("{}", serde_json::to_string_pretty(&result)?);
            ensure!(
                result.outcome == Outcome::Reproduced,
                "target failure not reproduced"
            );
        }
        Command::Inspect { report } => {
            let value: serde_json::Value = serde_json::from_str(&read(&report)?)?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
        Command::Validate { input, format } => {
            let original = read(&input)?;
            let document = Input::parse(format, &original)?;
            ensure!(
                document.valid(&document.units, &original),
                "structural validation failed"
            );
            println!(
                "valid: {} units, {} dependency components",
                document.units.len(),
                document.deps.components().len()
            );
        }
    }
    Ok(())
}
