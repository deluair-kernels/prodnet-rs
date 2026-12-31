use crate::{Control, Result};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy)]
pub struct Sale {
    pub supplier: usize,
    pub buyer: usize,
    pub value: f64,
    pub essential: bool,
}
pub struct Firms {
    product: Vec<usize>,
    sales: Vec<f64>,
    total: f64,
    inputs: Links,
    offsets: Vec<usize>,
    customers: Links,
}
#[derive(Default)]
struct Links {
    starts: Vec<usize>,
    index: Vec<u32>,
    weight: Vec<f64>,
}
impl Links {
    fn sum(&self, i: usize, x: &[f64]) -> f64 {
        let range = self.starts[i]..self.starts[i + 1];
        self.index[range.clone()]
            .iter()
            .zip(&self.weight[range])
            .map(|(&j, &w)| x[j as usize] * w)
            .sum()
    }
}
pub struct Cascade {
    pub downstream_loss: Vec<f64>,
    pub upstream_loss: Vec<f64>,
    pub esri: f64,
}
struct Buffers {
    d: Vec<f64>,
    u: Vec<f64>,
    dn: Vec<f64>,
    un: Vec<f64>,
    market: Vec<f64>,
    impact: Vec<f64>,
}
impl Firms {
    /// Product IDs must be in 0..product.len(). One product per seller.
    pub fn new(product: Vec<usize>, inputs: Vec<Sale>) -> Result<Self> {
        Self::build(product, inputs, None)
    }
    /// Include final sales in the upstream denominator and aggregate loss weights.
    pub fn with_output(product: Vec<usize>, inputs: Vec<Sale>, output: Vec<f64>) -> Result<Self> {
        Self::build(product, inputs, Some(output))
    }
    fn build(product: Vec<usize>, mut inputs: Vec<Sale>, output: Option<Vec<f64>>) -> Result<Self> {
        let n = product.len();
        if n > u32::MAX as usize || product.iter().any(|&p| p >= n) {
            return Err("invalid product");
        }
        let mut sales = vec![0.; n];
        let mut purchases = vec![0.; n];
        let mut starts = vec![0; n + 1];
        let mut offsets = starts.clone();
        for e in &inputs {
            if e.supplier >= n || e.buyer >= n || !e.value.is_finite() || e.value <= 0. {
                return Err("invalid sale");
            }
            sales[e.supplier] += e.value;
            purchases[e.buyer] += e.value;
            starts[e.supplier + 1] += 1;
        }
        if let Some(gross) = output {
            if gross.len() != n
                || gross
                    .iter()
                    .zip(&sales)
                    .any(|(&y, &v)| !y.is_finite() || y < 0. || y * (1. + 1e-12) < v)
            {
                return Err("gross output below intermediate sales");
            }
            sales = gross;
        }
        if purchases.iter().any(|v| !v.is_finite()) {
            return Err("purchase overflow");
        }
        let total = sales.iter().sum::<f64>();
        if total <= 0. || !total.is_finite() {
            return Err("invalid total sales");
        }
        for i in 0..n {
            starts[i + 1] += starts[i];
        }
        let mut cursor = starts.clone();
        let mut customers = Links {
            starts,
            index: vec![0; inputs.len()],
            weight: vec![0.; inputs.len()],
        };
        for e in &inputs {
            let k = cursor[e.supplier];
            customers.index[k] = e.buyer as u32;
            customers.weight[k] = e.value / sales[e.supplier];
            cursor[e.supplier] += 1;
        }
        inputs.sort_unstable_by_key(|e| (e.buyer, product[e.supplier], e.supplier));
        let mut groups = Links {
            starts: vec![0],
            index: Vec::with_capacity(inputs.len()),
            weight: Vec::with_capacity(inputs.len()),
        };
        let mut pooled = Vec::new();
        for row in inputs.chunk_by(|a, b| a.buyer == b.buyer) {
            let buyer = row[0].buyer;
            for group in row.chunk_by(|a, b| product[a.supplier] == product[b.supplier]) {
                let essential = group[0].essential;
                if group.iter().any(|e| e.essential != essential) {
                    return Err("inconsistent essential classification");
                }
                if essential {
                    let denom = group.iter().map(|e| e.value).sum::<f64>();
                    for e in group {
                        groups.index.push(e.supplier as u32);
                        groups.weight.push(e.value / denom);
                    }
                    groups.starts.push(groups.index.len());
                    offsets[buyer + 1] += 1;
                } else {
                    pooled.extend_from_slice(group);
                }
            }
            if !pooled.is_empty() {
                for e in pooled.drain(..) {
                    groups.index.push(e.supplier as u32);
                    groups.weight.push(e.value / purchases[buyer]);
                }
                groups.starts.push(groups.index.len());
                offsets[buyer + 1] += 1;
            }
        }
        for i in 0..n {
            offsets[i + 1] += offsets[i];
        }
        Ok(Self {
            product,
            sales,
            total,
            inputs: groups,
            offsets,
            customers,
        })
    }
    fn buffers(&self, replace: bool) -> Buffers {
        let zeros = || vec![0.; self.sales.len()];
        Buffers {
            d: zeros(),
            u: zeros(),
            dn: zeros(),
            un: zeros(),
            market: if replace { zeros() } else { vec![] },
            impact: if replace { zeros() } else { vec![] },
        }
    }
    fn solve(
        &self,
        shocks: &[(usize, f64)],
        replace: bool,
        c: Control,
        b: &mut Buffers,
    ) -> Result<f64> {
        c.check()?;
        b.d.fill(0.);
        for &(i, loss) in shocks {
            if i >= b.d.len() || !(0.0..=1.0).contains(&loss) {
                return Err("invalid shock");
            }
            b.d[i] = b.d[i].max(loss);
        }
        b.u.copy_from_slice(&b.d);
        for _ in 0..c.iterations {
            if replace {
                b.market.fill(0.);
                for (i, &p) in self.product.iter().enumerate() {
                    b.market[p] += self.sales[i] * (1. - b.d[i])
                }
                for (i, &p) in self.product.iter().enumerate() {
                    let scale = if b.market[p] > self.sales[i] {
                        self.sales[i] / b.market[p]
                    } else {
                        1.
                    };
                    b.impact[i] = b.d[i] * scale;
                }
            }
            let impact = if replace { &b.impact } else { &b.d };
            let mut diff = 0_f64;
            for i in 0..self.sales.len() {
                b.dn[i] = (self.offsets[i]..self.offsets[i + 1])
                    .map(|g| self.inputs.sum(g, impact))
                    .fold(0_f64, f64::max)
                    .min(1.);
                b.un[i] = self.customers.sum(i, &b.u).min(1.);
            }
            for &(i, loss) in shocks {
                b.dn[i] = b.dn[i].max(loss);
                b.un[i] = b.un[i].max(loss)
            }
            for i in 0..self.sales.len() {
                diff = diff
                    .max((b.dn[i] - b.d[i]).abs())
                    .max((b.un[i] - b.u[i]).abs())
            }
            std::mem::swap(&mut b.d, &mut b.dn);
            std::mem::swap(&mut b.u, &mut b.un);
            if diff <= c.tolerance {
                return Ok(self
                    .sales
                    .iter()
                    .enumerate()
                    .map(|(i, w)| w * b.d[i].max(b.u[i]))
                    .sum::<f64>()
                    / self.total);
            }
        }
        Err("cascade did not converge")
    }
    pub fn cascade(&self, shocks: &[(usize, f64)], replace: bool, c: Control) -> Result<Cascade> {
        let mut b = self.buffers(replace);
        let esri = self.solve(shocks, replace, c, &mut b)?;
        Ok(Cascade {
            downstream_loss: b.d,
            upstream_loss: b.u,
            esri,
        })
    }
    /// Dynamic assignment across independent permanent failures, results in seed order.
    pub fn esri(
        &self,
        seeds: &[usize],
        threads: usize,
        replace: bool,
        c: Control,
    ) -> Result<Vec<f64>> {
        if threads == 0 {
            return Err("zero workers");
        }
        c.check()?;
        if seeds.iter().any(|&i| i >= self.sales.len()) {
            return Err("invalid failure ID");
        }
        let threads = threads.min(std::thread::available_parallelism().map_or(1, usize::from));
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let mut jobs = Vec::new();
            for _ in 0..threads.min(seeds.len()) {
                jobs.push(scope.spawn(|| {
                    let mut b = self.buffers(replace);
                    let mut scores = Vec::new();
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&i) = seeds.get(k) else { break };
                        scores.push((k, self.solve(&[(i, 1.)], replace, c, &mut b)?));
                    }
                    Ok::<_, &'static str>(scores)
                }));
            }
            let mut out = vec![0.; seeds.len()];
            for job in jobs {
                for (k, v) in job.join().map_err(|_| "worker failed")?? {
                    out[k] = v
                }
            }
            Ok(out)
        })
    }
}

// Each lane carries a different permanent failure set through the same links.
const LANES: usize = 16;
type Block = [f64; LANES];
impl Links {
    #[inline]
    fn block(&self, i: usize, x: &[Block]) -> Block {
        let mut sum = [0.; LANES];
        let edges = self.starts[i]..self.starts[i + 1];
        for (&j, &w) in self.index[edges.clone()].iter().zip(&self.weight[edges]) {
            let v = &x[j as usize];
            for k in 0..LANES {
                sum[k] = w.mul_add(v[k], sum[k]);
            }
        }
        sum
    }
}
impl Firms {
    /// Permanent full failures without replacement. Each scenario returns
    /// max(downstream, upstream) for every firm after exactly 'tiers' updates.
    pub fn tier_losses(
        &self,
        scenarios: &[Vec<usize>],
        tiers: usize,
        workers: usize,
        out: &mut [f64],
    ) -> Result<()> {
        let n = self.sales.len();
        if workers == 0
            || scenarios.len().checked_mul(n) != Some(out.len())
            || scenarios.iter().flatten().any(|&i| i >= n)
        {
            return Err("invalid tier workload");
        }
        if scenarios.is_empty() {
            return Ok(());
        }
        let workers = workers.min(std::thread::available_parallelism().map_or(1, usize::from));
        let count = scenarios.len().div_ceil(LANES).div_ceil(workers) * LANES;
        std::thread::scope(|scope| {
            for (batch, values) in scenarios.chunks(count).zip(out.chunks_mut(count * n)) {
                scope.spawn(move || {
                    let mut scratch = vec![[0.; LANES]; 4 * n];
                    let (down, up) = scratch.split_at_mut(2 * n);
                    let (mut d, mut dn) = down.split_at_mut(n);
                    let (mut u, mut un) = up.split_at_mut(n);
                    for (cases, rows) in batch.chunks(LANES).zip(values.chunks_mut(LANES * n)) {
                        d.fill([0.; LANES]);
                        for (k, seeds) in cases.iter().enumerate() {
                            for &i in seeds {
                                d[i][k] = 1.;
                            }
                        }
                        u.copy_from_slice(d);
                        for _ in 0..tiers {
                            for i in 0..n {
                                let mut worst = [0.; LANES];
                                for g in self.offsets[i]..self.offsets[i + 1] {
                                    let loss = self.inputs.block(g, d);
                                    for k in 0..LANES {
                                        if loss[k] > worst[k] {
                                            worst[k] = loss[k];
                                        }
                                    }
                                }
                                let upstream = self.customers.block(i, u);
                                for k in 0..LANES {
                                    dn[i][k] = if worst[k] > 1. { 1. } else { worst[k] };
                                    un[i][k] = if upstream[k] > 1. { 1. } else { upstream[k] };
                                }
                            }
                            for (k, seeds) in cases.iter().enumerate() {
                                for &i in seeds {
                                    dn[i][k] = 1.;
                                    un[i][k] = 1.;
                                }
                            }
                            std::mem::swap(&mut d, &mut dn);
                            std::mem::swap(&mut u, &mut un);
                        }
                        for (k, row) in rows.chunks_exact_mut(n).enumerate() {
                            for i in 0..n {
                                row[i] = d[i][k].max(u[i][k]);
                            }
                        }
                    }
                });
            }
        });
        Ok(())
    }
}
