//! Shot list. The performance, machinery, lighting and subframe capture
//! all evaluate these same edit marks, including on a backwards seek.
use super::*;
use blocking::{TRAILER,WC,drag};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Shot {Presenter,Wheel,Roll,Deadpan,Walk,Window,Aside,Blade,Collapse,Clerk,Paper,Socket,Lead}

impl Shot {
    fn at(t:f32)->Self {
        use Shot::*;
        match (t*30.).floor() as u32 {
            0..=189=>Presenter,
            190..=238=>Wheel,
            239..=264=>Roll,
            265..=329=>Deadpan,
            330..=460=>Walk,
            461..=512=>Window,
            513..=574=>Aside,
            575..=662=>Blade,
            663..=713=>Collapse,
            714..=746=>Clerk,
            747..=805=>Paper,
            806..=842=>Socket,
            _=>Lead,
        }
    }
}

struct Lens {
    eye:Vec3,
    aim:Vec3,
    distance:f32,
    aperture:f32,
}

impl Lens {
    fn new(eye:Vec3,aim:Vec3,focus:Vec3,aperture:f32)->Self {
        let distance=(focus-eye).dot((aim-eye).normalize()).max(0.45);
        Self{eye,aim,distance,aperture}
    }
    fn frame(t:f32) -> Self {
        use Shot::*;
        let face=blocking::host(t).0.transform_point(vec3(0.,1.56,0.141));
        let x=face.x;
        match Shot::at(t) {
            Presenter=>{
                // A short dolly back reveals the tail of the incoming
                // hauler. The near eye stays fixed on the left third.
                let dolly=ramp(t,-0.19,4.736);
                let eye=vec3(-8.513+0.121*dolly,1.561-0.106*dolly,2.126+0.952*dolly);
                let aim=vec3(-8.342+0.278*dolly,1.426-0.093*dolly,0.423);
                Self::new(eye,aim,face,4.86+1.94*dolly)
            }
            Wheel=>{
                // Both the wheel and the halted pedestrian are visible
                // in this insert. The ground-level view sells the scale.
                let push=ramp(t,6.28,8.711);
                let eye=vec3(1.72-0.69*push,0.769+0.209*push,-4.497-0.581*push);
                Self::new(eye,WC+vec3(-0.318+push*0.711,1.22,1.024),WC+Vec3::Y,4.2)
            }
            Roll=>{
                // The halted operator is in the foreground on the reverse
                // angle. Hold the reaction for a beat before cutting back.
                let push=ramp(t,7.921,8.991);
                Self::new(vec3(-3.936+0.217*push,1.426,-5.522-0.161*push),
                    vec3(-1.476,1.263,-7.467),vec3(-1.398,1.409,-7.147),4.9)
            }
            Deadpan=>{
                let dolly=ramp(t,8.37,11.19);
                Self::new(vec3(-8.535,1.558,2.149-0.169*dolly),
                    vec3(-8.278,1.458,0.431),face,3.82)
            }
            Walk=>{
                let dolly=ramp(t,11.,15.966);
                Self::new(vec3(x-0.179-0.373*dolly,1.269,5.172+0.802*dolly),
                    vec3(x+0.964+0.206*dolly,1.247,0.842),face,6.3)
            }
            Window=>{
                // Keep a stationary backdrop as the office slips off its
                // footings. The file cabinet and computer move with it.
                let p=TRAILER+drag(t);
                let eye=TRAILER+vec3(1.47,1.947,5.287)+0.47*drag(t);
                Self::new(eye,p+vec3(1.184,1.944,0.11),p+vec3(0.912,1.94,0.42),4.)
            }
            Aside=>{
                let slide=ramp(t,17.01,19.34);
                Self::new(vec3(x-0.204+0.228*slide,1.547,2.937-0.26*slide),
                    vec3(x+0.384,1.374,0.86),face,4.6)
            }
            Blade=>{
                let p=Rig::Push.tip(t);
                let dolly=ramp(t,19.18,22.087);
                Self::new(vec3(p.x-4.995+1.554*dolly,1.313-0.295*dolly,-3.015-0.791*dolly),
                    vec3(p.x+1.273-0.589*dolly,1.616,-9.421),p+Vec3::Y,4.5)
            }
            Collapse=>{
                let pull=ramp(t,22.106,23.965);
                Self::new(vec3(x-1.126+0.423*pull,1.441+0.181*pull,5.26+0.339*pull),
                    vec3(x+1.191,1.305,0.831),face,10.8)
            }
            Clerk=>{
                let pan=ramp(t,23.716,25.05);
                let mug=vec3(19.484,1.163,-5.828+(t-23.062)*1.215);
                Self::new(vec3(18.372+0.432*pan,1.489,-1.624+0.754*pan),
                    mug+vec3(-0.126,0.176,0.),mug,4.6)
            }
            Paper=>{
                let pan=ramp(t,24.731,26.92);
                Self::new(vec3(x+0.162+0.29*pan,1.616,3.166-0.365*pan),
                    vec3(x+0.297,1.421,0.849),face,5.6)
            }
            Socket=>{
                // See the barrel line up with the actual recessed inlet.
                // Leave clearance below the boot for the supporting glove.
                let push=ramp(t,CHARGE,28.19);
                let eye=vec3(23.494+0.127*push,1.369,2.562-0.224*push);
                let aim=vec3(23.886+0.121*push,1.056+0.044*push,1.366);
                Self::new(eye,aim,aim,5.76)
            }
            Lead=>{
                let sweep=ramp(t,CHARGE,30.);
                let eye=vec3(23.862-0.377*sweep,1.568,4.123+0.096*sweep);
                let aim=vec3(23.318,1.309,1.26);
                Self::new(eye,aim,aim.lerp(vec3(19.5,1.7,-9.85),ramp(t,28.655,29.233)),5.29)
            }
        }
    }
}

pub(super) fn lens(t:f32)->Transform {
    let Lens{eye,aim,..}=Lens::frame(t);
    Transform::from_translation(eye).looking_at(aim,Vec3::Y)
}

pub(super) fn focus(t:f32)->(f32,f32){
    let lens=Lens::frame(t);
    (lens.distance,lens.aperture)
}

#[cfg(not(target_arch="wasm32"))]
pub(super) fn cut(t:f32,before:f32)->bool {
    Shot::at(t)!=Shot::at(before) || (t-before).abs()>0.18
}

#[cfg(test)]
#[test]
fn dolly_and_focus_are_continuous_within_a_shot(){
    for i in 1..3600 {
        let t=i as f32/120.;
        let last=t-1./120.;
        if cut(t,last){continue;}
        let (a,b)=(lens(t),lens(last));
        assert!(a.translation.distance(b.translation)<0.128,"position at {t}");
        assert!(a.rotation.angle_between(b.rotation)<0.036,"heading at {t}");
        assert!(focus(t).0>0.66);
    }
}
