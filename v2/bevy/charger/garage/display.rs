//! The live LCD reads the same dispatched load as the site meter. A
//! closed site has no power flow, so only its bench check uses a SIM
//! curve. Neither rendering path draws power or decides test success.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    Startup(u8),
    Bench(u8),
    Metered { done: u8, tenths_kw: u16, share: u8 },
    Started,
    Passed,
    Failed,
}

impl From<Diagnostic> for Page {
    fn from(test: Diagnostic) -> Self {
        let pct = |t: f32| (t.clamp(0., 1.) * 100.).round() as u8;
        match test {
            Diagnostic::Service => Self::Startup(0), // hidden while idle
            Diagnostic::Startup(t) => Self::Startup(pct(t)),
            Diagnostic::Bench(t) => Self::Bench(pct(t)),
            Diagnostic::Metered {
                progress,
                output_kw,
                target_kw,
            } => Self::Metered {
                done: pct(progress),
                tenths_kw: (output_kw * 10.).round().clamp(0., 9990.) as u16,
                share: if target_kw > 0. {
                    pct(output_kw / target_kw)
                } else {
                    0
                },
            },
            Diagnostic::Started => Self::Started,
            Diagnostic::Passed => Self::Passed,
            Diagnostic::Failed => Self::Failed,
        }
    }
}

// The closed-site bench check previews a ramp, hold and release.
pub(super) fn demand(t: f32) -> f32 {
    motion::ramp(t, 0.06, 0.41) - motion::ramp(t, 0.70, 0.95)
}

// UV slots of the six LCD colours in service.png.
const BASE: usize = 0;
const GRID: usize = 1;
const CYAN: usize = 2;
const MINT: usize = 3;
const RED: usize = 4;
const WHITE: usize = 5;
type Rect = [f32; 4];

struct Screen {
    pixels: Batch,
    center: Vec3,
    scale: Vec2,
}

impl Screen {
    fn label(&mut self, [x, y, w, h]: Rect, atlas: [usize; 4]) {
        let x = (x + w * 0.5 - 128.) * self.scale.x;
        let y = (96. - y - h * 0.5) * self.scale.y;
        self.pixels.decal(
            Plane::Front,
            self.center + vec3(x, y, 0.),
            w * self.scale.x,
            h * self.scale.y,
            atlas,
        );
    }
    fn fill(&mut self, rect: Rect, ink: usize) {
        self.label(rect, [724 + 18 * ink, 978, 8, 26]);
    }

    fn reading(&mut self, value: f32, load: bool) {
        let text = if load && value < 99.95 {
            format!("{value:.1}")
        } else {
            format!("{value:.0}")
        };
        let advance = |byte| if byte == b'.' { 14. } else { 40. };
        let width = text.bytes().map(advance).sum::<f32>();
        let mut x = (256. - width - 56.) * 0.5;
        for digit in text.bytes() {
            if digit == b'.' {
                self.fill([x + 2., 108., 10., 10.], WHITE);
            } else {
                self.label(
                    [x, 54., 40., 66.],
                    [usize::from(digit - b'0') * 44, 960, 44, 64],
                );
            }
            x += advance(digit);
        }
        self.label(
            [x + 7., 82., 50., 38.],
            [if load { 440 } else { 520 }, 960, 80, 64],
        );
    }

    // The upper bar is output relative to the requested test load.
    // Time always advances independently along the narrower bottom bar.
    fn graph(&mut self, t: f32, bench: bool, filled: f32) {
        for i in 0..23 {
            let at = i as f32 / 22.;
            let x = 14. + 10. * i as f32;
            let h = if bench { 4. + 32. * demand(at) } else { 18. };
            self.fill(
                [x, 165. - h, 7., h],
                if filled > 0. && at <= filled {
                    CYAN
                } else {
                    GRID
                },
            );
        }
        let split = 228. * t;
        if split > 0. {
            self.fill([14., 175., split, 5.], MINT);
        }
        if split < 228. {
            self.fill([14. + split, 175., 228. - split, 5.], GRID);
        }
    }
}

impl Page {
    pub(super) fn mesh(self, model: usize, rating: f32) -> Mesh {
        let c = instruments::Console::for_model(model);
        let (x, y, ..) = c.layout();
        let mut lcd = Screen {
            pixels: Batch::default(),
            center: c.at(x, y, 0.044),
            scale: vec2(0.241 / 256., 0.179 / 192.) * c.k,
        };
        lcd.fill([0., 0., 256., 192.], BASE);
        lcd.center.z += 0.000_25;
        let title = match self {
            Self::Failed => [0, 832, 256, 32],
            Self::Passed | Self::Bench(_) | Self::Metered { .. } => [256, 784, 256, 48],
            _ => [256, 736, 256, 48],
        };
        lcd.label([13., 11., 145., 25.], title);
        if matches!(self, Self::Bench(_)) {
            lcd.label([190., 10., 52., 27.], [600, 960, 120, 64]);
        } else {
            lcd.label([215., 10., 27., 27.], [960, 960, 64, 64]);
        }
        lcd.fill([14., 43., 228., 2.], GRID);
        match self {
            Self::Startup(done) => {
                let t = f32::from(done) / 100.;
                lcd.reading(f32::from(done), false);
                lcd.graph(t, false, t);
            }
            Self::Bench(done) => {
                let t = f32::from(done) / 100.;
                let kw = if rating.is_finite() {
                    rating.clamp(0., 999.)
                } else {
                    0.
                };
                lcd.reading(kw * demand(t), true);
                lcd.graph(t, true, t);
            }
            Self::Metered {
                done,
                tenths_kw,
                share,
            } => {
                lcd.reading(f32::from(tenths_kw) / 10., true);
                lcd.graph(f32::from(done) / 100., false, f32::from(share) / 100.);
            }
            Self::Passed | Self::Started | Self::Failed => {
                let failed = usize::from(self == Self::Failed);
                lcd.label([12., 75., 54., 54.], [832 + failed * 64, 960, 64, 64]);
                lcd.label([76., 78., 169., 48.], [832, 832 + failed * 64, 192, 64]);
                lcd.fill([14., 163., 228., 9.], if failed == 1 { RED } else { MINT });
            }
        }
        let mut mesh = lcd.pixels.finish();
        mesh.asset_usage = RenderAssetUsages::default();
        mesh
    }
}
