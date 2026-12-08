"""Compare the release CLI with the independent Python reference on seeded predicates."""
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile
from reference import ddmin, exhaustive


ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target" / "release" / ("reducto.exe" if os.name == "nt" else "reducto")


def check(program, path, required, strategy, expected):
    predicate = "import sys,pathlib; keep=set(sys.argv[1]); actual=set(pathlib.Path(sys.argv[2]).read_text().split()); sys.exit(7 if keep <= actual else 0)"
    args = [str(program), "reduce", str(path), "--strategy", strategy, "--exit-code", "7",
            "--oracle", sys.executable, "--oracle-arg=-c", f"--oracle-arg={predicate}",
            f"--oracle-arg={''.join(required)}"]
    result = subprocess.run(args, capture_output=True, text=True, check=True, timeout=60)
    assert result.stdout.splitlines() == expected, (strategy, required, result.stdout, expected)


if __name__ == "__main__":
    rng = random.Random(42017)
    with tempfile.TemporaryDirectory() as temporary:
        path = Path(temporary) / "sequence.txt"
        items = list("abcdefgh")
        path.write_text("\n".join(items) + "\n", encoding="utf-8")
        for _ in range(12):
            required = rng.sample(items, rng.randint(1, 5))
            fails = lambda candidate: set(required) <= set(candidate)
            check(BINARY, path, required, "ddmin", ddmin(items, fails))
        required = ["c", "g"]
        check(BINARY, path, required, "exhaustive", exhaustive(items, lambda kept: set(required) <= set(kept)))
        # A true nonmonotonic predicate where the local and global outcomes differ.
        path.write_bytes(b"A\nB\nC\nD\n")
        predicate = "import sys,pathlib; x=pathlib.Path(sys.argv[1]).read_text().split(); sys.exit(7 if x in [list('ABCD'),list('AB'),list('C')] else 0)"
        for strategy, expected in [("ddmin", "A\nB\n"), ("exhaustive", "C\n")]:
            result = subprocess.run([str(BINARY), "reduce", str(path), "--strategy", strategy,
                "--exit-code", "7", "--oracle", sys.executable, "--oracle-arg=-c",
                f"--oracle-arg={predicate}"], capture_output=True, text=True, check=True)
            assert result.stdout == expected, result
    print("15 CLI/Python differential checks passed")
