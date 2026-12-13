#[cfg(not(target_arch = "wasm32"))]
mod bench;
#[cfg(not(target_arch = "wasm32"))]
mod pump;
#[cfg(not(target_arch = "wasm32"))]
mod scale;
#[cfg(target_arch = "wasm32")]
fn main() {}
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_default();
    match mode.as_str() {
        "pump" => pump::run(),
        "scale" => Ok(scale::run(args)?),
        "bench" | "replay" => {
            let count = args
                .next()
                .unwrap_or("1".into())
                .parse()
                .expect("world count");
            let seconds = args
                .next()
                .unwrap_or("600".into())
                .parse()
                .expect("seconds");
            let warm = args.next().unwrap_or("60".into()).parse().expect("warmup");
            let result = bench::run(count, warm, seconds, mode == "bench")?;
            println!("{result}");
            Ok(())
        }
        _ => {
            eprintln!(
                "usage: kwt-server pump | scale [sites [seconds [--unpaced]]] | bench|replay [sites [seconds [warmup]]]"
            );
            std::process::exit(2)
        }
    }
}
