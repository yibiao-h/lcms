"""Report ratios of median times and within-round variability separately."""
import sys
from csv import DictReader
from statistics import median, quantiles

with open(sys.argv[1], newline="") as source:
    data = list(DictReader(source))

print("| Transform | C 2.20 | Rust 0.1.2 | This PR | vs Rust | vs C | Paired vs C, P10–P90 |")
print("|---|---:|---:|---:|---:|---:|---:|")
for case in dict.fromkeys(row["case"] for row in data):
    rows = [row for row in data if row["case"] == case]
    assert sorted(int(row["round"]) for row in rows) == list(range(1, 13))
    c, stock, optimized = (
        median(float(row[name + "_ns_per_pixel"]) for row in rows)
        for name in ["c", "stock", "patched"]
    )
    paired = [float(row["c_ns_per_pixel"]) / float(row["patched_ns_per_pixel"]) for row in rows]
    deciles = quantiles(paired, n=10, method="inclusive")
    print(
        f"| {case.replace('-', ' → ')} | {c:.2f} | {stock:.2f} | {optimized:.2f} | "
        f"{stock/optimized:.2f}× | {c/optimized:.2f}× | {deciles[0]:.2f}–{deciles[-1]:.2f}× |"
    )
