//! Calibrate the three regional SAM tables at unit benchmark prices.
use crate::{
    Network,
    firms::{Firms, Sale},
    ge::{Basket, Economy, Producer},
};
use serde::Deserialize;
use std::{collections::HashMap, path::Path};

type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Scenario {
    pub changes: Vec<Change>,
    pub tiers: Option<usize>,
    pub essential: Vec<String>,
    pub hulten: Option<Direction>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Direction {
    pub region: String,
    pub sector: String,
    pub step: f64,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    Producer {
        region: String,
        sector: String,
        productivity: Option<f64>,
        markup: Option<f64>,
        sigma: Option<f64>,
    },
    Supply {
        region: String,
        factor: String,
        multiplier: f64,
    },
    Demand {
        region: String,
        sector: String,
        multiplier: f64,
    },
    Trade {
        origin: String,
        destination: String,
        sector: String,
        tariff: Option<f64>,
        iceberg: Option<f64>,
        banned: Option<bool>,
    },
    Sourcing {
        destination: String,
        sector: String,
        sigma: f64,
    },
}
pub struct Sam {
    pub regions: Vec<String>,
    pub sectors: Vec<String>,
    pub gross: Vec<f64>,
    pub final_shares: Vec<f64>,
    pub transfers: Vec<f64>,
    pub network: Network,
    pub economy: Economy,
    pub sales: Vec<Sale>,
}

fn read(
    path: &Path,
    suffix: &str,
    header: &str,
    keys: usize,
) -> Result<Vec<(Vec<String>, Vec<f64>)>> {
    let path = path.join(format!("oecd_icio_2020_sam_{suffix}.csv"));
    let mut csv = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_path(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let names = csv.headers().map_err(|e| e.to_string())?.clone();
    if !names.iter().eq(header.split(',')) {
        return Err(format!("{suffix}: expected {header}"));
    }
    let mut rows = Vec::new();
    for row in csv.records() {
        let row = row.map_err(|e| e.to_string())?;
        let mut labels = Vec::new();
        let mut numbers = Vec::new();
        for (j, v) in row.iter().enumerate() {
            let error = || {
                format!(
                    "{suffix} line {}: missing or invalid {}",
                    row.position().unwrap().line(),
                    &names[j]
                )
            };
            if j < keys {
                if v.is_empty()
                    || ["na", "nan", "null", "n/a"]
                        .iter()
                        .any(|a| v.eq_ignore_ascii_case(a))
                {
                    return Err(error());
                }
                labels.push(v.to_owned());
            } else {
                let x = v.parse::<f64>().map_err(|_| error())?;
                if !x.is_finite() || x < 0. {
                    return Err(error());
                }
                numbers.push(x);
            }
        }
        rows.push((labels, numbers));
    }
    Ok(rows)
}
fn index(names: &[String], name: &str) -> Result<usize> {
    names
        .iter()
        .position(|v| v == name)
        .ok_or_else(|| format!("unknown label {name}"))
}
fn balance(x: f64, y: f64, label: &str) -> Result<()> {
    if !x.is_finite() || !y.is_finite() || (x - y).abs() > 1e-12 * x.abs().max(y.abs()) {
        return Err(format!("unbalanced {label}: {x} vs {y}"));
    }
    Ok(())
}
fn nest(sigma: f64, mut children: Vec<(f64, Basket)>) -> Basket {
    children.retain(|(a, _)| *a > 0.);
    let sum = children.iter().map(|x| x.0).sum::<f64>();
    for (weight, _) in &mut children {
        *weight /= sum;
    }
    Basket::Ces { sigma, children }
}

impl Sam {
    pub fn node(&self, region: &str, sector: &str) -> Result<usize> {
        Ok(index(&self.regions, region)? * self.sectors.len() + index(&self.sectors, sector)?)
    }
    pub fn firms(&self) -> Result<Firms> {
        let product = (0..self.gross.len())
            .map(|i| i % self.sectors.len())
            .collect();
        Firms::with_output(product, self.sales.clone(), self.gross.clone()).map_err(String::from)
    }
    /// Network and sales always describe the unshocked benchmark.
    pub fn load(dir: &Path, scenario: &Scenario) -> Result<Self> {
        let rows = read(
            dir,
            "factors_fd",
            "region,sector,labor_usd_tn,capital_usd_tn,final_demand_usd_tn,gross_output_usd_tn",
            2,
        )?;
        let mut regions = vec![];
        let mut sectors = vec![];
        for (keys, _) in &rows {
            if !regions.contains(&keys[0]) {
                regions.push(keys[0].clone());
            }
            if !sectors.contains(&keys[1]) {
                sectors.push(keys[1].clone());
            }
        }
        let (r, s) = (regions.len(), sectors.len());
        let n = r * s;
        if n == 0 || n != rows.len() {
            return Err("expected a complete region × sector grid".into());
        }
        let id = |region: &str, sector: &str| -> Result<usize> {
            Ok(index(&regions, region)? * s + index(&sectors, sector)?)
        };
        let mut gross = vec![0.; n];
        let mut fd = vec![0.; n];
        let mut va = vec![[0.; 2]; n];
        let mut factors = vec![(0, 0.); 2 * r];
        let mut transfers = vec![0.; r];
        for (key, v) in rows {
            let i = id(&key[0], &key[1])?;
            let d = i / s;
            if gross[i] != 0. || v[3] == 0. {
                return Err(format!("duplicate or zero output {key:?}"));
            }
            gross[i] = v[3];
            fd[i] = v[2];
            va[i] = [v[0], v[1]];
            for j in 0..2 {
                factors[2 * d + j].0 = d;
                factors[2 * d + j].1 += v[j];
            }
            transfers[d] += v[2] - v[0] - v[1];
        }
        let mut inputs = HashMap::new();
        for (key, v) in read(
            dir,
            "intermediate",
            "region,input_commodity,using_sector,flow_usd_tn",
            3,
        )? {
            let pair = (id(&key[0], &key[2])?, index(&sectors, &key[1])?);
            if inputs.insert(pair, v[0]).is_some() {
                return Err(format!("duplicate use {key:?}"));
            }
        }
        let mut trade = HashMap::new();
        for (key, v) in read(
            dir,
            "bilateral",
            "origin,destination,sector,flow_usd_tn,tariff_power_t0",
            3,
        )? {
            let pair = (id(&key[1], &key[2])?, index(&regions, &key[0])?);
            if v[1] != 1. || trade.insert(pair, v[0]).is_some() {
                return Err(format!(
                    "duplicate flow or non-unit baseline tariff {key:?}"
                ));
            }
        }
        if inputs.len() != n * s || trade.len() != n * r {
            return Err("incomplete use or bilateral table".into());
        }
        let world = fd.iter().sum::<f64>();
        if world <= 0. || !world.is_finite() {
            return Err("invalid world final demand".into());
        }
        // Close only roundoff left by the independently rounded CSV cells.
        let imbalance = transfers.iter().sum::<f64>();
        if imbalance.abs() > 1e-12 * world {
            return Err("unbalanced world transfers".into());
        }
        transfers[r - 1] -= imbalance;
        let mut essential = vec![false; s];
        for label in &scenario.essential {
            essential[index(&sectors, label)?] = true;
        }
        let mut sourcing = vec![2.; n];
        let mut wedges = HashMap::new();
        let mut technology = vec![(1., 1., 1.); n];
        let mut demand_weight = fd.clone();
        for change in &scenario.changes {
            match change {
                Change::Producer {
                    region,
                    sector,
                    productivity,
                    markup,
                    sigma,
                } => {
                    if productivity.is_none() && markup.is_none() && sigma.is_none() {
                        return Err("empty producer change".into());
                    }
                    let t = &mut technology[id(region, sector)?];
                    *t = (
                        productivity.unwrap_or(t.0),
                        markup.unwrap_or(t.1),
                        sigma.unwrap_or(t.2),
                    );
                }
                Change::Supply {
                    region,
                    factor,
                    multiplier,
                } => {
                    if !multiplier.is_finite() || *multiplier <= 0. {
                        return Err("invalid supply multiplier".into());
                    }
                    let f = match factor.as_str() {
                        "labor" => 0,
                        "capital" => 1,
                        _ => return Err(format!("unknown factor {factor}")),
                    };
                    factors[2 * index(&regions, region)? + f].1 *= multiplier;
                }
                Change::Demand {
                    region,
                    sector,
                    multiplier,
                } => {
                    if !multiplier.is_finite() || *multiplier < 0. {
                        return Err("invalid demand multiplier".into());
                    }
                    demand_weight[id(region, sector)?] *= multiplier;
                }
                Change::Trade {
                    origin,
                    destination,
                    sector,
                    tariff,
                    iceberg,
                    banned,
                } => {
                    if tariff.is_none() && iceberg.is_none() && banned.is_none() {
                        return Err("empty trade change".into());
                    }
                    let pair = (id(destination, sector)?, index(&regions, origin)?);
                    if trade[&pair] == 0. {
                        return Err("cannot shock absent trade link".into());
                    }
                    let w = wedges.entry(pair).or_insert((0., 1., false));
                    *w = (
                        tariff.unwrap_or(w.0),
                        iceberg.unwrap_or(w.1),
                        banned.unwrap_or(w.2),
                    );
                }
                Change::Sourcing {
                    destination,
                    sector,
                    sigma,
                } => sourcing[id(destination, sector)?] = *sigma,
            }
        }
        let mut final_shares = vec![0.; n];
        let mut sales = vec![];
        let mut edges = vec![];
        let mut firms = vec![];
        let mut demand = vec![];
        for d in 0..r {
            let mut baskets = vec![];
            for k in 0..s {
                let h = d * s + k;
                let absorption = (0..r).map(|o| trade[&(h, o)]).sum::<f64>();
                balance(
                    absorption,
                    fd[h] + (0..s).map(|j| inputs[&(d * s + j, k)]).sum::<f64>(),
                    "absorption",
                )?;
                balance(
                    gross[h],
                    (0..r).map(|dest| trade[&(dest * s + k, d)]).sum(),
                    "bilateral sales",
                )?;
                let mut sources = vec![];
                for o in 0..r {
                    let firm = o * s + k;
                    let flow = trade[&(h, o)];
                    if flow == 0. {
                        continue;
                    }
                    let share = flow / absorption;
                    final_shares[firm] += fd[h] * share / world;
                    for buyer in d * s..(d + 1) * s {
                        let value = inputs[&(buyer, k)] * share;
                        if value > 0. {
                            edges.push((buyer, firm, value / gross[buyer]));
                            sales.push(Sale {
                                supplier: firm,
                                buyer,
                                value,
                                essential: essential[k],
                            });
                        }
                    }
                    let (tariff, iceberg, banned) =
                        wedges.get(&(h, o)).copied().unwrap_or((0., 1., false));
                    sources.push((
                        flow,
                        Basket::Good {
                            firm,
                            tariff,
                            iceberg,
                            banned,
                        },
                    ));
                }
                baskets.push(nest(sourcing[h], sources));
            }
            for i in d * s..(d + 1) * s {
                let mut children = vec![
                    (va[i][0], Basket::Factor(2 * d)),
                    (va[i][1], Basket::Factor(2 * d + 1)),
                ];
                children.extend(
                    baskets
                        .iter()
                        .enumerate()
                        .map(|(k, b)| (inputs[&(i, k)], b.clone())),
                );
                balance(
                    gross[i],
                    children.iter().map(|a| a.0).sum(),
                    "production costs",
                )?;
                let (productivity, markup, sigma) = technology[i];
                firms.push(Producer {
                    country: d,
                    productivity,
                    markup,
                    inputs: nest(sigma, children),
                });
            }
            demand.push(nest(
                1.,
                baskets
                    .into_iter()
                    .enumerate()
                    .map(|(k, b)| (demand_weight[d * s + k], b))
                    .collect(),
            ));
        }
        Ok(Self {
            regions,
            sectors,
            gross,
            final_shares,
            transfers,
            network: Network::new(n, &edges)?,
            economy: Economy {
                firms,
                demand,
                factors,
            },
            sales,
        })
    }
}
