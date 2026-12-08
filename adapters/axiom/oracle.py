"""Replay ordered events through AXIOM, using a fixture-only conservation fault."""
import json
from pathlib import Path
import subprocess
import sys


def command(event):
    action = event["action"]
    if action == "inject":
        return action
    order = event["order_id"]
    if type(order) is not int or not 1 <= order < 2**64:
        raise ValueError("invalid order identifier")
    if action == "cancel":
        return f"{action} {order}"
    if action not in {"limit", "market"}:
        raise ValueError("unknown action")
    side, price, quantity = event["side"], event.get("price", 0), event["quantity"]
    if side not in {"buy", "sell"} or type(price) is not int or not 0 <= price < 2**63:
        raise ValueError("invalid side or price")
    if type(quantity) is not int or not 1 <= quantity < 2**64:
        raise ValueError("invalid quantity")
    return f"{action} {order} {side} {price} {quantity}"


def main():
    runner, candidate = sys.argv[1:]
    events = json.loads(Path(candidate).read_bytes())
    replay = subprocess.run([runner], input="\n".join(map(command, events)), text=True, capture_output=True, timeout=4)
    if replay.returncode == 7:
        return {"outcome": "reproduced", "signature": "axiom-synthetic-conservation"}
    return {"outcome": {0: "absent", 2: "invalid"}.get(replay.returncode, "execution_error")}


if __name__ == "__main__":
    try:
        print(json.dumps(main()))
    except (KeyError, TypeError, ValueError):
        print(json.dumps({"outcome": "invalid"}))
    except (OSError, subprocess.TimeoutExpired) as error:
        print(str(error), file=sys.stderr)
        print(json.dumps({"outcome": "inconclusive"}))
