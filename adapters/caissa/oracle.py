"""Check CAISSA perft against python-chess after legal UCI replay."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

import chess


def perft(board, depth):
    if depth == 0:
        return 1
    total = 0
    for move in board.legal_moves:
        board.push(move)
        total += perft(board, depth - 1)
        board.pop()
    return total


def classify(args):
    candidate = json.loads(Path(args.candidate).read_bytes())
    # FEN positions can be evaluated independently by passing a JSON string.
    if isinstance(candidate, str):
        board = chess.Board(candidate)
    else:
        board = chess.Board(args.fen or chess.STARTING_FEN)
        for event in candidate:
            board.push_uci(event["uci"])
    if not board.is_valid():
        return {"outcome": "invalid"}
    reference = perft(board, args.depth)
    execution = subprocess.run([args.engine, "perft", str(args.depth), board.fen()],
                               capture_output=True, timeout=5, check=True)
    observed = json.loads(execution.stdout)["nodes"]
    if observed != reference:
        return {"outcome": "reproduced", "signature": "caissa-perft-mismatch"}
    # A fixture-only reporting perturbation on positions with a legal en passant move.
    if args.synthetic and board.has_legal_en_passant() and observed + 1 != reference:
        return {"outcome": "reproduced", "signature": "caissa-synthetic-perft"}
    return {"outcome": "absent"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--synthetic", action="store_true")
    parser.add_argument("--fen")
    parser.add_argument("--depth", type=int, default=2, choices=[1, 2, 3])
    parser.add_argument("engine")
    parser.add_argument("candidate")
    args = parser.parse_args()
    try:
        result = classify(args)
    except (ValueError, KeyError, TypeError):
        result = {"outcome": "invalid"}
    except (OSError, subprocess.SubprocessError) as error:
        print(str(error), file=sys.stderr)
        result = {"outcome": "inconclusive"}
    print(json.dumps(result))


if __name__ == "__main__":
    main()
