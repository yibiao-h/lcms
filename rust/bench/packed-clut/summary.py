"""Report medians and within-round variability from a complete comparison."""
import sys
from csv import DictReader
from statistics import median, quantiles


def spread(rows, base):
    paired = [float(row[base + "_ns_per_pixel"]) / float(row["patched_ns_per_pixel"]) for row in rows]
    deciles = quantiles(paired, n=10, method="inclusive")
    return f"{deciles[0]:.2f}–{deciles[-1]:.2f}×"


def transforms(data):
    for case in dict.fromkeys(row["case"] for row in data):
        rows = [row for row in data if row["case"] == case]
        assert sorted(int(row["round"]) for row in rows) == list(range(1, 13)), case
        assert all(int(row["attempts"]) >= 1 for row in rows)
        times = [
            median(float(row[name + "_ns_per_pixel"]) for row in rows)
            for name in ("c", "stock", "previous", "patched")
        ]
        assert min(times) > 0
        yield case, rows, *times


def main():
    with open(sys.argv[1], newline="") as source:
        data = list(DictReader(source))
    assert len(data) == 65 * 12
    print("| Transform | C 2.20 | Rust 0.1.2 | Previous | Current | vs C | vs Rust | vs previous | Paired vs C, P10–P90 | Paired vs previous, P10–P90 |")
    print("|---|" + "---:|" * 9)
    for case, rows, c, stock, prior, now in transforms(data):
        print(
            f"| {case.replace('-', ' → ')} | {c:.2f} | {stock:.2f} | {prior:.2f} | {now:.2f} | "
            f"{c/now:.2f}× | {stock/now:.2f}× | {prior/now:.2f}× | "
            f"{spread(rows, 'c')} | {spread(rows, 'previous')} |"
        )


if __name__ == "__main__":
    main()
