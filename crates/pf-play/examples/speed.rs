//! Times only the level checker, without starting a program or reading text. `bench/bench.mjs` runs it.
use std::{fs, hint::black_box, time::Instant};

fn main() {
    for file in std::env::args().skip(1) {
        let text = fs::read_to_string(&file).expect("the file can be read");
        let p = pf_dsl::parse(&text).expect("the file has no mistakes");
        for m in &p.maps {
            let mut ms: Vec<f64> = (0..201)
                .map(|_| {
                    let t = Instant::now();
                    black_box(pf_play::verify(black_box(m)));
                    t.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            ms.sort_by(f64::total_cmp);
            println!("{} {:.4}", m.name, ms[100]);
        }
    }
}
