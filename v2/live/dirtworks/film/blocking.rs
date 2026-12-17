//! World-space marks. A take can start on any frame. No shot depends on
//! a random visit, a game-time speed or an accumulated velocity.
use super::*;
use std::f32::consts::FRAC_PI_2;
use crate::live::traffic::quarry::Action;

pub(super) const WC:Vec3=vec3(-2.291,0.,-10.34);
pub(super) const TRAILER:Vec3=vec3(16.73,0.,-14.014);
pub(super) const TURNTABLE:Vec3=vec3(10.214,0.,-10.367);
pub(super) const LAST:Vec3=vec3(26.,0.,-0.424);
pub(in crate::live) const WALK:f32=11.;
pub(in crate::live) const CHARGE:f32=806./30.;
pub(super) const HIT:f32=22.238;

pub(in crate::live) fn ramp(t:f32,from:f32,to:f32)->f32 {
    let k=((t-from)/(to-from)).clamp(0.,1.);
    k*k*(3.-2.*k)
}

pub(super) fn track(t:f32)->f32 {
    let u=(t-11.218).clamp(0.,6.36);
    // Ramp up and back down to a constant stride. The lens uses the
    // very same profile with a little lead in front of the presenter.
    let knee=0.71;
    let production=|v:f32| v.min(knee).powi(2)/(2.*knee)+(v-knee).max(0.);
    1.353*(production(u)-((u-6.36+knee).max(0.)).powi(2)/(2.*knee))
}

pub(super) fn host(t:f32)->(Transform,bool) {
    if t<WALK {
        return (Transform::from_xyz(-8.654,0.,0.423).with_rotation(Quat::from_rotation_y(0.196)),false);
    }
    let walk=ramp(t,11.,11.691)-ramp(t,16.915,17.742);
    let yaw=0.104+1.178*walk;
    (Transform::from_xyz(7.268+track(t),0.,0.86).with_rotation(Quat::from_rotation_y(yaw)),(11.27..17.53).contains(&t))
}

#[derive(Component,Clone,Copy,PartialEq)]
pub(in crate::live) enum Rig {Pass, Scoop, Push, Plug}

impl Rig {
    pub(super) fn kind(self)->VehicleType {
        match self {
            Self::Pass|Self::Plug=>HaulTruck,
            Self::Scoop=>Excavator,
            Self::Push=>Bulldozer,
        }
    }

    pub(super) fn pose(self,t:f32)->(Transform,Action) {
        let mut rig=Action::new(self.kind());
        let mut at=Transform::IDENTITY;
        match self {
            Self::Pass=>{
                // Braking through the first mark, a beat in neutral, then
                // reverse. The same distance turns all six wheels.
                let x=-12.677+24.463*(1.-ramp(t,-1.671,4.822))+24.56*ramp(t,5.473,11.865);
                // Pass on the inside track. Turn the tail out as the driver
                // backs up, so the near wheel meets the shell only in reverse.
                let turn=ramp(t,2.72,4.792)-ramp(t,6.16,7.473);
                at.translation=vec3(x,0.,-13.714+1.923*ramp(t,4.909,7.536));
                at.rotation=Quat::from_rotation_y(FRAC_PI_2-0.151*turn);
                rig.steer=0.133*turn;
                rig.travel=x-11.786;
            }
            Self::Scoop=>{
                let reach=ramp(t,12.391,16.741);
                let pull=ramp(t,13.426,16.698);
                let clear=ramp(t,16.673,18.42);
                rig.slew=-0.042-1.383*reach+1.796*ramp(t,17.38,21.478);
                rig.lift=0.546-0.217*reach+0.486*clear;
                rig.reach=0.046+0.217*pull;
                rig.curl=-0.334-0.101*pull+0.232*clear;
                at.translation=TURNTABLE-Vec3::Z*3.915;
            }
            Self::Push=>{
                let x=38.94-19.768*ramp(t,18.37,25.1)+15.342*ramp(t,25.25,29.422);
                at.translation=vec3(x,0.,-9.42);
                at.rotation=Quat::from_rotation_y(FRAC_PI_2);
                rig.travel=x-38.94;
                rig.lift=-0.032+0.223*ramp(t,22.699,23.784);
            }
            Self::Plug=>{at.translation=LAST;}
        }
        (at,rig)
    }

    pub(super) fn tip(self,t:f32)->Vec3 {
        let (at,rig)=self.pose(t);
        at.transform_point(rig.tool_tip())
    }

    pub(super) fn visible(self,t:f32)->bool {
        match self {
            Self::Pass=>t<WALK,
            Self::Scoop|Self::Push=>t>=WALK,
            Self::Plug=>t>=CHARGE,
        }
    }
}

pub(super) fn crush(t:f32)->f32 {
    let (truck,_)=Rig::Pass.pose(t.max(5.));
    let wheel=truck.transform_point(vec3(0.,0.,5.66));
    // Rear tyre reaches the crushed shell only after the tailgate has
    // tilted it. The plastic stays down when the wheel has travelled on.
    ramp(wheel.x,WC.x-1.771,WC.x+0.027)
}

pub(super) fn drag(t:f32)->Vec3 {
    let touch=14.023;
    let corner=Rig::Scoop.tip(t.clamp(touch,16.744));
    (corner-Rig::Scoop.tip(touch)).with_y(0.)
}

pub(super) fn angle(t:f32)->f32 {
    -0.068*ramp(t,14.06,16.77)+0.012*ramp(t,16.78,17.14)
}

pub(super) fn fold(t:f32)->f32 {
    // Normalize against blade travel instead of running a second animation.
    let start=Rig::Push.tip(HIT).x;
    ramp(start-Rig::Push.tip(t.clamp(HIT,25.1)).x,0.,5.762)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rear_wheel_passes_clear_then_reverses_onto_shell() {
        for frame in 0..=140 {
            let t=frame as f32/30.;
            assert_eq!(crush(t),0.);
            let front=Rig::Pass.pose(t).0;
            for axle in [0.12,5.66] {
                let near=front.transform_point(vec3(-1.534,1.102,axle));
                assert!((near.x-WC.x).abs()>1.68 || WC.z-near.z>0.956);
            }
        }
        assert!(crush(7.03)>0. && crush(7.03)<1.);
        assert_eq!(crush(7.61),1.);
        assert_eq!(crush(10.),1.);
    }

    #[test]
    fn tracking_shot_and_office_follow_the_hardware() {
        let rear=vec3(-3.238,0.,-1.512);
        let hitch=TRAILER+rear;
        for frame in 0..=84 {
            let t=(14.023+frame as f32/30.).min(16.744);
            let tip=Rig::Scoop.tip(t);
            assert!(tip.xz().distance((hitch+drag(t)).xz())<0.054,"{tip:?}");
            assert!((0.677..3.28).contains(&tip.y));
        }
        assert!(drag(17.).length()>5.);
        let near=TRAILER+drag(HIT)+vec3(3.238,0.,0.);
        let pushing=Rig::Push.tip(HIT);
        assert!((pushing.z-near.z).abs()<0.34);
        assert!((1.237..1.763).contains(&(pushing.x-near.x)));
        assert_eq!(fold(HIT),0.);
        assert!(fold(24.5)>0.98);
        assert!(track(21.)>7.);
        assert_eq!(Rig::Plug.pose(29.).0.rotation,Quat::IDENTITY);
    }
}
