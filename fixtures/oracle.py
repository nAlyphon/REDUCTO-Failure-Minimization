"""Signature oracle for the documented synthetic dependency experiment."""
import json
from pathlib import Path
import sys


def main():
    events = json.loads(Path(sys.argv[1]).read_bytes())
    ids = {event["id"] for event in events}
    if any(not ids.issuperset(event.get("requires", [])) for event in events):
        print(json.dumps({"outcome": "invalid"}))
    elif "trigger" in ids:
        print(json.dumps({"outcome": "reproduced", "signature": "synthetic-trigger"}))
    else:
        print(json.dumps({"outcome": "absent"}))


if __name__ == "__main__":
    main()
