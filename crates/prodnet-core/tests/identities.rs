use prodnet_core::{
    Control, Network,
    firms::{Firms, Sale},
    ge::{Basket, Economy, Producer},
};

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}")
}
fn good(firm: usize) -> Basket {
    Basket::Good {
        firm,
        tariff: 0.,
        iceberg: 1.,
        banned: false,
    }
}
fn producer(country: usize, inputs: Basket) -> Producer {
    Producer {
        country,
        inputs,
        productivity: 1.,
        markup: 1.,
    }
}
fn mix(sigma: f64, a: Basket, b: Basket) -> Basket {
    Basket::Ces {
        sigma,
        children: vec![(0.25, a), (0.75, b)],
    }
}
fn sale(supplier: usize, buyer: usize, essential: bool) -> Sale {
    Sale {
        supplier,
        buyer,
        value: 1.,
        essential,
    }
}

#[test]
fn inverse_transpose_duality_and_variance() {
    let a = Network::new(2, &[(1, 0, 0.5), (0, 1, 0.25)]).unwrap();
    let c = Control::default();
    let y = a.downstream(&[1., 0.], c).unwrap();
    let d = a.domar(&[0., 1.], c).unwrap();
    close(y[0], 8. / 7.);
    close(y[1], d[0]);
    close(d[1], 8. / 7.);
    let (direct, extra, sd) = a.volatility(&[0., 1.], &[1., 1.], c).unwrap();
    close(direct, 1.);
    close(extra, 31. / 49.);
    close(sd, 80_f64.sqrt() / 7.);
    assert!(a.bonacich(&[1., 0.], 4., c).is_err());
    assert!(Network::new(1, &[(0, 1, 1.)]).is_err());
}

#[test]
fn generalized_leontief_and_parallel_order() {
    let f = Firms::new(
        vec![0, 0, 1, 2, 3, 4],
        vec![
            sale(0, 3, true),
            sale(1, 3, true),
            sale(2, 3, false),
            sale(3, 4, true),
            sale(4, 5, true),
        ],
    )
    .unwrap();
    let c = Control::default();
    let d = f.cascade(&[(0, 1.)], false, c).unwrap();
    close(d.downstream_loss[5], 0.5);
    close(d.esri, 2. / 5.);
    let q = f.cascade(&[(2, 1.)], false, c).unwrap();
    close(q.downstream_loss[5], 1. / 3.);
    let scores = f.esri(&[2, 0, 4], 3, false, c).unwrap();
    assert_eq!(scores, f.esri(&[2, 0, 4], 1, false, c).unwrap());
    close(scores[0], q.esri);
    close(scores[1], d.esri);
    close(scores[2], 1.);
    assert!(
        f.cascade(&[(0, 1.)], false, Control { iterations: 1, ..c })
            .is_err()
    )
}

#[test]
fn supplier_market_share_and_essential_groups() {
    let f = Firms::new(
        vec![0, 0, 0, 1, 2],
        vec![
            sale(0, 3, true),
            sale(1, 3, true),
            sale(2, 3, true),
            sale(3, 4, true),
        ],
    )
    .unwrap();
    let d = f.cascade(&[(0, 1.)], true, Control::default()).unwrap();
    close(d.downstream_loss[4], 1. / 6.);
    assert!(Firms::new(vec![0, 0, 1], vec![sale(0, 2, true), sale(1, 2, false)]).is_err());
}

#[test]
fn hulten_matches_domars_and_ces_curvature() {
    let c = Control::default();
    let e = Economy {
        factors: vec![(0, 1.)],
        firms: vec![
            producer(0, Basket::Factor(0)),
            producer(0, mix(0.2, good(0), Basket::Factor(0))),
        ],
        demand: vec![good(1)],
    };
    let (d1, d2) = e.hulten(&[1., 0.], 0.005, c).unwrap()[0];
    let a = Network::new(2, &[(1, 0, 0.25)]).unwrap();
    close(d1, a.domar(&[0., 1.], c).unwrap()[0]);
    close(d2, -0.8 * 0.25 * 0.75);
}

#[test]
fn cyclic_production_cobb_douglas_limit() {
    for sigma in [1., 1. + 1e-10, 1. - 1e-10] {
        let mut firm = producer(0, mix(sigma, good(0), Basket::Factor(0)));
        firm.productivity = 2.;
        let e = Economy {
            factors: vec![(0, 1.)],
            firms: vec![firm],
            demand: vec![good(0)],
        };
        let s = e.solve(Control::default()).unwrap();
        close(s.prices[0], 2_f64.powf(-4. / 3.));
        close(s.revenue[0], 4. / 3.);
    }
}

#[test]
fn trade_clears_and_rebates_both_wedges() {
    let mut e = Economy {
        factors: vec![(0, 1.), (1, 2.)],
        firms: vec![
            producer(0, Basket::Factor(0)),
            producer(1, Basket::Factor(1)),
        ],
        demand: vec![good(1), good(0)],
    };
    e.firms[0].markup = 1.25;
    e.demand[0] = Basket::Good {
        firm: 1,
        tariff: 0.5,
        iceberg: 2.,
        banned: false,
    };
    let s = e.solve(Control::default()).unwrap();
    close(s.wages[1], 0.625);
    close(s.revenue[0], 1.25);
    close(s.income[0], 1.875);
    close(s.real_income[0], 1.);
    close(s.real_income[1], 1.);
    assert!(s.residual <= Control::default().tolerance);
}

#[test]
fn embargo_feasibility_depends_on_substitution() {
    let blocked = Basket::Good {
        firm: 0,
        tariff: 0.,
        iceberg: 1.,
        banned: true,
    };
    let mut e = Economy {
        factors: vec![(0, 1.)],
        firms: vec![producer(0, Basket::Factor(0))],
        demand: vec![mix(2., blocked.clone(), good(0))],
    };
    close(e.solve(Control::default()).unwrap().cpi[0], 4. / 3.);
    for sigma in [0., 0.2, 1.] {
        e.demand[0] = mix(sigma, blocked.clone(), good(0));
        assert!(
            e.solve(Control {
                iterations: 10,
                ..Control::default()
            })
            .is_err()
        );
    }
}

#[test]
fn essential_embargo_shuts_plant_but_consumers_substitute() {
    let input = Basket::Good {
        firm: 0,
        tariff: 0.,
        iceberg: 1.,
        banned: true,
    };
    let e = Economy {
        factors: vec![(0, 1.)],
        firms: vec![
            producer(0, Basket::Factor(0)),
            producer(0, mix(0., input, Basket::Factor(0))),
        ],
        demand: vec![mix(2., good(1), good(0))],
    };
    let eq = e.solve(Control::default()).unwrap();
    assert_eq!(eq.prices[1], f64::INFINITY);
    close(eq.revenue[1], 0.);
    close(eq.real_income[0], 0.75);
}
#[test]
fn sparse_index_space_includes_isolates() {
    let last = 999_999;
    let mut product = vec![0; last + 1];
    product[last] = last;
    let f = Firms::new(product, vec![sale(last, 0, true)]).unwrap();
    let scores = f.esri(&[last, 1], 2, true, Control::default()).unwrap();
    assert_eq!(scores, [1., 0.]);
}
