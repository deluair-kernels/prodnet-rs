# prodnet-rs

A dependency-free Rust library and CLI for tracing production shocks through sparse input-output networks, solving nested-CES equilibria and ranking firm failures by lost sales.

## Choosing a model

**Linear propagation.** Let `A[i,j]` be buyer i's spending on supplier j per unit of gross output. Downstream exposure solves `x = b + A x`. Upstream demand propagation uses the transpose. With final expenditure shares `f`, Domar weights are `d = (I − Aᵀ)⁻¹ f`. The general Bonacich iteration allows a scalar attenuation coefficient. Convergence requires a stable series. For independent productivity shocks with standard deviations `s`, aggregate variance is `Σ(dᵢ sᵢ)²`. The granular benchmark replaces d with f. The reported network increment includes the cross term.

**Nonlinear equilibrium.** Each production or demand nest has its own finite elasticity σ ≥ 0, positive weights summing to one and dual cost

```text
C = (Σ aⱼ qⱼ^(1−σ))^(1/(1−σ))      σ ≠ 1
log C = Σ aⱼ log qⱼ                  σ = 1
pᵢ = markupᵢ Cᵢ / productivityᵢ
```

Delivered prices include iceberg costs and ad valorem tariffs. A banned input has infinite delivered price. A nest with σ > 1 can substitute away from it. An essential embargo can shut a plant, represented by infinite unit cost and zero revenue. Each country receives its factor earnings, domestic profits and tariff receipts. A damped Newton solve adjusts relative log factor prices to clear markets. The first factor price is one.

Clone an `Economy` and change productivity, factor supplies, demand weights or trade links to compare equilibria. Country real income is nominal income divided by its consumption price index. `Economy::hulten` re-solves five equilibria along a log-productivity direction and returns the slope and curvature of log real income. For shock size t the second-order contribution is `t² curvature / 2`. Check sensitivity to the differentiation step, especially near shutdowns. Demand weight changes also change the welfare index.

**Firm failures.** Independent downstream and upstream iterations operate on fractional losses. Each buyer takes the maximum of its worst essential product shortage and the loss of nonessential purchases divided by total purchases. Within an essential product, losses are weighted by purchase shares of that product. Optional replacement scales supplier losses by baseline sales divided by remaining product sales, capped at one. Upstream loss is the sales-weighted mean customer loss. Permanent shocks set loss floors. Following [Diem et al., equation 4](https://www.nature.com/articles/s41598-022-11522-z.pdf), ESRI is the sales-weighted mean of the larger directional loss at each firm, including the failed firm.

## Use

Build with `cargo build --release`. For a local Rust dependency run `cargo add --path /path/to/prodnet-rs/crates/prodnet-core` in the consuming project. This two-node identity checks the orientation of the matrix.

```rust
use prodnet_core::{Control, Network};

fn main() -> prodnet_core::Result<()> {
    let a = Network::new(2, &[(1, 0, 0.5)])?;
    let d = a.domar(&[0.0, 1.0], Control::default())?;
    assert_eq!(d, [0.5, 1.0]);
    Ok(())
}
```

The CLI reads whitespace-separated tokens from stdin. IDs start at zero. Booleans are `true` or `false`.

```sh
printf '2 1 0 1 1 0 0.5\n' | target/release/prodnet domar
printf '2 1 false 0 1 0 1 1 true 0\n' | target/release/prodnet esri 1
printf '1 1 1 0 1 0 1 1 factor 0 good 0 0 1 false\n' | target/release/prodnet ge
```

| Command | Input order |
| --- | --- |
| `domar`, `downstream`, `upstream` | Node count, edge count, one forcing value per node, then buyer/supplier/coefficient triples |
| `esri WORKERS` | Firm count, sale count, replacement flag, product ID per firm, then supplier/buyer/value/essential records and one or more failure IDs |
| `ge` | Firm, factor and country counts, then owner/supply pairs for factors, country/productivity/markup/basket records for firms and a demand basket per country |

A basket is `factor ID`, `good FIRM TARIFF_RATE ICEBERG_MULTIPLIER BANNED` or `ces SIGMA COUNT` followed by COUNT weight/basket pairs. Use zero for a duty-free tariff and one for frictionless delivery. Product IDs must be below the firm count.

## Local verification and performance

Run `scripts/verify.sh` with Rust, rustfmt, Clippy, Clang, curl and uv on a little-endian host. The script fetches a checksum-pinned [Stanford SNAP web graph](https://snap.stanford.edu/data/web-NotreDame.html) on first use. It checks formatting, lints, release tests, numerical parity and absence of hosted workflows, then regenerates [benchmarks/results.json](benchmarks/results.json).

The measured kernel performs 16 equal-link Bonacich steps on 325,729 nodes and 1,497,134 edges. Initial state and forcing are out-degree. Each step adds 0.85 times the mean neighbor state to the forcing, with zero contribution from empty rows. All four final vectors matched byte for byte.

| Implementation | Median ms | Time / Rust time |
| --- | ---: | ---: |
| Rust | 16.872500 | 1.00× |
| Clang -O3 | 18.792000 | 1.11× |
| SciPy CSR | 18.729167 | 1.11× |
| Python loop | 743.605084 | 44.07× |

Apple M5 Max, one warmup and nine timed runs per implementation. Timings exclude process startup, loading, CSR construction and output. The web graph measures sparse traversal only. It supplies no economic calibration or evidence about GE or ESRI runtimes.

## Scope

The GE model assumes constant returns, fixed factor supplies and one representative household per country. Its price and budget iterations can fail for unstable networks. Factor clearing uses a dense Jacobian and requires positive demand for every factor. The solver returns errors on nonconvergence and does not establish equilibrium uniqueness. The firm model assumes one product per seller, with no inventory or delivery delays. Each failure scenario costs O(iterations × (firms + sales)) with O(firms) scratch per worker. A million-node index-space test covers isolates, not a full million-firm ranking.

MIT licensed.
