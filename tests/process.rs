use reducto::{
    engine::{Oracle, Outcome},
    oracle::{ProcessConfig, ProcessOracle},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn python(script: &str) -> ProcessConfig {
    ProcessConfig {
        program: std::env::var_os("REDUCTO_TEST_PYTHON")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "python" } else { "python3" })),
        args: vec!["-c".into(), script.into()],
        timeout_ms: Some(3500),
        ..ProcessConfig::default()
    }
}

#[test]
fn validates_signature_and_exact_process_arguments() {
    let oracle = ProcessOracle::new(ProcessConfig {
        exit_code: Some(8), stderr: Some("^FAIL: expected".into()),
        ..python("import pathlib,sys; p=pathlib.Path(sys.argv[1]); sys.stderr.write(p.read_text()); sys.exit(8)")
    }).unwrap();
    assert_eq!(oracle.evaluate("FAIL: expected"), Outcome::Reproduced);
    assert_eq!(oracle.evaluate("FAIL: other"), Outcome::Absent);
}

#[test]
fn oversized_matching_output_is_inconclusive() {
    let oracle = ProcessOracle::new(ProcessConfig {
        stdout: Some("^goal".into()),
        output_limit: Some(8),
        ..python("print('goal' + 'x'*200000)")
    })
    .unwrap();
    assert_eq!(oracle.evaluate(""), Outcome::Inconclusive);
}

#[test]
fn timeout_cleans_up_descendants_that_inherit_pipes() {
    let oracle = ProcessOracle::new(ProcessConfig {
        exit_code: Some(0), timeout_ms: Some(400),
        ..python("import subprocess,sys,time; subprocess.Popen([sys.executable,'-c','import time; time.sleep(8)']); time.sleep(8)")
    }).unwrap();
    let start = Instant::now();
    assert_eq!(oracle.evaluate(""), Outcome::Timeout);
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn successful_parent_does_not_leave_pipe_holding_child() {
    let oracle = ProcessOracle::new(ProcessConfig {
        stdout: Some("^done".into()),
        ..python("import subprocess,sys; subprocess.Popen([sys.executable,'-c','import time; time.sleep(8)']); print('done')")
    }).unwrap();
    assert_eq!(oracle.evaluate(""), Outcome::Reproduced);
}

#[test]
fn json_failure_signature_is_exact() {
    let oracle = ProcessOracle::new(ProcessConfig {
        json_signature: Some("cross-check".into()),
        ..python("import pathlib,sys,json; print(json.dumps({'outcome':'reproduced','signature':pathlib.Path(sys.argv[1]).read_text()}))")
    }).unwrap();
    assert_eq!(oracle.evaluate("cross-check"), Outcome::Reproduced);
    assert_eq!(oracle.evaluate("another"), Outcome::Absent);
}

#[test]
fn validator_distinguishes_invalid_and_execution_error() {
    let script = "import pathlib,sys; s=pathlib.Path(sys.argv[1]).read_text(); sys.exit(0 if s=='valid' else 1 if s=='invalid' else 2)";
    let executable = python("").program;
    let oracle = ProcessOracle::new(ProcessConfig {
        exit_code: Some(0),
        validator: Some(executable),
        validator_args: vec!["-c".into(), script.into()],
        ..python("pass")
    })
    .unwrap();
    assert_eq!(oracle.evaluate("valid"), Outcome::Reproduced);
    assert_eq!(oracle.evaluate("invalid"), Outcome::Invalid);
    assert_eq!(oracle.evaluate("malfunction"), Outcome::ExecutionError);
}

#[cfg(windows)]
#[test]
fn windows_batch_oracle_is_rejected() {
    let oracle = ProcessOracle::new(ProcessConfig {
        exit_code: Some(0),
        program: "verify.cmd".into(),
        ..ProcessConfig::default()
    });
    assert!(oracle.is_err());
}
