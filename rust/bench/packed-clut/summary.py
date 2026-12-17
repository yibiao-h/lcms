from csv import DictReader
from statistics import median
import sys
data = list(DictReader(open(sys.argv[1])))
print('| Transform | C 2.20 | Rust 0.1.2 | This PR | vs Rust | vs C |')
print('|---|---:|---:|---:|---:|---:|')
for case in dict.fromkeys(row['case'] for row in data):
    rows = [row for row in data if row['case'] == case]
    assert sorted(int(row['round']) for row in rows) == list(range(1, 13))
    c, stock, optimized = (median(float(row[name + '_ns_per_pixel']) for row in rows) for name in ['c', 'stock', 'patched'])
    print(f"| {case.replace('-', ' → ')} | {c:.2f} | {stock:.2f} | {optimized:.2f} | {stock/optimized:.2f}× | {c/optimized:.2f}× |")
