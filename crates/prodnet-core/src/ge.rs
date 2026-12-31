//! Dual nested CES with country budgets, factor clearing and local rebates.
use crate::{Control, Result};
use nalgebra::{DMatrix, DVector};
use serde::Serialize;

#[derive(Clone)]
pub enum Basket {
    Factor(usize),
    Good {
        firm: usize,
        tariff: f64,
        iceberg: f64,
        banned: bool,
    },
    Ces {
        sigma: f64,
        children: Vec<(f64, Basket)>,
    },
}
#[derive(Clone)]
pub struct Producer {
    pub country: usize,
    pub productivity: f64,
    pub markup: f64,
    pub inputs: Basket,
}
#[derive(Clone)]
pub struct Economy {
    pub firms: Vec<Producer>,
    pub demand: Vec<Basket>,
    /// (owner country, physical endowment). Factor zero is the numeraire.
    pub factors: Vec<(usize, f64)>,
}
#[derive(Debug, Serialize)]
pub struct Equilibrium {
    pub wages: Vec<f64>,
    pub prices: Vec<f64>,
    pub revenue: Vec<f64>,
    pub income: Vec<f64>,
    pub cpi: Vec<f64>,
    pub real_income: Vec<f64>,
    pub residual: f64,
    pub wage_updates: usize,
    pub last_jacobian_rank: Option<usize>,
    pub factor_log_excess: Vec<f64>,
}
struct Flow {
    sales: Vec<f64>,
    income: Vec<f64>,
    rents: Vec<f64>,
}
impl Flow {
    fn new(e: &Economy) -> Self {
        Self {
            sales: vec![0.; e.firms.len()],
            income: vec![0.; e.demand.len()],
            rents: vec![0.; e.factors.len()],
        }
    }
    fn clear(&mut self) {
        self.sales.fill(0.);
        self.income.fill(0.);
        self.rents.fill(0.)
    }
}
fn positive(x: f64) -> bool {
    x > 0. && x.is_finite()
}
impl Basket {
    fn validate(&self, e: &Economy) -> Result<usize> {
        match self {
            Self::Factor(i) if *i < e.factors.len() => Ok(1),
            Self::Good {
                firm,
                tariff,
                iceberg,
                ..
            } if *firm < e.firms.len()
                && positive(1. + tariff)
                && positive(*iceberg)
                && *iceberg >= 1. =>
            {
                Ok(1)
            }
            Self::Ces { sigma, children }
                if sigma.is_finite() && *sigma >= 0. && !children.is_empty() =>
            {
                let mut count = 1;
                let mut sum = 0.;
                for (weight, b) in children {
                    if !positive(*weight) {
                        return Err("invalid CES weight");
                    }
                    sum += weight;
                    count += b.validate(e)?
                }
                if (sum - 1.).abs() > 1e-12 {
                    return Err("CES weights must sum to one");
                }
                Ok(count)
            }
            _ => Err("invalid input or elasticity"),
        }
    }
    // Preorder tape stores log unit costs and conditional expenditure shares.
    fn price(&self, p: &[f64], w: &[f64], t: &mut [Node], pos: &mut usize) -> f64 {
        let root = *pos;
        *pos += 1;
        let cost = match self {
            Self::Factor(i) => w[*i],
            Self::Good {
                firm,
                tariff,
                iceberg,
                banned,
            } => {
                if *banned {
                    f64::INFINITY
                } else {
                    p[*firm] + tariff.ln_1p() + iceberg.ln()
                }
            }
            Self::Ces { sigma, children } => {
                let r = 1. - sigma;
                let mut mean = 0.;
                let mut extreme = if r < 0. {
                    f64::INFINITY
                } else {
                    f64::NEG_INFINITY
                };
                for (a, b) in children {
                    let x = b.price(p, w, t, pos);
                    mean += a * x;
                    extreme = if r < 0. {
                        extreme.min(x)
                    } else {
                        extreme.max(x)
                    };
                }
                if r == 0. {
                    let mut k = root + 1;
                    for (a, _) in children {
                        t[k].share = *a;
                        k = t[k].end
                    }
                    mean
                } else if !extreme.is_finite() {
                    f64::INFINITY
                } else {
                    let near =
                        r.abs() < 1e-5 && mean.is_finite() && (r * (extreme - mean)).abs() < 0.1;
                    let center = if near { mean } else { extreme };
                    let mut k = root + 1;
                    let mut sum = 0.;
                    for (a, _) in children {
                        let z = r * (t[k].cost - center);
                        let ez = z.exp();
                        sum += a * if near { z.exp_m1() } else { ez };
                        t[k].share = a * ez;
                        k = t[k].end;
                    }
                    let mut k = root + 1;
                    for _ in children {
                        t[k].share /= if near { 1. + sum } else { sum };
                        k = t[k].end
                    }
                    center + if near { sum.ln_1p() } else { sum.ln() } / r
                }
            }
        };
        t[root] = Node {
            cost,
            share: 1.,
            end: *pos,
        };
        cost
    }
    fn spend(&self, money: f64, owner: usize, f: &mut Flow, t: &[Node], root: usize) {
        if money == 0. {
            return;
        }
        match self {
            Self::Factor(i) => f.rents[*i] += money,
            Self::Good { firm, tariff, .. } => {
                let net = money / (1. + tariff);
                f.sales[*firm] += net;
                f.income[owner] += money - net;
            }
            Self::Ces { children, .. } => {
                let mut k = root + 1;
                for (_, b) in children {
                    b.spend(money * t[k].share, owner, f, t, k);
                    k = t[k].end
                }
            }
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Node {
    cost: f64,
    share: f64,
    end: usize,
}
fn gap(a: &[f64], b: &[f64], allow_shutdown: bool) -> f64 {
    a.iter().zip(b).fold(0_f64, |m, (x, y)| {
        if allow_shutdown && *x == f64::INFINITY && x == y {
            m
        } else if !x.is_finite() || !y.is_finite() {
            f64::INFINITY
        } else {
            if allow_shutdown {
                m.max((x - y).abs())
            } else if x == y {
                m
            } else {
                m.max((x - y).abs() / x.abs().max(y.abs()))
            }
        }
    })
}
impl Economy {
    fn at(&self, w: &[f64], size: usize, transfers: &[f64], c: Control) -> Result<Equilibrium> {
        let mut tape = vec![Node::default(); size];
        let mut p = vec![0.; self.firms.len()];
        let mut q = p.clone();
        let mut cpi = vec![0.; self.demand.len()];
        let mut a = Flow::new(self);
        let mut b = Flow::new(self);
        let mut residual = f64::INFINITY;
        let mut pos = 0;
        for _ in 0..c.iterations {
            pos = 0;
            for (i, firm) in self.firms.iter().enumerate() {
                q[i] = firm.inputs.price(&p, w, &mut tape, &mut pos) + firm.markup.ln()
                    - firm.productivity.ln();
            }
            residual = gap(&p, &q, true);
            if residual <= c.tolerance {
                break;
            }
            std::mem::swap(&mut p, &mut q)
        }
        if residual > c.tolerance {
            return Err("infeasible basket or price nonconvergence");
        }
        for (i, h) in self.demand.iter().enumerate() {
            cpi[i] = h.price(&p, w, &mut tape, &mut pos).exp();
            if !positive(cpi[i]) {
                return Err("infeasible final demand");
            }
        }
        let wages: Vec<_> = w.iter().map(|x| x.exp()).collect();
        let mut endowed = transfers.to_vec();
        for (i, &(owner, supply)) in self.factors.iter().enumerate() {
            endowed[owner] += wages[i] * supply;
        }
        a.income.copy_from_slice(&endowed);
        let mut converged = false;
        for _ in 0..c.iterations {
            b.clear();
            b.income.copy_from_slice(&endowed);
            let mut k = 0;
            for (i, firm) in self.firms.iter().enumerate() {
                let cost = a.sales[i] / firm.markup;
                b.income[firm.country] += a.sales[i] - cost;
                firm.inputs.spend(cost, firm.country, &mut b, &tape, k);
                k = tape[k].end;
            }
            for (i, h) in self.demand.iter().enumerate() {
                h.spend(a.income[i], i, &mut b, &tape, k);
                k = tape[k].end;
            }
            let err = gap(&a.sales, &b.sales, false)
                .max(gap(&a.income, &b.income, false))
                .max(gap(&a.rents, &b.rents, false));
            std::mem::swap(&mut a, &mut b);
            if err <= c.tolerance {
                residual = residual.max(err);
                converged = true;
                break;
            }
        }
        if !converged {
            return Err("budget nonconvergence");
        }
        let mut excess = Vec::new();
        for (i, &(_, s)) in self.factors.iter().enumerate() {
            let ratio = a.rents[i] / (wages[i] * s);
            if !positive(ratio) {
                return Err("factor without positive demand");
            }
            excess.push(ratio.ln());
            residual = residual.max(ratio.ln().abs());
        }
        let real_income: Vec<_> = a.income.iter().zip(&cpi).map(|(x, y)| x / y).collect();
        let prices: Vec<_> = p.iter().map(|v| v.exp()).collect();
        if a.sales.iter().any(|&v| v < 0.)
            || real_income.iter().any(|&x| !positive(x))
            || prices
                .iter()
                .enumerate()
                .any(|(i, &x)| !positive(x) && !(p[i] == f64::INFINITY && a.sales[i] == 0.))
        {
            return Err("invalid real income or price");
        }
        Ok(Equilibrium {
            prices,
            wages,
            revenue: a.sales,
            income: a.income,
            cpi,
            real_income,
            residual,
            wage_updates: 0,
            last_jacobian_rank: None,
            factor_log_excess: excess,
        })
    }
    pub fn solve(&self, c: Control) -> Result<Equilibrium> {
        self.solve_with_transfers(c, &vec![0.; self.demand.len()])
    }
    /// Fixed net receipts in numeraire units. They must sum to zero globally.
    pub fn solve_with_transfers(&self, c: Control, transfers: &[f64]) -> Result<Equilibrium> {
        c.check()?;
        let scale = transfers.iter().map(|x| x.abs()).sum::<f64>();
        if transfers.len() != self.demand.len()
            || !scale.is_finite()
            || transfers.iter().sum::<f64>().abs() > 1e-12 * scale
        {
            return Err("invalid or unbalanced transfers");
        }
        let valid = |i: usize| i < self.demand.len();
        if self.factors.is_empty() || self.factors.iter().any(|&(i, s)| !valid(i) || !positive(s)) {
            return Err("invalid endowment");
        }
        let mut size = 0;
        for f in &self.firms {
            if !valid(f.country) || !positive(f.productivity) || !positive(f.markup) {
                return Err("invalid producer");
            }
            size += f.inputs.validate(self)?;
        }
        for h in &self.demand {
            size += h.validate(self)?
        }
        let n = self.factors.len() - 1;
        let mut w = vec![0.; n + 1];
        let inner = Control {
            tolerance: c.tolerance * 0.01,
            ..c
        };
        let mut state = self.at(&w, size, transfers, inner)?;
        let mut jac = DMatrix::zeros(n + 1, n);
        let mut trial = w.clone();
        for update in 0..=c.iterations {
            if state.residual <= c.tolerance {
                return Ok(state);
            }
            if update == c.iterations {
                break;
            }
            if n == 0 {
                return Err("numeraire market did not clear");
            }
            // Retain the numeraire equation. Disconnected markets can leave
            // relative wages unidentified even after one normalization.
            for j in 0..n {
                trial.copy_from_slice(&w);
                // Centering avoids spurious rank from first-order truncation.
                let h = 1e-5;
                trial[j + 1] = w[j + 1] + h;
                let plus = self.at(&trial, size, transfers, inner)?;
                trial[j + 1] = w[j + 1] - h;
                let minus = self.at(&trial, size, transfers, inner)?;
                for i in 0..=n {
                    jac[(i, j)] =
                        (plus.factor_log_excess[i] - minus.factor_log_excess[i]) / (2. * h);
                }
            }
            let svd = jac
                .clone()
                .try_svd(true, true, f64::EPSILON, 1000)
                .ok_or("factor SVD failed")?;
            let cutoff = svd.singular_values.max() * 1e-8;
            let rank = svd.rank(cutoff);
            if rank == 0 {
                return Err("singular factor markets");
            }
            let delta = svd.solve(
                &DVector::from_column_slice(&state.factor_log_excess),
                cutoff,
            )?;
            let mut step = 1.;
            loop {
                trial.copy_from_slice(&w);
                for i in 0..n {
                    trial[i + 1] -= step * delta[i]
                }
                if let Ok(candidate) = self.at(&trial, size, transfers, inner)
                    && candidate.residual < state.residual
                {
                    w.copy_from_slice(&trial);
                    state = candidate;
                    state.wage_updates = update + 1;
                    state.last_jacobian_rank = Some(rank);
                    break;
                }
                step *= 0.5;
                if step < 1e-10 {
                    return Err("wage line search failed");
                }
            }
        }
        Err("factor nonconvergence")
    }
    /// First and second directional derivatives of log country real incomes.
    pub fn hulten(&self, direction: &[f64], h: f64, c: Control) -> Result<Vec<(f64, f64)>> {
        self.hulten_with_transfers(direction, h, c, &vec![0.; self.demand.len()])
    }
    pub fn hulten_with_transfers(
        &self,
        direction: &[f64],
        h: f64,
        c: Control,
        transfers: &[f64],
    ) -> Result<Vec<(f64, f64)>> {
        if direction
            .iter()
            .any(|d| !d.is_finite() || (*d != 0. && (h * d).exp() == 1.))
            || direction.len() != self.firms.len()
            || !positive(h)
            || !positive(h * h)
        {
            return Err("invalid perturbation");
        }
        let sample = |s: f64| -> Result<Vec<f64>> {
            let mut e = self.clone();
            for (f, d) in e.firms.iter_mut().zip(direction) {
                f.productivity *= (s * h * d).exp()
            }
            Ok(e.solve_with_transfers(c, transfers)?
                .real_income
                .iter()
                .map(|x| x.ln())
                .collect())
        };
        let [a, b, z, d, e] = [
            sample(-2.)?,
            sample(-1.)?,
            sample(0.)?,
            sample(1.)?,
            sample(2.)?,
        ];
        (0..z.len())
            .map(|i| {
                let slope = ((a[i] - e[i]) + 8. * (d[i] - b[i])) / (12. * h);
                let curvature = (16. * ((b[i] - z[i]) + (d[i] - z[i]))
                    - ((a[i] - z[i]) + (e[i] - z[i])))
                    / (12. * h * h);
                if !slope.is_finite() || !curvature.is_finite() {
                    return Err("derivative overflow");
                }
                Ok((slope, curvature))
            })
            .collect()
    }
}
