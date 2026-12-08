"""Classify an expected AETHER runtime diagnostic while preserving type validity."""
import json
import re
import subprocess
import sys


def main():
    engine, candidate = sys.argv[1:]
    checked = subprocess.run([engine, "check", candidate], capture_output=True, timeout=4)
    if checked.returncode:
        return {"outcome": "invalid"}
    result = subprocess.run([engine, "run", candidate], capture_output=True, timeout=4)
    diagnostic = result.stderr.decode("utf-8", errors="replace")
    if result.returncode and re.search(r"Invalid floating-point operator or division by zero", diagnostic):
        return {"outcome": "reproduced", "signature": "aether-float-division"}
    return {"outcome": "absent"}


if __name__ == "__main__":
    try:
        print(json.dumps(main()))
    except (OSError, subprocess.TimeoutExpired) as error:
        print(str(error), file=sys.stderr)
        print(json.dumps({"outcome": "inconclusive"}))
