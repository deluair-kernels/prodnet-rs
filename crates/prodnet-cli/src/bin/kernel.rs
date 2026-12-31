use prodnet_core::Network;
use std::{
    hint::black_box,
    io::{self, Read, Write},
    time::Instant,
};
fn main() {
    let mut bytes = Vec::new();
    io::stdin().read_to_end(&mut bytes).unwrap();
    if std::env::args().nth(1).as_deref() == Some("sam") {
        return stress(&bytes);
    }
    let mut words = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b) as usize);
    let n = words.next().unwrap();
    let m = words.next().unwrap();
    let rows: Vec<_> = words.by_ref().take(n + 1).collect();
    let mut edges = Vec::with_capacity(m);
    for i in 0..n {
        let d = rows[i + 1] - rows[i];
        for j in words.by_ref().take(d) {
            edges.push((i, j, 1.))
        }
    }
    assert_eq!(edges.len(), m);
    let a = Network::new(n, &edges).unwrap();
    drop(edges);
    drop(bytes);
    let base: Vec<_> = (0..n).map(|i| (rows[i + 1] - rows[i]) as f64).collect();
    let scale: Vec<_> = base.iter().map(|d| 0.85 / d.max(1.)).collect();
    let mut x = base.clone();
    let mut y = base.clone();
    for _ in 0..10 {
        x.copy_from_slice(&base);
        let start = Instant::now();
        for _ in 0..16 {
            a.uniform_step(&base, &scale, &x, &mut y);
            std::mem::swap(&mut x, &mut y)
        }
        black_box(&x);
        eprintln!("{}", start.elapsed().as_nanos());
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    for v in x {
        out.write_all(&v.to_le_bytes()).unwrap()
    }
}

fn stress(bytes: &[u8]) {
    use prodnet_core::sam::{Sam, Scenario};
    let mut words = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b) as usize);
    let [n, count, tiers, workers] = std::array::from_fn(|_| words.next().unwrap());
    let cases: Vec<Vec<usize>> = (0..count)
        .map(|_| words.by_ref().take(3).collect())
        .collect();
    assert!(words.next().is_none() && cases.last().unwrap().len() == 3);
    let scenario = Scenario {
        essential: vec!["AGR".into(), "ENE".into()],
        ..Default::default()
    };
    let sam = Sam::load(std::path::Path::new("data"), &scenario).unwrap();
    assert_eq!(sam.gross.len(), n);
    let firms = sam.firms().unwrap();
    let mut losses = vec![0.; n * count];
    for _ in 0..10 {
        let start = Instant::now();
        firms
            .tier_losses(&cases, tiers, workers, &mut losses)
            .unwrap();
        black_box(&losses);
        eprintln!("{}", start.elapsed().as_nanos());
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    for v in losses {
        out.write_all(&v.to_le_bytes()).unwrap();
    }
}
