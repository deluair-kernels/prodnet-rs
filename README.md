# prodnet-rs

Rust library and CLI for input-output propagation, nested-CES equilibrium and firm failure cascades. The [bundled 2020 accounts](data/MANIFEST.md) support a reproducible six-region, six-sector calibration.

## Run the regional model

```sh
cargo build --release --locked --bins
target/release/prodnet sam data
printf '%s\n' '{"changes":[{"kind":"producer","region":"CHN","sector":"HMF","productivity":0.99}]}' |
  target/release/prodnet sam data -
```

The first command after the build reports the benchmark economy. The second reduces productivity in CHN/HMF by 1%. Replace `-` with a JSON file path to read a scenario from disk. Output vectors follow the returned region order, then sector order within each region. Factor pairs are labor then capital. All monetary values use trillion USD at benchmark prices.

### 2020 accounts and model results

<!-- accounts -->
| Account | Trillion USD |
| --- | ---: |
| Gross output | 166.488552 |
| Intermediate uses | 84.438948 |
| Final demand | 82.049604 |
| Bilateral sales across regions | 13.792822 |

Domar weights sum to 2.029121. The largest absolute gap between baseline revenue and reported output is 8.72e-13 trillion USD.

A 1% productivity reduction in CHN/HMF gives the following simulated changes in real income. Derivatives are evaluated before the shock.

| Region | Income change (%) | Log slope | Log curvature |
| --- | ---: | ---: | ---: |
| USA | -0.005312 | 0.005324 | 0.007748 |
| CHN | -0.570897 | 0.569913 | 0.049125 |
| EUR | -0.004973 | 0.004999 | 0.010139 |
| IND | -0.015461 | 0.015491 | 0.021159 |
| EAP | -0.023308 | 0.023356 | 0.032326 |
| ROW | -0.017720 | 0.017745 | 0.022344 |
<!-- /accounts -->

The figures cover the supplied OECD ICIO derivative. Its original aggregation crosswalk and release edition could not be confirmed. Each destination's buyers and households share the same origin proportions for a given commodity. The underlying tables do not identify which buyer used which origin. Baseline labor and capital endowments equal their regional compensation totals. Net transfers equal regional final expenditure less factor income, held fixed in units of the first region's labor wage. The final region absorbs rounding drift.

Unit reference prices, productivity and markups, Cobb-Douglas production and demand, and sourcing elasticity 2 are calibration assumptions. The model reproduces benchmark revenues and validates Domar weights against an independent dense inverse solve. In the counterfactual, income changes are model outputs. The calculation holds the trade transfer fixed and allows wages and sourcing shares to adjust.

### Scenario fields

A JSON object may include a `changes` array, `hulten`, `tiers` and `essential`. Use codes from the [factor table](data/oecd_icio_2020_sam_factors_fd.csv). Within the array, multipliers compound and later assignments replace earlier settings.

| Change kind | Identify by | Set |
| --- | --- | --- |
| `producer` | `region`, `sector` | `productivity`, `markup`, or production `sigma` |
| `supply` | `region`, `factor` (`labor` or `capital`) | positive `multiplier` |
| `demand` | `region`, `sector` | nonnegative `multiplier` on a weight before renormalization |
| `trade` | `origin`, `destination`, `sector` | `tariff` as an ad valorem rate, `iceberg` multiplier ≥ 1, or `banned` boolean |
| `sourcing` | `destination`, `sector` | origin substitution `sigma` |

```sh
target/release/prodnet sam data - <<'JSON'
{
  "changes": [
    {"kind":"trade","origin":"CHN","destination":"USA","sector":"HMF","tariff":0.1},
    {"kind":"supply","region":"IND","factor":"labor","multiplier":0.98}
  ],
  "essential":["AGR","ENE"],
  "tiers":8,
  "hulten":{"region":"CHN","sector":"HMF","step":0.005}
}
JSON
```

The GE fields reflect the changes. `hulten` returns the first and second derivatives of each region's log real income with respect to log productivity at that equilibrium. Domar weights and single-failure losses always use the original transactions. The latter measure the share of gross sales lost after the specified number of updates, by default eight, with no replacement. By default all intermediates are pooled. `essential` identifies separate bottleneck products. These sector scenarios cannot identify firm-level risk.

The loader requires the three CSV filenames and headers in [data](data/). It rejects missing or nonfinite values, negative flows, duplicate or incomplete keys, zero output, inconsistent totals and non-unit initial tariff factors. It never silently imputes a missing flow.

## Models and limits

**Linear propagation.** With buyer rows and supplier columns, `A[i,j]` is intermediate spending divided by buyer output. `Network::downstream` solves `x = b + A x`, and `upstream` uses the transpose. Domar weights solve `d = f + Aᵀ d` for final shares f. `bonacich` permits scalar attenuation. The update tolerance scales with the largest absolute forcing value. A small update alone cannot certify stability near a unit root. For independent productivity shocks with standard deviations s, `volatility` reports the granular variance Σ(fᵢsᵢ)², the increment to Σ(dᵢsᵢ)² and the total standard deviation.

**Equilibrium.** Each `Basket::Ces` uses positive normalized weights and finite σ ≥ 0. Its dual cost is `(Σ aⱼ qⱼ^(1−σ))^(1/(1−σ))`, with the weighted geometric mean at σ = 1. Producer price equals markup times unit cost divided by productivity. A ban gives infinite delivered cost. A nest with σ > 1 can switch origins, while an essential embargo can shut a plant. Each representative household receives factor earnings, domestic profits, tariff rebates and its transfer. `Economy::solve` uses zero transfers. `solve_with_transfers` accepts balanced receipts.

Relative log wages use damped Newton updates with centered differences and a truncated SVD. Singular values at or below 1e-8 times the largest are discarded. The solver reports log factor excesses, the last Jacobian rank when evaluated, update count and maximum residual. A solution need not be unique. Infeasible baskets, unused factors and nonconvergence can return errors. The five-point Hulten approximation adds half the curvature times the squared log shock to the linear term. Check step sensitivity near shutdowns. Demand-weight changes also alter the welfare index. These deterministic simulations estimate no regression coefficients or sampling errors.

**Firm failures.** Downstream loss is the maximum of the worst essential product shortage and pooled nonessential purchase losses divided by total purchases. Upstream loss weights customer losses by sales shares. A permanent shock floors both losses. `Firms::with_output` includes final sales in the upstream denominator and aggregate weights. Optional replacement scales a supplier's impact by its sales divided by remaining product sales, capped at one. `Firms::esri` iterates to tolerance and aggregates each firm's larger directional loss by sales including the failed firm, using a Diem-style ESRI (DOI 10.1038/s41598-022-11522-z). `tier_losses` instead computes fixed-horizon losses for sets of simultaneous failures.

The model assumes one product per seller and no inventory or delivery delay. Two sparse orientations support O(firms + sales) work per iteration. Each converged ESRI worker uses four double buffers, six with replacement. The batched kernel uses four buffers of 16 doubles per node per worker. Budget memory accordingly. The million-index check includes isolates. No million-firm transaction census or published empirical replication is claimed.

## Other CLI operations

Whitespace input uses zero-based IDs. A basket is `factor ID`, `good FIRM TARIFF_RATE ICEBERG_MULTIPLIER BANNED` or `ces SIGMA COUNT` followed by weight/basket pairs.

```sh
printf '2 1 0 1 1 0 0.5\n' | target/release/prodnet domar
printf '2 1 false 0 1 0 1 1 true 0\n' | target/release/prodnet esri 1
printf '1 1 1 0 1 0 1 1 factor 0 good 0 0 1 false\n' | target/release/prodnet ge
```

| Command | Input order |
| --- | --- |
| `domar`, `downstream`, `upstream` | Node count, edge count, forcing vector, buyer/supplier/coefficient triples |
| `esri WORKERS` | Firm count, sale count, replacement flag, product ID per firm, supplier/buyer/value/essential records, failure IDs |
| `ge` | Firm, factor and country counts, owner/supply pairs for factors, country/productivity/markup/basket records for firms, demand basket per country |

## Local verification and performance

Run `./scripts/verify.sh` with Rust, rustfmt, Clippy, Clang, Python with NumPy and SciPy, and curl on a little-endian host. Set `PYTHON` to the Python executable and `PRODNET_GRAPH` to a local SNAP archive if needed. The script checks tracked artifacts and hosted workflows, runs release checks, validates data and model identities, and writes fresh timings to `target/verification.json`. Use `--record` to refresh [results.json](benchmarks/results.json) and the generated README tables.

**SAM** covers all 7,140 triples of the 36 region-sector nodes. Each triple fails permanently. Eight upstream and downstream updates with AGR and ENE essential produce 257,040 sector losses. The 1,296 positive links are allocated from the regional accounts. The scenarios are stress assumptions. Rust and C use the same 16-lane blocking and explicit fused multiply-add. Timing includes worker startup and scratch allocation. NumPy uses dense products and SciPy uses CSR. Both vectorize across scenarios.

**SNAP** uses the [1999 Notre Dame graph](https://snap.stanford.edu/data/web-NotreDame.html) with 325,729 pages and 1,497,134 hyperlinks. Each of 16 Bonacich steps adds 0.85 times the mean neighbor state to out-degree, with zero contribution for empty rows. The initial state is out-degree. This measures sparse traversal only.

<!-- timing -->
Recorded on 2026-12-30 on Apple M5 Max. BLAS was limited to one thread. Rscript was absent from PATH.

| Workload | Engine | Workers | Median ms | Time / Rust | Max absolute difference |
| --- | --- | ---: | ---: | ---: | ---: |
| SAM | Rust | 12 | 1.152250 | 1.000× | 0 |
| SAM | Clang -O3 | 12 | 1.259000 | 1.093× | 0 |
| SAM | Rust | 1 | 8.547375 | 7.418× | 0 |
| SAM | Clang -O3 | 1 | 9.319000 | 8.088× | 0 |
| SAM | SciPy CSR | 1 | 21.590959 | 18.738× | 0 |
| SAM | NumPy dense | 1 | 5.176375 | 4.492× | 5.55e-16 |
| SNAP | Rust | 1 | 17.333792 | 1.000× | 0 |
| SNAP | Clang -O3 | 1 | 18.007000 | 1.039× | 0 |
| SNAP | SciPy CSR | 1 | 18.492959 | 1.067× | 0 |
| SNAP | Python loop | 1 | 668.167625 | 38.547× | 0 |
<!-- /timing -->

Each engine performs one warmup and nine timed runs in process. Loading, matrix construction, CLI startup and output serialization are excluded. The timing ratio compares each median to the first Rust row for that workload. Values above one favor Rust. Native vectors must agree byte for byte. Every engine must be within 1e-10 of Rust at every output. The JSON includes all samples, versions, input hashes and little-endian float64 output hashes.

The parallel result includes a worker-count advantage over single-threaded libraries. Dense NumPy and SciPy traversal can fall well within a factor of ten of Rust. Small native timing differences vary between runs. GE solver speed, MATLAB, Julia and Stata were not benchmarked.

MIT licensed code.
