use std::hint::black_box;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Report {
    pub os: String,
    pub arch: String,
    pub cases: Vec<Sample>,
}

#[derive(Serialize, Deserialize)]
pub struct Sample {
    pub name: String,
    pub median_ns: u64,
    pub p95_ns: u64,
    pub min_ns: u64,
    pub runs: usize,
    /// Bytes one run goes through, for a rate.
    pub bytes: Option<u64>,
}

impl Sample {
    pub fn rate(&self) -> Option<String> {
        let bytes = self.bytes? as f64;
        let mb = bytes / 1e6 / (self.median_ns.max(1) as f64 / 1e9);
        Some(if mb >= 10. {
            format!("{mb:.0} MB/s")
        } else {
            format!("{mb:.2} MB/s")
        })
    }
}

#[derive(Default)]
pub struct Bench {
    pub filter: Option<String>,
    pub list: bool,
    pub quick: bool,
    pub samples: Vec<Sample>,
    pub skipped: Vec<String>,
}

impl Bench {
    pub fn wants(&self, name: &str) -> bool {
        if self.list {
            println!("{name}");
            return false;
        }
        self.filter.as_deref().is_none_or(|f| name.contains(f))
    }

    pub fn skip(&mut self, name: &str, why: &str) {
        if self.wants(name) {
            self.skipped.push(format!("{name}: {why}"));
        }
    }

    pub fn time<R>(&mut self, name: &str, bytes: Option<usize>, mut run: impl FnMut() -> R) {
        self.time_with(name, bytes, || (), |()| run());
    }

    /// Times `run` alone; `setup` makes what each run consumes and isn't counted.
    pub fn time_with<T, R>(
        &mut self,
        name: &str,
        bytes: Option<usize>,
        mut setup: impl FnMut() -> T,
        mut run: impl FnMut(T) -> R,
    ) {
        if !self.wants(name) {
            return;
        }
        let (budget, least, most) = if self.quick {
            (Duration::from_millis(200), 3, 30)
        } else {
            (Duration::from_millis(1500), 10, 300)
        };
        black_box(run(setup()));
        let mut times = Vec::new();
        let started = Instant::now();
        while times.len() < least || (started.elapsed() < budget && times.len() < most) {
            let input = setup();
            let t = Instant::now();
            let out = run(input);
            times.push(t.elapsed().as_nanos() as u64);
            black_box(out);
        }
        times.sort_unstable();
        let at = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
        self.samples.push(Sample {
            name: name.to_string(),
            median_ns: at(0.5),
            p95_ns: at(0.95),
            min_ns: times[0],
            runs: times.len(),
            bytes: bytes.map(|b| b as u64),
        });
    }
}
