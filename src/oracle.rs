use crate::engine::{Oracle, Outcome};
use anyhow::{Context, Result, ensure};
use command_group::CommandGroup;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::{
    fs,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProcessConfig {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub validator: Option<PathBuf>,
    pub validator_args: Vec<String>,
    pub exit_code: Option<i32>,
    pub stdout: Option<String>,
    pub stderr: Option<String>,
    pub json_signature: Option<String>,
    pub timeout_ms: Option<u64>,
    pub output_limit: Option<usize>,
    pub suffix: Option<String>,
    pub cpu_seconds: Option<u64>,
}

pub struct ProcessOracle {
    config: ProcessConfig,
    stdout: Option<Regex>,
    stderr: Option<Regex>,
}

enum LaunchError {
    Timeout,
    Io(io::Error),
}

struct Captured {
    bytes: Vec<u8>,
    truncated: bool,
}

struct Run {
    status: ExitStatus,
    stdout: Captured,
    stderr: Captured,
}

impl ProcessOracle {
    pub fn new(mut config: ProcessConfig) -> Result<Self> {
        ensure!(
            !config.program.as_os_str().is_empty(),
            "provide --oracle or program in --config"
        );
        ensure!(
            config.exit_code.is_some()
                || config.stdout.is_some()
                || config.stderr.is_some()
                || config.json_signature.is_some(),
            "provide an exit code, output regex, or JSON signature"
        );
        ensure!(
            config.timeout_ms.unwrap_or(2000) > 0,
            "timeout must be positive"
        );
        ensure!(
            (1..=16 * 1024 * 1024).contains(&config.output_limit.unwrap_or(65536)),
            "output limit must be 1..=16777216 bytes"
        );
        if let Some(suffix) = &config.suffix {
            ensure!(
                suffix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')),
                "invalid candidate suffix"
            );
        }
        if let Some(seconds) = config.cpu_seconds {
            ensure!(
                cfg!(unix) && seconds > 0 && seconds <= 86400,
                "CPU limit requires Unix and 1..=86400 seconds"
            );
        }
        config.program = resolve(&config.program)?;
        config.validator = config.validator.as_deref().map(resolve).transpose()?;
        config.cwd = config.cwd.as_deref().map(fs::canonicalize).transpose()?;
        if let Some(cwd) = &config.cwd {
            ensure!(cwd.is_dir(), "working directory must be a directory");
        }
        let stdout = config
            .stdout
            .as_deref()
            .map(Regex::new)
            .transpose()
            .context("invalid stdout regex")?;
        let stderr = config
            .stderr
            .as_deref()
            .map(Regex::new)
            .transpose()
            .context("invalid stderr regex")?;
        Ok(Self {
            config,
            stdout,
            stderr,
        })
    }

    fn run(
        &self,
        program: &Path,
        args: &[String],
        file: &Path,
        workspace: &Path,
    ) -> Result<Run, LaunchError> {
        let mut command = Command::new(program);
        let mut replaced = false;
        for arg in args {
            if arg == "{input}" {
                command.arg(file);
                replaced = true;
            } else {
                command.arg(arg);
            }
        }
        if !replaced {
            command.arg(file);
        }
        command
            .current_dir(self.config.cwd.as_deref().unwrap_or(workspace))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        if let Some(seconds) = self.config.cpu_seconds {
            use std::os::unix::process::CommandExt;
            // This child-side hook calls only the async-signal-safe setrlimit system interface.
            unsafe {
                command.pre_exec(move || {
                    let limit = libc::rlimit {
                        rlim_cur: seconds as _,
                        rlim_max: seconds as _,
                    };
                    if libc::setrlimit(libc::RLIMIT_CPU, &limit) == 0 {
                        Ok(())
                    } else {
                        Err(io::Error::last_os_error())
                    }
                });
            }
        }
        #[cfg(windows)]
        let child = command.group().kill_on_drop(true).spawn();
        #[cfg(unix)]
        let child = command.group_spawn();
        let mut child = child.map_err(LaunchError::Io)?;
        let limit = self.config.output_limit.unwrap_or(65536);
        let stdout = drain(child.inner().stdout.take().unwrap(), limit);
        let stderr = drain(child.inner().stderr.take().unwrap(), limit);
        let timeout = Duration::from_millis(self.config.timeout_ms.unwrap_or(2000));
        let start = Instant::now();
        let status = loop {
            match child.inner().try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(2)),
                Ok(None) => break Err(LaunchError::Timeout),
                Err(error) => break Err(LaunchError::Io(error)),
            }
        };
        // Terminate descendants even when the direct child has already returned.
        let _ = child.kill();
        let _ = child.inner().wait();
        drop(child);
        let receive = |receiver: mpsc::Receiver<io::Result<Captured>>| {
            receiver
                .recv_timeout(Duration::from_millis(200))
                .map_err(|error| LaunchError::Io(io::Error::other(error)))?
                .map_err(LaunchError::Io)
        };
        let stdout = receive(stdout);
        let stderr = receive(stderr);
        Ok(Run {
            status: status?,
            stdout: stdout?,
            stderr: stderr?,
        })
    }

    fn classify(&self, run: Run) -> Outcome {
        if let Some(code) = self.config.exit_code {
            if run.status.code() != Some(code) {
                return if run.status.code().is_none() {
                    Outcome::Inconclusive
                } else {
                    Outcome::Absent
                };
            }
        } else if self.config.json_signature.is_some() && !run.status.success() {
            return Outcome::ExecutionError;
        }
        if (self.stdout.is_some() || self.config.json_signature.is_some()) && run.stdout.truncated
            || self.stderr.is_some() && run.stderr.truncated
        {
            return Outcome::Inconclusive;
        }
        if self
            .stdout
            .as_ref()
            .is_some_and(|p| !p.is_match(&String::from_utf8_lossy(&run.stdout.bytes)))
            || self
                .stderr
                .as_ref()
                .is_some_and(|p| !p.is_match(&String::from_utf8_lossy(&run.stderr.bytes)))
        {
            return Outcome::Absent;
        }
        if let Some(expected) = &self.config.json_signature {
            let Ok(result) = serde_json::from_slice::<JsonResult>(&run.stdout.bytes) else {
                return Outcome::Inconclusive;
            };
            if result.outcome == Outcome::Reproduced && result.signature.as_ref() != Some(expected)
            {
                return Outcome::Absent;
            }
            return result.outcome;
        }
        if run.status.code().is_none() {
            Outcome::Inconclusive
        } else {
            Outcome::Reproduced
        }
    }
}

#[derive(Deserialize)]
struct JsonResult {
    outcome: Outcome,
    signature: Option<String>,
}

fn resolve(path: &Path) -> Result<PathBuf> {
    if cfg!(windows) {
        let batch = path
            .extension()
            .and_then(|value| value.to_str())
            .is_some_and(|value| {
                value.eq_ignore_ascii_case("bat") || value.eq_ignore_ascii_case("cmd")
            });
        ensure!(
            !batch,
            "Windows batch files require a shell and cannot be oracle executables"
        );
    }
    if path.components().count() > 1 || path.exists() {
        let canonical =
            fs::canonicalize(path).with_context(|| format!("resolve {}", path.display()))?;
        ensure!(canonical.is_file(), "{} is not a file", path.display());
        Ok(canonical)
    } else {
        Ok(path.to_owned())
    }
}

fn drain(
    mut pipe: impl Read + Send + 'static,
    limit: usize,
) -> mpsc::Receiver<io::Result<Captured>> {
    let (send, receive) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let result = (|| {
            let mut captured = Captured {
                bytes: Vec::new(),
                truncated: false,
            };
            let mut chunk = [0; 8192];
            loop {
                let count = pipe.read(&mut chunk)?;
                if count == 0 {
                    return Ok(captured);
                }
                let retain = count.min(limit - captured.bytes.len());
                captured.bytes.extend_from_slice(&chunk[..retain]);
                captured.truncated |= retain < count;
            }
        })();
        let _ = send.send(result);
    });
    receive
}

fn launch_error(error: LaunchError) -> Outcome {
    match error {
        LaunchError::Timeout => Outcome::Timeout,
        LaunchError::Io(error) => {
            eprintln!("oracle process: {error}");
            Outcome::ExecutionError
        }
    }
}

impl Oracle for ProcessOracle {
    fn evaluate(&self, input: &str) -> Outcome {
        let temp = match tempfile::Builder::new().prefix("reducto-").tempdir() {
            Ok(temp) => temp,
            Err(error) => return launch_error(LaunchError::Io(error)),
        };
        let path = temp.path().join(format!(
            "candidate{}",
            self.config.suffix.as_deref().unwrap_or(".txt")
        ));
        if let Err(error) = fs::write(&path, input) {
            return launch_error(LaunchError::Io(error));
        }
        if let Some(validator) = &self.config.validator {
            match self.run(validator, &self.config.validator_args, &path, temp.path()) {
                Ok(run) => match run.status.code() {
                    Some(0) => {}
                    Some(1) => return Outcome::Invalid,
                    _ => return Outcome::ExecutionError,
                },
                Err(error) => return launch_error(error),
            }
        }
        match self.run(&self.config.program, &self.config.args, &path, temp.path()) {
            Ok(run) => self.classify(run),
            Err(error) => launch_error(error),
        }
    }
}
