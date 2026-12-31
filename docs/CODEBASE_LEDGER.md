# Codebase ledger

## VERIFIED locally on 2026-12-30

| Area | Contract and evidence |
| --- | --- |
| [SAM input](../crates/prodnet-core/src/sam.rs) | [Manifest](../data/MANIFEST.md) hashes match all three staged files byte for byte. The loader checks producer costs, origin sales and destination absorption. Manual checks rejected a blank value, NaN, duplicate flow, deleted key and unbalanced flow. |
| [Linear network](../crates/prodnet-core/src/lib.rs) | CSR buyer rows, supplier columns. Transpose counts and scatters directly. The update threshold scales with the forcing norm. A one-node coefficient of 2 with forcing 1e-13 now reports divergence. NumPy independently solves for all 36 Domar weights and compares with gross output divided by world final expenditure. |
| [Equilibrium](../crates/prodnet-core/src/ge.rs) | Log cost and conditional shares on a preorder tape. Fixed net transfers preserve regional imbalances. The inner solve checks prices, expenditure, income and rents. A one-factor endowment of 1e-16 clears. Central log-wage differences and truncated SVD replace elimination. Two disconnected markets with one isolated numeraire and an equal-share factor pair with supplies 1 and 2 give rank one and relative wage 2. Forward differences had falsely identified a second direction. |
| Shock validation | A combined productivity, markup, substitution, tariff, ban, endowment and demand perturbation cleared below 1e-11. For CHN/HMF the income-weighted five-point slope agrees with the baseline Domar weight within 1e-10. The [measurement record](../benchmarks/results.json) contains the regional curvatures, calibration gaps and full nonlinear productivity counterfactual. |
| [Firm risk](../crates/prodnet-core/src/firms.rs) | Precomputed essential groups and pooled nonessential links. Sparse customer shares use intermediate sales by default or gross output with final sales. Converged ESRI has optional replacement. Fixed tiers use separate shock lanes, with no replacement. The empirical SAM comparison covers every triple of distinct nodes and compares every node loss with independent SciPy and NumPy propagation. |
| [CLI](../crates/prodnet-cli/src/main.rs) | Executed the README whitespace and JSON examples, file and stdin scenarios, and unshocked CSV calibration. Region-major output follows first appearance of labels in the factor table. |
| [Local verification](../scripts/verify.sh) | Locked native release, rustfmt, strict Clippy, nine integration tests, tracked artifact and hosted workflow guards. [Benchmark driver](../benchmarks/check.py) verifies manifest entries, baseline identities, all engine vectors, medians, ratios and generated README tables. Native C and Rust vectors were byte-identical on the SAM and SNAP runs. |

## Interpretation and open limits, 2026-12-30

- COULD NOT CONFIRM the upstream OECD edition or the regional and sector crosswalk. Proportional allocation by destination and commodity, substitution elasticities and essential product codes are model choices.
- A fully connected sector network can exhaust the iteration budget for permanent failures. The SAM command reports finite-tier losses. The separate ESRI command returns an error on nonconvergence. The million-node check exercises sparse indexing with isolates. SNAP measures hyperlink traversal only.
- The recorded host lacked Rscript. Timings cover cascade and Bonacich kernels. GE speed and external suite replication remain unverified. Parallel gains depend on worker count. Dense NumPy and SciPy graph traversal were less than 10 times Rust's time.
