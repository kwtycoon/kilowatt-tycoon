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
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_default();
    let result = match mode.as_str() {
        "pump" | "scale" => {
            let result = if mode == "pump" {
                pump::run()
            } else {
                scale::run(args).map_err(Into::into)
            };
            if let Err(e) = result {
                eprintln!("{e}");
                std::process::exit(2);
            }
            return;
        }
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
            bench::run(count, warm, seconds, mode == "bench")
        }
        _ => {
            eprintln!(
                "usage: kwt-server pump | scale [sites [seconds [--unpaced]]] | bench|replay [sites [seconds [warmup]]]"
            );
            std::process::exit(2)
        }
    };
    println!("{result}");
}
