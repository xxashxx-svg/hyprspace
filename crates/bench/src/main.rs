mod cases;
mod fixtures;
mod timer;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use timer::{Bench, Report, Sample};

const HELP: &str = "\
Times HyprSpace's hot paths on generated input.

  cargo run --release -p hyprspace-bench -- [options] [filter]

  filter            run only the cases whose name contains it
  --list            print the case names and stop
  --quick           fewer samples, for a smoke run
  --json <file>     write the results there
  --compare <file>  show the change against results written earlier
  --fail-over <n>   with --compare, exit 1 when a case's median is over n percent slower
";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut bench = Bench::default();
    let mut json = None;
    let mut compare = None;
    let mut fail_over = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--list" => bench.list = true,
            "--quick" => bench.quick = true,
            "--json" => json = args.next().map(PathBuf::from),
            "--compare" => compare = args.next().map(PathBuf::from),
            "--fail-over" => fail_over = args.next().and_then(|n| n.parse::<f64>().ok()),
            "-h" | "--help" => {
                print!("{HELP}");
                return ExitCode::SUCCESS;
            }
            flag if flag.starts_with('-') => {
                eprintln!("unknown option {flag}\n\n{HELP}");
                return ExitCode::FAILURE;
            }
            filter => bench.filter = Some(filter.to_string()),
        }
    }
    if cfg!(debug_assertions) && !bench.list {
        eprintln!("this is a debug build; its timings mean little. Add --release.\n");
    }

    cases::run(&mut bench);
    if bench.list {
        return ExitCode::SUCCESS;
    }

    let base = match compare.as_deref().map(read) {
        Some(Ok(report)) => Some(report),
        Some(Err(e)) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
        None => None,
    };
    let slower = print(&bench.samples, base.as_ref(), fail_over);
    for skipped in &bench.skipped {
        println!("skipped {skipped}");
    }
    if let Some(file) = json {
        let report = Report {
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            cases: bench.samples,
        };
        let text = serde_json::to_string_pretty(&report).unwrap_or_default();
        if let Err(e) = std::fs::write(&file, text) {
            eprintln!("could not write {}: {e}", file.display());
            return ExitCode::FAILURE;
        }
    }
    if slower.is_empty() {
        ExitCode::SUCCESS
    } else {
        eprintln!("slower than allowed: {}", slower.join(", "));
        ExitCode::FAILURE
    }
}

fn read(file: &std::path::Path) -> Result<Report, String> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| format!("could not read {}: {e}", file.display()))?;
    serde_json::from_str(&text)
        .map_err(|e| format!("{} is not a results file: {e}", file.display()))
}

fn print(samples: &[Sample], base: Option<&Report>, fail_over: Option<f64>) -> Vec<String> {
    let before: BTreeMap<&str, &Sample> = base
        .map(|r| r.cases.iter().map(|c| (c.name.as_str(), c)).collect())
        .unwrap_or_default();
    let wide = samples.iter().map(|s| s.name.len()).max().unwrap_or(4);
    print!(
        "{:<wide$}  {:>10}  {:>10}  {:>10}  {:>11}",
        "case", "median", "p95", "min", "rate"
    );
    println!(
        "{}",
        if base.is_some() {
            "      before   change"
        } else {
            ""
        }
    );
    let mut slower = Vec::new();
    for s in samples {
        print!(
            "{:<wide$}  {:>10}  {:>10}  {:>10}  {:>11}",
            s.name,
            time(s.median_ns),
            time(s.p95_ns),
            time(s.min_ns),
            s.rate().unwrap_or_default()
        );
        if let Some(b) = before.get(s.name.as_str()) {
            let change = (s.median_ns as f64 / b.median_ns.max(1) as f64 - 1.) * 100.;
            print!("  {:>10}  {change:>+6.1}%", time(b.median_ns));
            if fail_over.is_some_and(|limit| change > limit) {
                slower.push(s.name.clone());
            }
        }
        println!();
    }
    slower
}

fn time(ns: u64) -> String {
    let ns = ns as f64;
    if ns >= 1e9 {
        format!("{:.2} s", ns / 1e9)
    } else if ns >= 1e6 {
        format!("{:.2} ms", ns / 1e6)
    } else if ns >= 1e3 {
        format!("{:.1} us", ns / 1e3)
    } else {
        format!("{ns:.0} ns")
    }
}
