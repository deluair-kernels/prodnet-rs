"""Compare a fixed-horizon Bonacich iteration using the same ordered CSR rows."""
import gzip
import hashlib
import json
import platform
import statistics
import subprocess
import sys
import time
from pathlib import Path

import numpy as np
import scipy
from scipy.sparse import csr_matrix

source = "https://snap.stanford.edu/data/web-NotreDame.txt.gz"
digest = "d4f4916db2b45060d4dde21fca2d6d757f245f4397528f72230eff3bb57e499e"
path = Path("target/graph.gz")
if not path.exists():
    subprocess.run(["curl", "-fsSL", "--max-time", "90", source, "-o", path], check=True)
raw = path.read_bytes()
if hashlib.sha256(raw).hexdigest() != digest:
    path.unlink()
    raise ValueError("SNAP archive checksum mismatch")
pairs = np.fromstring(gzip.decompress(raw).split(b"\n", 4)[4].decode(), sep=" ",
                      dtype=np.int32).reshape(-1, 2)
n, m = int(pairs.max()) + 1, len(pairs)
assert (n, m) == (325729, 1497134)
matrix = csr_matrix((np.ones(m), pairs.T), shape=(n, n))
assert matrix.nnz == m
base = np.diff(matrix.indptr).astype(float)
scale = 0.85 / np.maximum(base, 1.0)
data = np.concatenate(([n, m], matrix.indptr, matrix.indices)).astype("<u4").tobytes()
runs = {}
output = {}
for name, binary in [("rust", "target/release/kernel"), ("clang", "target/reference")]:
    run = subprocess.run([binary], input=data, capture_output=True, check=True)
    runs[name] = list(map(int, run.stderr.splitlines()))[1:]
    output[name] = run.stdout

runs["scipy"] = []
for _ in range(10):
    x = base.copy()
    start = time.perf_counter_ns()
    for _ in range(16):
        x = base + scale * (matrix @ x)
    runs["scipy"].append(time.perf_counter_ns() - start)
runs["scipy"].pop(0)
output["scipy"] = x.astype("<f8").tobytes()
# Pure Python CSR reference, also preallocate both iteration buffers.
rows = matrix.indptr.tolist()
cols = matrix.indices.tolist()
degree = base.tolist()
damping = scale.tolist()
y = degree.copy()
runs["python"] = []
def python_reference(rows, cols, degree, damping, y):
    for _ in range(10):
        z = degree.copy()
        start = time.perf_counter_ns()
        for _ in range(16):
            for i in range(n):
                total = 0.0
                for k in range(rows[i], rows[i + 1]):
                    total += z[cols[k]]
                y[i] = degree[i] + damping[i] * total
            z, y = y, z
        runs["python"].append(time.perf_counter_ns() - start)
    return z


z = python_reference(rows, cols, degree, damping, y)
runs["python"].pop(0)
output["python"] = np.asarray(z, dtype="<f8").tobytes()
for key, buf in output.items():
    assert len(runs[key]) == 9 and min(runs[key]) > 0
    np.testing.assert_array_equal(np.frombuffer(buf, "<f8"), x)
    assert buf == output["rust"]
assert np.isfinite(x).all()
medians = {k: statistics.median(v) for k, v in runs.items()}


def version(command):
    return subprocess.check_output([command, "--version"], text=True).splitlines()[0]


results = {
    "dataset": source, "archive_sha256": digest, "nodes": n, "edges": m,
    "kernel": "16 Bonacich steps, alpha=0.85, row-normalized, degree forcing",
    "host": platform.platform(), "arch": platform.machine(),
    "cpu": subprocess.check_output(["sysctl", "-n", "machdep.cpu.brand_string"],
                                   text=True).strip() if sys.platform == "darwin"
           else platform.processor() or platform.machine(),
    "rustc": version("rustc"), "clang": version("clang"),
    "clang_flags": "-std=c11 -O3 -ffp-contract=off",
    "python": platform.python_version(), "numpy": np.__version__, "scipy": scipy.__version__,
    "warmups": 1, "samples_ns": runs, "median_ns": medians,
    "speedup_vs": {k: v / medians["rust"] for k, v in medians.items() if k != "rust"},
    "checksum_sha256_f64le": {k: hashlib.sha256(v).hexdigest() for k, v in output.items()},
}
print(medians, results["speedup_vs"])
Path("benchmarks/results.json").write_text(json.dumps(results, indent=2) + "\n")
