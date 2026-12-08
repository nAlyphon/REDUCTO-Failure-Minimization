"""Straight-line reference for deterministic, unconstrained subsequence ddmin."""
from itertools import combinations


def ddmin(items, fails):
    assert fails(items)
    n = 2
    while items:
        n = min(len(items), n)
        bounds = [(i * len(items) // n, (i + 1) * len(items) // n) for i in range(n)]
        subset = next((items[a:b] for a, b in bounds if b - a < len(items) and fails(items[a:b])), None)
        if subset is not None:
            items, n = subset, 2
            continue
        complement = next((items[:a] + items[b:] for a, b in bounds if fails(items[:a] + items[b:])), None)
        if complement is not None:
            items, n = complement, max(2, n - 1)
        elif n < len(items):
            n *= 2
        else:
            break
    return items


def exhaustive(items, fails):
    for count in range(len(items) + 1):
        for subset in combinations(items, count):
            if fails(list(subset)):
                return list(subset)
    raise ValueError("no reproducer")


if __name__ == "__main__":
    nonmonotone = lambda candidate: candidate in [list("ABCD"), list("AB"), list("C")]
    assert ddmin(list("ABCD"), nonmonotone) == list("AB")
    assert exhaustive(list("ABCD"), nonmonotone) == list("C")
    print("Python reference checks passed")
