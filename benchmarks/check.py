"""Same-host propagation timings and independent SAM accounting."""

import argparse
import csv
import datetime
import gzip
import hashlib
import itertools
import json
import math
import os
import platform
import shutil
import statistics
import subprocess
import sys
import time
from decimal import Decimal
from functools import reduce
from operator import add
from pathlib import Path

import numpy as np
import scipy
from scipy.sparse import csr_matrix

MANIFEST = Path("data/MANIFEST.md").read_text()
SOURCE = "https://snap.stanford.edu/data/web-NotreDame.txt.gz"
CHECKSUMS = {}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def table(name):
    path = Path(f"data/oecd_icio_2020_sam_{name}.csv")
    digest = sha(path.read_bytes())
    with path.open(newline="") as stream:
        header, *rows = csv.reader(stream)
    assert f"({path.name}) | {len(rows)} | {len(header)} | `{digest}`" in MANIFEST
    CHECKSUMS[path.name] = digest
    return rows


def measure(function, prepare=None):
    samples = []
    for _ in range(10):
        if prepare is not None:
            prepare()
        start = time.perf_counter_ns()
        result = function()
        samples.append(time.perf_counter_ns() - start)
    return samples[1:], np.ascontiguousarray(result, dtype="<f8").tobytes()


def native(command, data):
    run = subprocess.run(command, check=False, input=data, capture_output=True)
    if run.returncode:
        raise RuntimeError((command, run.stderr.decode()))
    return list(map(int, run.stderr.splitlines()))[1:], run.stdout


def report(description, engines):
    rust = np.frombuffer(engines["rust"][1], "<f8")
    median = statistics.median(engines["rust"][0])
    results = {}
    for name, (samples, data) in engines.items():
        vector = np.frombuffer(data, "<f8")
        assert len(samples) == 9 and min(samples) > 0
        assert vector.shape == rust.shape and np.isfinite(vector).all()
        diff = float(np.max(np.abs(vector - rust)))
        assert diff <= 1e-10, (name, diff)
        if name.startswith(("clang", "rust")):
            assert data == engines["rust"][1], f"native vector mismatch {name}"
        ns = statistics.median(samples)
        results[name] = {
            "samples_ns": samples,
            "median_ms": ns / 1e6,
            "time_over_rust": ns / median,
            "sha256_f64le": sha(data),
            "max_abs_diff": diff,
            "sum": math.fsum(vector),
        }
        print(description["kernel"], name, ns / 1e6, ns / median, diff, flush=True)
    return {**description, "values": len(rust), "engines": results}


def u32(x):
    return np.asarray(x, dtype="<u4").tobytes()


def csr_bytes(matrix):
    return (
        u32(matrix.indptr) + u32(matrix.indices) + matrix.data.astype("<f8").tobytes()
    )


def sam():
    factors = table("factors_fd")
    uses = table("intermediate")
    bilateral = table("bilateral")
    nodes = [(r, s) for r, s, *_ in factors]
    regions = list(dict.fromkeys(r for r, _ in nodes))
    sectors = list(dict.fromkeys(k for _, k in nodes))
    n = len(nodes)
    assert nodes == list(itertools.product(regions, sectors))
    gross = np.array([float(row[5]) for row in factors])
    final = sum(Decimal(row[4]) for row in factors)
    output = sum(Decimal(row[5]) for row in factors)
    intermediate = sum(Decimal(row[3]) for row in uses)
    imports = sum(Decimal(v) for o, d, _, v, _ in bilateral if o != d)
    use = {(r, k, j): float(v) for r, k, j, v in uses}
    flows = {(o, d, k): float(v) for o, d, k, v, _ in bilateral}
    sales = np.empty((n, n))
    final_sales = np.zeros(n)
    for supplier, (o, k) in enumerate(nodes):
        for i, (d, j) in enumerate(nodes):
            share = flows[o, d, k] / reduce(add, (flows[a, d, k] for a in regions))
            sales[i, supplier] = use[d, k, j] * share
            if j == k:
                final_sales[supplier] += float(factors[i][4]) * share
    domar = np.linalg.solve(
        np.eye(n) - (sales / gross[:, None]).T, final_sales / float(final)
    )
    baseline = json.loads(
        subprocess.check_output(["target/release/prodnet", "sam", "data"])
    )
    eq = baseline["equilibrium"]
    assert baseline["regions"] == regions and baseline["sectors"] == sectors
    for actual, expected in [
        (eq["revenue"], gross),
        (eq["wages"], 1.0),
        (eq["prices"], 1.0),
        (domar, gross / float(final)),
        (baseline["domar"], domar),
        (baseline["final_shares"], final_sales / float(final)),
    ]:
        np.testing.assert_allclose(actual, expected, atol=1e-10, rtol=0)
    assert eq["residual"] <= 1e-11
    accounting = {
        "gross_usd_tn": str(output),
        "intermediate_usd_tn": str(intermediate),
        "final_usd_tn": str(final),
        "cross_region_usd_tn": str(imports),
        "domar_sum": float(domar.sum()),
        "domar": {f"{r}/{s}": w for (r, s), w in zip(nodes, domar)},
        "max_revenue_error": float(np.max(abs(gross - eq["revenue"]))),
        "ge_residual": eq["residual"],
    }

    def solve(scenario):
        return json.loads(
            subprocess.check_output(
                ["target/release/prodnet", "sam", "data", "-"],
                input=json.dumps(scenario).encode(),
            )
        )

    target = {"region": "CHN", "sector": "HMF"}
    slopes, curvature = np.asarray(
        solve({"hulten": {**target, "step": 0.005}})["hulten"]
    ).T
    index = nodes.index(("CHN", "HMF"))
    weighted = np.average(slopes, weights=eq["income"])
    assert abs(weighted - domar[index]) <= 1e-10, (weighted, domar[index])
    shock = {"changes": [{"kind": "producer", **target, "productivity": 0.99}]}
    counterfactual = solve(shock)["equilibrium"]
    assert counterfactual["residual"] <= 1e-11
    pct = 100 * (np.array(counterfactual["real_income"]) / eq["real_income"] - 1)
    accounting["simulation"] = {
        "scenario": shock,
        "real_income_pct": dict(zip(regions, pct)),
        "ge_residual": counterfactual["residual"],
        "hulten_step": 0.005,
        "log_income_slopes": dict(zip(regions, slopes)),
        "log_income_curvature": dict(zip(regions, curvature)),
        "weighted_slope_domar_gap": abs(weighted - domar[index]),
    }
    # Three rows per buyer: two essential products and one nonessential pool.
    groups = np.zeros((n, 3, n))
    for i, row in enumerate(sales):
        total = reduce(add, row.reshape(len(regions), len(sectors)).T.flat)
        for j, (_, k) in enumerate(nodes):
            group = {"AGR": 0, "ENE": 1}.get(k, 2)
            denom = (
                sum(row[h] for h, (_, sector) in enumerate(nodes) if sector == k)
                if group < 2
                else total
            )
            groups[i, group, j] = row[j] / denom
    # Preserve the Rust product-major summation order for native FMA parity.
    columns = np.arange(n).reshape(len(regions), len(sectors)).T.ravel()
    inputs = csr_matrix(groups.reshape(-1, n)[:, columns])
    inputs.indices[:] = columns[inputs.indices]
    inputs.has_sorted_indices = False
    customers = csr_matrix(sales.T / gross[:, None])
    scenarios = np.array(list(itertools.combinations(range(n), 3)))
    count, tiers, workers = len(scenarios), 8, min(12, os.cpu_count() or 1)
    data = u32([n, count, tiers, workers]) + u32(scenarios)
    matrices = u32(np.arange(n + 1) * 3) + csr_bytes(inputs) + csr_bytes(customers)
    engines = {
        "rust": native(["target/release/kernel", "sam"], data),
        "clang": native(["target/stress"], data + matrices),
    }
    serial = u32([n, count, tiers, 1]) + u32(scenarios)
    engines["rust_single"] = native(["target/release/kernel", "sam"], serial)
    engines["clang_single"] = native(["target/stress"], serial + matrices)
    failures = np.zeros((n, count))
    failures[scenarios.T, np.arange(count)] = 1.0

    def cascade(a, b):
        d = u = failures
        for _ in range(tiers):
            d = (a @ d).reshape(n, 3, count).max(axis=1)
            u = b @ u
            for x in (d, u):
                np.maximum(x, failures, out=x)
                np.minimum(x, 1.0, out=x)
        return np.maximum(d, u).T.copy()

    engines["scipy"] = measure(lambda: cascade(inputs, customers))
    dense = inputs.toarray(), customers.toarray()
    engines["numpy"] = measure(lambda: cascade(*dense))
    return accounting, report(
        {
            "kernel": "SAM",
            "nodes": n,
            "links": int(np.count_nonzero(sales)),
            "scenarios": count,
            "failed_per_scenario": 3,
            "essential": ["AGR", "ENE"],
            "tiers": tiers,
            "native_workers": workers,
            "workload_sha256": sha(data + matrices),
        },
        engines,
    )


def graph():
    path = Path(os.environ.get("PRODNET_GRAPH", "target/graph.gz"))
    if not path.exists():
        raw = subprocess.check_output(["curl", "-fsSL", "--max-time", "90", SOURCE])
        assert sha(raw) in MANIFEST
        path.write_bytes(raw)
    raw = path.read_bytes()
    assert sha(raw) in MANIFEST
    CHECKSUMS[SOURCE] = sha(raw)
    pairs = np.fromstring(
        gzip.decompress(raw).split(b"\n", 4)[4].decode(), sep=" ", dtype=np.int32
    ).reshape(-1, 2)
    n, m = int(pairs.max()) + 1, len(pairs)
    matrix = csr_matrix((np.ones(m), pairs.T), shape=(n, n))
    assert (n, m, matrix.nnz) == (325729, 1497134, 1497134)
    base = np.diff(matrix.indptr).astype(float)
    scale = 0.85 / np.maximum(base, 1.0)
    data = u32([n, m]) + u32(matrix.indptr) + u32(matrix.indices)
    engines = {
        "rust": native(["target/release/kernel"], data),
        "clang": native(["target/reference"], data),
    }

    def sparse():
        x = base
        for _ in range(16):
            x = base + scale * (matrix @ x)
        return x

    engines["scipy"] = measure(sparse)
    rows = matrix.indptr.tolist()
    cols = matrix.indices.tolist()
    degree = base.tolist()
    damping = scale.tolist()
    first, second = degree.copy(), degree.copy()

    def scalar():
        x, y = first, second
        for _ in range(16):
            for i in range(n):
                total = 0.0
                for k in range(rows[i], rows[i + 1]):
                    total += x[cols[k]]
                y[i] = degree[i] + damping[i] * total
            x, y = y, x
        return x

    def reset():
        first[:] = degree

    engines["python"] = measure(scalar, reset)
    return report(
        {
            "kernel": "SNAP",
            "nodes": n,
            "edges": m,
            "steps": 16,
            "alpha": 0.85,
            "native_workers": 1,
            "workload_sha256": sha(data),
        },
        engines,
    )


def command(*args):
    return subprocess.check_output(args, text=True).strip().splitlines()[0]


def readme_tables(results):
    a = results["accounting"]
    accounts = ["| Account | Trillion USD |", "| --- | ---: |"]
    for label, key in [
        ("Gross output", "gross"),
        ("Intermediate uses", "intermediate"),
        ("Final demand", "final"),
        ("Bilateral sales across regions", "cross_region"),
    ]:
        amount = Decimal(a[key + "_usd_tn"])
        accounts.append(f"| {label} | {amount:.6f} |")
    accounts += [
        "",
        f"Domar weights sum to {a['domar_sum']:.6f}. The largest absolute gap between baseline revenue and reported output is {a['max_revenue_error']:.2e} trillion USD.",
        "",
        "A 1% productivity reduction in CHN/HMF gives the following simulated changes in real income. Derivatives are evaluated before the shock.",
        "",
        "| Region | Income change (%) | Log slope | Log curvature |",
        "| --- | ---: | ---: | ---: |",
    ]
    sim = a["simulation"]
    for region, change in sim["real_income_pct"].items():
        accounts.append(
            f"| {region} | {change:.6f} | {sim['log_income_slopes'][region]:.6f} | {sim['log_income_curvature'][region]:.6f} |"
        )
    timing = [
        f"Recorded on {results['measured_at'][:10]} on {results['cpu']}. BLAS was limited to one thread."
    ]
    if results["Rscript"] is None:
        timing[0] += " Rscript was absent from PATH."
    timing += [
        "",
        "| Workload | Engine | Workers | Median ms | Time / Rust | Max absolute difference |",
        "| --- | --- | ---: | ---: | ---: | ---: |",
    ]
    labels = {
        "rust": "Rust",
        "clang": "Clang -O3",
        "scipy": "SciPy CSR",
        "numpy": "NumPy dense",
        "python": "Python loop",
    }
    for workload in results["workloads"]:
        rows = workload["engines"]
        ref = statistics.median(rows["rust"]["samples_ns"])
        for key, row in rows.items():
            engine = labels[key.removesuffix("_single")]
            workers = workload["native_workers"] if key in ("rust", "clang") else 1
            assert len(row["samples_ns"]) == 9
            ns = statistics.median(row["samples_ns"])
            assert row["median_ms"] == ns / 1e6 and row["time_over_rust"] == ns / ref
            diff = row["max_abs_diff"]
            assert 0 <= diff <= 1e-10
            timing.append(
                f"| {workload['kernel']} | {engine} | {workers} | {ns / 1e6:.6f} | {ns / ref:.3f}× | {diff:.3g} |"
            )
    return {"accounts": accounts, "timing": timing}


def sync_readme(results, record):
    path = Path("README.md")
    text = path.read_text()
    for label, lines in readme_tables(results).items():
        start = f"<!-- {label} -->"
        stop = f"<!-- /{label} -->"
        left, rest = text.split(start)
        _, right = rest.split(stop)
        text = left + start + "\n" + "\n".join(lines) + "\n" + stop + right
    if record:
        path.write_text(text)
    elif text != path.read_text():
        raise ValueError("README differs from benchmarks/results.json")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--record", action="store_true")
    args = parser.parse_args()
    if not __debug__ or sys.byteorder != "little":
        raise RuntimeError("Use standard Python on a little-endian host")
    accounting, stress = sam()
    topology = graph()
    results = {
        "measured_at": datetime.datetime.now().astimezone().isoformat(),
        "host": platform.platform(),
        "arch": platform.machine(),
        "logical_cpus": os.cpu_count(),
        "cpu": command("sysctl", "-n", "machdep.cpu.brand_string")
        if sys.platform == "darwin"
        else platform.processor() or platform.machine(),
        "rustc": command("rustc", "--version"),
        "clang": command("clang", "--version"),
        "clang_flags": os.environ["PRODNET_FLAGS"],
        "rustflags": os.environ["RUSTFLAGS"],
        "python": platform.python_version(),
        "numpy": np.__version__,
        "scipy": scipy.__version__,
        "Rscript": shutil.which("Rscript"),
        "blas_threads": 1,
        "warmups": 1,
        "timed_runs": 9,
        "input_sha256": CHECKSUMS,
        "accounting": accounting,
        "workloads": [stress, topology],
    }
    path = Path(
        "benchmarks/results.json" if args.record else "target/verification.json"
    )
    path.write_text(json.dumps(results, indent=2, allow_nan=False) + "\n")
    published = json.loads(Path("benchmarks/results.json").read_text())
    assert published["input_sha256"] == CHECKSUMS
    sync_readme(published, args.record)


if __name__ == "__main__":
    main()
