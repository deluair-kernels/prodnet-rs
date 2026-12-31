# Codebase ledger

## Verified locally, 2026-12-30

| Component | Contract and evidence |
| --- | --- |
| `crates/prodnet-core/src/lib.rs` | Buyer rows, supplier columns. CSR iteration uses caller buffers. Analytic inverse, transpose duality, variance and divergence checks pass. |
| `crates/prodnet-core/src/ge.rs` | Preorder cost and share tape, profit and tariff rebates, log wage solve. Tests cover cyclic Cobb-Douglas continuity, two-country market clearing, directional derivatives, embargo substitution and plant shutdown. |
| `crates/prodnet-core/src/firms.rs` | Two CSR orientations. Essential classification is consistent within each buyer/product. Tests cover multi-tier propagation, replacement, partial pooling, seed order and one million indexed firms with isolates. |
| `crates/prodnet-cli/src/main.rs` | Whitespace parser. Ran the README Domar, ESRI and GE commands against the release binary. |
| `crates/prodnet-cli/src/bin/kernel.rs`, `benchmarks/` | Fixed-horizon equal-link traversal. Applying the row scale after summation removes rounding differences across implementations. The four little-endian output vectors matched exactly. |

`scripts/verify.sh` exited 0 with nine release integration tests, formatting and Clippy checks, no hosted workflows and nine post-warmup measurements per implementation. [Raw samples and checksums](../benchmarks/results.json) are the timing record.

## Limits on interpretation

The [SNAP graph](https://snap.stanford.edu/data/web-NotreDame.html) is a traversal workload. No firm microdata or calibrated country tables are bundled. ESRI aggregation follows [Diem et al.](https://www.nature.com/articles/s41598-022-11522-z.pdf). The replacement rule is an explicit model option. Replication of published empirical estimates and cross-language GE or ESRI timing remain unverified.
