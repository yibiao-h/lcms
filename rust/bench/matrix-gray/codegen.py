"""Inspect rustc 1.100.1 x86_64-pc-windows-msvc release assembly."""
from collections import Counter
from pathlib import Path
import re
import sys


def kernels(text, module, before):
    key = "4lcms5xform" + module
    for line in text.splitlines():
        if key not in line or not line.endswith(":"):
            continue
        if before:
            if "6kernel" not in line or "V3Token" not in line:
                continue
        elif "18___attune_kernel_v3K" not in line:
            continue
        section = text.split("\n" + line + "\n", 1)[1]
        yield section.split("\n\t.section", 1)[0].split("\n\t.def", 1)[0]


def inspect(path, before):
    text = Path(path).read_text(encoding="utf-8")
    for kind, module, count in [("RGB8", "6matrix", 8), ("RGB16", "8matrix16", 4)]:
        selected = list(kernels(text, module, before))
        if len(selected) != count:
            raise ValueError(f"expected {count} {kind} v3 kernels, found {len(selected)}")
        calls = 0
        ops = Counter()
        for body in selected:
            calls += sum("callq" in line and "___simd_inner" in line
                         for line in body.splitlines())
            ops.update(re.findall(r"(?m)^\s*(v\w+)\s", body))
        names = (["vpaddd", "vpsrad", "vpackusdw"] if kind == "RGB8" else
                 ["vmulpd", "vaddpd", "vfmadd132pd", "vfmadd213pd", "vfmadd231pd"])
        print("before" if before else "after", kind, count, "kernels,",
              calls, "static helper call sites,", {op: ops[op] for op in names if ops[op]})


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: python3 codegen.py before.s after.s")
    inspect(sys.argv[1], True)
    inspect(sys.argv[2], False)
