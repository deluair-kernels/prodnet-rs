# Empirical inputs

## 2020 regional social accounting matrix

VERIFIED on 2026-12-30 against the three identically named files staged in
`/tmp/sota-data/`. The files below are byte-for-byte copies, including the CSV
header. Counts exclude headers. Monetary fields ending in `_usd_tn` are in
trillions of US dollars. The gross tariff factor is dimensionless.

| File | Rows | Columns | SHA-256 |
| --- | ---: | ---: | --- |
| [oecd_icio_2020_sam_bilateral.csv](oecd_icio_2020_sam_bilateral.csv) | 216 | 5 | `cfed737c84b0fb15d48238a2fec5e2150dc99b8edbd231bad2ccc16006853e2d` |
| [oecd_icio_2020_sam_factors_fd.csv](oecd_icio_2020_sam_factors_fd.csv) | 36 | 6 | `3b5733e2811e5735516a87c51a308263439dcaac72c8cf81d107a486ce683153` |
| [oecd_icio_2020_sam_intermediate.csv](oecd_icio_2020_sam_intermediate.csv) | 216 | 4 | `421696b8fe5cc9fc7c81f57b47f43e2ccf3508db3da8b26a995edece4b013b4b` |

The supplied provenance identifies [OECD Inter-Country Input-Output tables](https://www.oecd.org/en/data/datasets/inter-country-input-output-tables.html)
and reference year 2020. COULD NOT CONFIRM the edition, aggregation crosswalk,
balancing procedure or labor/capital split from the staged files. Treat these
as a supplied derivative. The six region and six sector codes are preserved
literally. Buyer-specific bilateral purchases are inferred by proportional
allocation. No firm transactions or measured essentiality indicators are included.

## 1999 Notre Dame hyperlink graph

VERIFIED on 2026-12-30 against the [Stanford SNAP catalogue](https://snap.stanford.edu/data/web-NotreDame.html).
The [gzip archive](https://snap.stanford.edu/data/web-NotreDame.txt.gz)
contains 1,497,134 directed source/target rows, two columns and 325,729
distinct nodes. Archive SHA-256 is
`d4f4916db2b45060d4dde21fca2d6d757f245f4397528f72230eff3bb57e499e`.
Verification checks a local copy or downloads this file to the build cache.
It exceeds the repository file size limit and is excluded from Git.
Only the sparse traversal benchmark uses these hyperlinks.
