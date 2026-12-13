//! Financial and protocol regression for the campaign's accelerated day.
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    println!("{}", kilowatt_tycoon::systems::dirtworks_report());
}
#[cfg(target_arch = "wasm32")]
fn main() {}
