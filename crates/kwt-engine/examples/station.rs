//! Run a two-minute Quick Charge Express shift without the campaign.
use kwt_engine::{
    headless::{Layout, Station},
    period::HZ,
    site::SiteId,
};

fn main() -> Result<(), String> {
    let maps = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/maps");
    let mut station = Station::new(maps, SiteId(1), Layout::Express, 0, 42)?;
    for tick in 0..120 * HZ {
        if tick < 4 * HZ {
            station.script();
        }
        station.step();
    }
    let site = station.site();
    println!(
        "{} sessions, {:.3} kWh delivered, ${:.2} sales, ${:.2} utility bill",
        site.sessions,
        site.meter.energy.vehicle,
        site.revenue,
        site.meter.net_bill()
    );
    Ok(())
}
