#![forbid(unsafe_code)]
pub mod firms;
pub mod ge;
pub mod sam;

pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy)]
pub struct Control {
    pub tolerance: f64,
    pub iterations: usize,
}
impl Default for Control {
    fn default() -> Self {
        Self {
            tolerance: 1e-11,
            iterations: 10000,
        }
    }
}
impl Control {
    fn check(self) -> Result<()> {
        if !(0.0..1.0).contains(&self.tolerance) || self.tolerance == 0.0 || self.iterations == 0 {
            Err("invalid convergence controls")
        } else {
            Ok(())
        }
    }
}

pub struct Network {
    offsets: Vec<usize>,
    columns: Vec<u32>,
    weights: Vec<f64>,
}
impl Network {
    /// Triples are (buyer, supplier, expenditure coefficient).
    pub fn new(n: usize, edges: &[(usize, usize, f64)]) -> Result<Self> {
        if n == 0 || n > u32::MAX as usize {
            return Err("invalid size");
        }
        let mut offsets = vec![0; n + 1];
        for &(i, j, w) in edges {
            if i >= n || j >= n || !w.is_finite() || w < 0.0 {
                return Err("invalid edge");
            }
            offsets[i + 1] += 1;
        }
        for i in 0..n {
            offsets[i + 1] += offsets[i]
        }
        let mut cursor = offsets.clone();
        let mut columns = vec![0; edges.len()];
        let mut weights = vec![0.; edges.len()];
        for &(i, j, w) in edges {
            let k = cursor[i];
            cursor[i] += 1;
            columns[k] = j as u32;
            weights[k] = w;
        }
        Ok(Self {
            offsets,
            columns,
            weights,
        })
    }
    pub fn transpose(&self) -> Self {
        let mut offsets = vec![0; self.offsets.len()];
        for &j in &self.columns {
            offsets[j as usize + 1] += 1;
        }
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let mut cursor = offsets.clone();
        let mut columns = vec![0; self.columns.len()];
        let mut weights = vec![0.; self.weights.len()];
        for (i, p) in self.offsets.windows(2).enumerate() {
            for k in p[0]..p[1] {
                let pos = &mut cursor[self.columns[k] as usize];
                columns[*pos] = i as u32;
                weights[*pos] = self.weights[k];
                *pos += 1;
            }
        }
        Self {
            offsets,
            columns,
            weights,
        }
    }
    /// One allocation-free step, out = base + alpha A x.
    pub fn step(&self, base: &[f64], alpha: f64, x: &[f64], out: &mut [f64]) {
        let n = self.offsets.len() - 1;
        assert!(base.len() == n && x.len() == n && out.len() == n);
        for ((y, b), p) in out.iter_mut().zip(base).zip(self.offsets.windows(2)) {
            let mut s = 0.;
            for k in p[0]..p[1] {
                s += self.weights[k] * x[self.columns[k] as usize];
            }
            *y = b + alpha * s;
        }
    }
    /// Equal-link topology, ignoring edge weights. scale[i] includes damping and normalization.
    pub fn uniform_step(&self, base: &[f64], scale: &[f64], x: &[f64], out: &mut [f64]) {
        let n = self.offsets.len() - 1;
        assert!(base.len() == n && scale.len() == n && x.len() == n && out.len() == n);
        for (i, p) in self.offsets.windows(2).enumerate() {
            let mut sum = 0.;
            for &j in &self.columns[p[0]..p[1]] {
                sum += x[j as usize]
            }
            out[i] = base[i] + scale[i] * sum;
        }
    }
    pub fn bonacich(&self, base: &[f64], alpha: f64, c: Control) -> Result<Vec<f64>> {
        c.check()?;
        if base.len() + 1 != self.offsets.len()
            || !alpha.is_finite()
            || base.iter().any(|x| !x.is_finite())
        {
            return Err("invalid forcing");
        }
        let threshold = c.tolerance * base.iter().fold(0_f64, |m, v| m.max(v.abs()));
        let mut x = base.to_vec();
        let mut y = x.clone();
        for _ in 0..c.iterations {
            self.step(base, alpha, &x, &mut y);
            if y.iter().any(|v| !v.is_finite()) {
                return Err("divergent series");
            }
            if x.iter().zip(&y).all(|(a, b)| (a - b).abs() <= threshold) {
                return Ok(y);
            }
            std::mem::swap(&mut x, &mut y);
        }
        Err("series did not converge")
    }
    pub fn downstream(&self, supply: &[f64], c: Control) -> Result<Vec<f64>> {
        self.bonacich(supply, 1., c)
    }
    pub fn upstream(&self, demand: &[f64], c: Control) -> Result<Vec<f64>> {
        self.transpose().bonacich(demand, 1., c)
    }
    pub fn domar(&self, final_shares: &[f64], c: Control) -> Result<Vec<f64>> {
        if final_shares.iter().any(|&x| x < 0.)
            || (final_shares.iter().sum::<f64>() - 1.).abs() > 1e-10
        {
            return Err("expected final expenditure shares");
        }
        self.upstream(final_shares, c)
    }
    /// Independent shocks. Returns direct variance, incremental network variance and total SD.
    pub fn volatility(&self, shares: &[f64], sd: &[f64], c: Control) -> Result<(f64, f64, f64)> {
        if sd.len() != shares.len() || sd.iter().any(|&x| x < 0. || !x.is_finite()) {
            return Err("invalid standard deviations");
        }
        let variance = |w: &[f64]| w.iter().zip(sd).map(|(a, b)| (a * b).powi(2)).sum::<f64>();
        let direct = variance(shares);
        let total = variance(&self.domar(shares, c)?);
        if !total.is_finite() {
            return Err("variance overflow");
        }
        Ok((direct, total - direct, total.sqrt()))
    }
}
