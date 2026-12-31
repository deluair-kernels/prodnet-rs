mod sam;
use prodnet_core::{
    Control, Network,
    firms::{Firms, Sale},
    ge::{Basket, Economy, Producer},
};
use std::{
    error::Error,
    io::{self, Read},
    str::{FromStr, SplitWhitespace},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
struct Tokens<'a>(SplitWhitespace<'a>);
impl Tokens<'_> {
    fn get<T: FromStr>(&mut self) -> Result<T> {
        self.0
            .next()
            .ok_or("unexpected end of input")?
            .parse()
            .map_err(|_| "invalid field".into())
    }
    fn list<T>(
        &mut self,
        n: usize,
        mut read: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        (0..n).map(|_| read(self)).collect()
    }
    fn basket(&mut self, depth: usize) -> Result<Basket> {
        if depth > 128 {
            return Err("basket nesting exceeds 128".into());
        }
        Ok(match self.0.next() {
            Some("factor") => Basket::Factor(self.get()?),
            Some("good") => Basket::Good {
                firm: self.get()?,
                tariff: self.get()?,
                iceberg: self.get()?,
                banned: self.get()?,
            },
            Some("ces") => {
                let sigma = self.get()?;
                let n = self.get()?;
                Basket::Ces {
                    sigma,
                    children: self.list(n, |s| Ok((s.get()?, s.basket(depth + 1)?)))?,
                }
            }
            _ => return Err("expected factor, good or ces".into()),
        })
    }
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let mode = args
        .next()
        .ok_or("expected domar, upstream, downstream, esri, sam or ge")?;
    if mode == "sam" {
        return sam::run(args);
    }
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let mut s = Tokens(input.split_whitespace());
    let n = s.get()?;
    let m = s.get()?;
    let c = Control::default();
    let result = match mode.as_str() {
        "domar" | "downstream" | "upstream" => {
            let b = s.list(n, Tokens::get)?;
            let edges = s.list(m, |s| Ok((s.get()?, s.get()?, s.get()?)))?;
            let a = Network::new(n, &edges)?;
            let x = match mode.as_str() {
                "domar" => a.domar(&b, c)?,
                "upstream" => a.upstream(&b, c)?,
                _ => a.downstream(&b, c)?,
            };
            format!("{x:?}")
        }
        "esri" => {
            let workers = args.next().ok_or("expected worker count")?.parse()?;
            let replace = s.get()?;
            let products = s.list(n, Tokens::get)?;
            let sales = s.list(m, |s| {
                Ok(Sale {
                    supplier: s.get()?,
                    buyer: s.get()?,
                    value: s.get()?,
                    essential: s.get()?,
                })
            })?;
            let seeds =
                s.0.by_ref()
                    .map(str::parse)
                    .collect::<std::result::Result<Vec<usize>, _>>()?;
            if seeds.is_empty() {
                return Err("expected failure IDs".into());
            }
            format!(
                "{:?}",
                Firms::new(products, sales)?.esri(&seeds, workers, replace, c)?
            )
        }
        "ge" => {
            let countries = s.get()?;
            let factors = s.list(m, |s| Ok((s.get()?, s.get()?)))?;
            let firms = s.list(n, |s| {
                Ok(Producer {
                    country: s.get()?,
                    productivity: s.get()?,
                    markup: s.get()?,
                    inputs: s.basket(0)?,
                })
            })?;
            let demand = s.list(countries, |s| s.basket(0))?;
            format!(
                "{:#?}",
                Economy {
                    firms,
                    factors,
                    demand
                }
                .solve(c)?
            )
        }
        _ => return Err("unknown operation".into()),
    };
    if s.0.next().is_some() || args.next().is_some() {
        return Err("unexpected trailing arguments".into());
    }
    println!("{result}");
    Ok(())
}
