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
    inputs: Vec<Sale>,
    offsets: Vec<usize>,
    customers: Vec<(usize, f64)>,
    starts: Vec<usize>,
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
    pub fn new(product: Vec<usize>, mut inputs: Vec<Sale>) -> Result<Self> {
        let n = product.len();
        if product.iter().any(|&p| p >= n) {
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
            offsets[e.buyer + 1] += 1;
        }
        let total = sales.iter().sum::<f64>();
        if total <= 0. || !total.is_finite() {
            return Err("invalid total sales");
        }
        for i in 0..n {
            starts[i + 1] += starts[i];
            offsets[i + 1] += offsets[i]
        }
        let mut cursor = starts.clone();
        let mut customers = vec![(0, 0.); inputs.len()];
        for e in &inputs {
            customers[cursor[e.supplier]] = (e.buyer, e.value / sales[e.supplier]);
            cursor[e.supplier] += 1;
        }
        inputs.sort_unstable_by_key(|e| (e.buyer, product[e.supplier]));
        for group in inputs
            .chunk_by_mut(|a, b| a.buyer == b.buyer && product[a.supplier] == product[b.supplier])
        {
            let first = group[0];
            let denom = if first.essential {
                group.iter().map(|e| e.value).sum()
            } else {
                purchases[first.buyer]
            };
            for e in group {
                if e.essential != first.essential {
                    return Err("inconsistent essential classification");
                }
                e.value /= denom;
            }
        }
        Ok(Self {
            product,
            sales,
            total,
            inputs,
            offsets,
            customers,
            starts,
        })
    }
    fn buffers(&self) -> Buffers {
        let zeros = || vec![0.; self.sales.len()];
        Buffers {
            d: zeros(),
            u: zeros(),
            dn: zeros(),
            un: zeros(),
            market: zeros(),
            impact: zeros(),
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
            }
            for (i, &p) in self.product.iter().enumerate() {
                let scale = if replace && b.market[p] > self.sales[i] {
                    self.sales[i] / b.market[p]
                } else {
                    1.
                };
                b.impact[i] = b.d[i] * scale;
            }
            let mut diff = 0_f64;
            for i in 0..self.sales.len() {
                let mut essential = 0_f64;
                let mut other = 0.;
                for group in self.inputs[self.offsets[i]..self.offsets[i + 1]]
                    .chunk_by(|a, b| self.product[a.supplier] == self.product[b.supplier])
                {
                    let loss = group
                        .iter()
                        .map(|e| e.value * b.impact[e.supplier])
                        .sum::<f64>();
                    if group[0].essential {
                        essential = essential.max(loss)
                    } else {
                        other += loss
                    }
                }
                b.dn[i] = essential.max(other).min(1.);
                b.un[i] = self.customers[self.starts[i]..self.starts[i + 1]]
                    .iter()
                    .map(|&(j, w)| w * b.u[j])
                    .sum::<f64>()
                    .min(1.);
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
        let mut b = self.buffers();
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
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let mut jobs = Vec::new();
            for _ in 0..threads.min(seeds.len()) {
                jobs.push(scope.spawn(|| {
                    let mut b = self.buffers();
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
