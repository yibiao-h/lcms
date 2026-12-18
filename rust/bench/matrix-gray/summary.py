"""Verify one complete CSV run and report medians in ns/pixel."""
import csv
import math
import statistics
import sys
from pathlib import Path


def results(filename):
    data = {}
    with Path(filename).open(newline="", encoding="utf-8") as stream:
        reader = csv.DictReader(stream)
        comparison = "mox_ns" in reader.fieldnames
        for row in reader:
            name = row["case"]
            block = data.setdefault(name, [])
            assert int(row["round"]) == len(block) + 1, name
            assert int(row["attempts"]) >= 1
            block.append(row)
    assert len(data) == (9 if comparison else 14)
    for name, rows in data.items():
        assert len(rows) == 12, name
        other, = {r["other"] for r in rows}
        assert other in ("direct", "released")
        keys = ["mox_ns" if comparison else "c_ns", "previous_ns", "new_ns", "other_ns"]
        samples = [[float(r[k]) for r in rows] for k in keys]
        assert all(math.isfinite(x) and x > 0 for col in samples for x in col)
        control, previous, new, extra = map(statistics.median, samples)
        direct = other == "direct"
        candidate = extra if direct else new
        before, after = (samples[2], samples[3]) if direct else (samples[1], samples[2])
        paired = statistics.median(x / y for x, y in zip(before, after))
        relative = [x / y for x, y in zip(samples[0], after)]
        deciles = statistics.quantiles(relative, n=10, method="inclusive")
        accuracy = ["default_mae", "default_max", "direct_mae", "direct_max"]
        if comparison:
            accuracy += ["mox_mae", "mox_max"]
        values, = {tuple(row[k] for k in accuracy) for row in rows}
        for i in range(0, len(values), 2):
            if (i == 2 and not direct) or (i == 0 and not (comparison or direct)):
                assert values[i:i + 2] == ("", "")
            else:
                assert 0 <= float(values[i]) <= int(values[i + 1])
        if direct:
            assert float(values[2]) < min(float(values[0]), 0.05)
            assert int(values[3]) <= 1
        yield dict(name=name, control=control, previous=previous, new=new,
                   other=other, extra=extra, candidate=candidate,
                   speed=new / extra if direct else previous / new,
                   paired=paired, relative=control / candidate, error=values,
                   low=deciles[0], high=deciles[-1], wins=sum(x > 1 for x in relative),
                   retries=sum(int(r["attempts"]) - 1 for r in rows))


def fresh_plans(filename):
    data = {}
    with Path(filename).open(newline="", encoding="utf-8") as stream:
        for row in csv.DictReader(stream):
            key = (row["case"], int(row["pixels"]), int(row["batch"]))
            block = data.setdefault(key, [])
            assert int(row["round"]) == len(block)
            assert int(row["previous_ns"]) > 0 and int(row["new_ns"]) > 0
            block.append(row)
    assert len(data) == 14
    for (case, pixels, batch), rows in data.items():
        assert len(rows) == 18
        previous, new = (statistics.median(int(row[k]) for row in rows[2:]) / pixels
                         for k in ("previous_ns", "new_ns"))
        yield case, pixels, batch, previous, new, previous / new


def summarize(filename):
    with Path(filename).open(encoding="utf-8") as stream:
        if "pixels" in next(csv.reader(stream)):
            print("case                    pixels    batch   prev    new    speed")
            for case, pixels, batch, previous, new, speed in fresh_plans(filename):
                print(f"{case:20} {pixels:9} {batch:8} {previous:6.3f} {new:6.3f} {speed:6.2f}x")
            return
    rows = list(results(filename))
    comparison = len(rows) == 9
    heading = "mox" if comparison else "C"
    errors = "default MAE/max   direct MAE/max"
    if comparison:
        errors += "   mox MAE/max"
    print(f"case                 {heading:>7}    prev     new     other   other  speed   paired  "
          f"{heading}/x       P10-P90    wins   {errors}")
    for r in rows:
        print(f"{r['name']:20} {r['control']:7.3f} {r['previous']:7.3f} "
              f"{r['new']:7.3f} {r['other']:>9} {r['extra']:7.3f} {r['speed']:6.2f}x "
              f"{r['paired']:6.2f}x {r['relative']:6.2f}x {r['low']:5.2f}-{r['high']:5.2f}x "
              f"{r['wins']:2}/12", " ".join(r["error"]).strip())
    rejected = sum(r["retries"] for r in rows)
    print(f"{len(rows) * 12} accepted rounds, {rejected} retries")


if __name__ == "__main__":
    summarize(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).with_name("apple-m6.csv"))
