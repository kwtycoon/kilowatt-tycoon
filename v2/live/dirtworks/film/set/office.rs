//! The window is open geometry, including an interior at working height.
//! Each piece is modelled in office space and pivots at its own fastening.
use super::*;
mod trim;

#[derive(Clone,Copy)]
pub enum Part { Chassis, West, WestDoor, Window, End, Back, East, Lid(f32), Stairs, Cooler, Desk, Chair }

pub(super) const CLERK:Vec3=vec3(0.954,0.674,0.277);
const CORNER:f32=3.238;
const FACE:f32=1.512;
const SILL:f32=0.672;
const ROOF:f32=3.327;

pub(super) fn parts()->Vec<(Part,Block)> {
    let mut b=Block::default();
    let f=&mut b.fixtures;
    f.block([0.,0.609,0.],[6.486,0.123,3.053],STEEL);
    f.block([0.,0.666,0.],[6.442,0.016,3.012],0x8d7258);
    for s in SIDES {
        f.block([0.,0.479,s*1.207],[6.474,0.153,0.117],INK);
        f.block([0.,0.583,s*1.539],[6.483,0.147,0.046],TEAL);
        for x in [-2.747,0.,2.747] {
            f.block([x,0.204,s*1.207],[0.155,0.407,0.155],TIN);
            f.block([x,0.042,s*1.207],[0.416,0.081,0.454],STEEL);
        }
    }
    let mut out=vec![(Part::Chassis,b)];
    for s in SIDES {
        let mut b=Block::default();
        let f=&mut b.fixtures;
        let x=s*CORNER;
        f.block([x,2.,0.],[0.074,2.663,2.999],WHITE);
        for j in -10..=10{
            f.block([x+0.044*s,2.,j as f32*0.143],[0.031,2.622,0.041],0xd7d6c9);
        }
        for y in [0.784,3.081] {f.block([x+s*0.064,y,0.],[0.044,0.181,2.984],GOLD);}
        for z in SIDES {f.block([x,2.,z*1.514],[0.167,2.712,0.175],TEAL);}
        out.push((if s<0. {Part::West}else{Part::East},b));
        let mut lid=Block::default();
        let f=&mut lid.fixtures;
        f.block([1.708*s,ROOF,0.],[3.416,0.14,3.337],TIN);
        for j in 0..13{
            f.block([(0.13+j as f32*0.261)*s,ROOF+0.083,0.],[0.082,0.056,3.324],WHITE);
        }
        f.block([1.708*s,ROOF,1.681],[3.416,0.189,0.053],TEAL);
        f.block([1.708*s,ROOF+0.068,1.718],[3.416,0.064,0.021],GOLD);
        f.block([1.718*s,3.204,0.286],[1.438,0.076,0.258],TIN);
        lid.lights.block([1.718*s,3.157,0.286],[1.351,0.014,0.172],IVORY);
        out.push((Part::Lid(s),lid));
    }
    let mut back=Block::default();
    back.walls.block([0.,2.,-FACE],[6.478,2.665,0.079],0xcabc9f);
    back.fixtures.block([0.209,2.141,-1.417],[3.434,1.429,0.068],0x8c6641);
    for i in 0..15 {
        let p=vec3(-1.118+(i%5) as f32*0.635,1.73+(i/5) as f32*0.421,-1.369);
        back.paint.add(Cuboid::default().into(),p,vec3(0.418,0.308,0.016),
            Quat::from_rotation_z(0.101*(i as f32).sin()),if i%3==1{GOLD}else{WHITE});
    }
    out.push((Part::Back,back));
    let mut window=Block::default();
    // Pass-through counter from knee rail to lintel. No painted-on window.
    front(&mut window,-1.436,2.183,0.665,1.397);
    front(&mut window,-1.436,2.183,2.761,3.292);
    front(&mut window,-1.436,-0.792,1.394,2.772);
    for y in [1.4,2.774] {
        window.fixtures.block([0.684,y,1.566],[3.059,0.081,0.159],TEAL);
    }
    for x in [-0.809,-0.128,2.144] {
        window.fixtures.block([x,2.09,1.557],[0.079,1.41,0.153],TEAL);
    }
    window.glass.block([-0.475,2.065,1.537],[0.658,1.256,0.013],0x8db8c3);
    window.fixtures.block([0.663,1.363,1.633],[3.123,0.069,0.351],TIN);
    window.fixtures.block([0.241,3.031,1.595],[3.291,0.455,0.106],TEAL);
    decal(&mut window,crate::live::dirtworks::lettering("SITE OFFICE","RÉPARTITION"),vec3(0.237,3.032,1.659),vec2(2.942,0.301),Quat::IDENTITY,WHITE);
    out.push((Part::Window,window));
    let mut end=Block::default();
    front(&mut end,2.183,3.232,0.669,3.275);
    end.fixtures.block([2.682,2.124,1.602],[0.782,0.731,0.065],INK);
    end.paint.block([2.682,2.391,1.649],[0.691,0.084,0.028],GOLD);
    decal(&mut end,"06",vec3(2.684,2.047,1.661),vec2(0.548,0.431),Quat::IDENTITY,IVORY);
    out.push((Part::End,end));
    let mut west=Block::default();
    front(&mut west,-CORNER,-1.436,0.666,3.278);
    let f=&mut west.fixtures;
    f.block([-2.367,1.813,1.595],[1.19,2.31,0.069],TEAL);
    f.block([-2.367,1.792,1.652],[1.046,2.253,0.069],0x2c5c60);
    f.block([-2.365,2.289,1.695],[0.747,0.783,0.031],0x273338);
    f.block([-2.365,2.289,1.717],[0.665,0.713,0.023],0x406376);
    f.block([-1.951,1.611,1.718],[0.054,0.175,0.048],TIN);
    f.block([-2.027,1.629,1.767],[0.193,0.039,0.064],TIN);
    for y in [0.944,2.713] {f.post(-2.889,1.696,y,y+0.111,0.027,INK);}
    west.lights.block([-2.299,3.096,1.634],[0.476,0.118,0.119],IVORY);
    out.extend([(Part::WestDoor,west),(Part::Stairs,trim::stairs()),(Part::Cooler,trim::cooler()),
        (Part::Desk,trim::desk()),(Part::Chair,trim::chair())]);
    out
}

fn front(b:&mut Block,left:f32,right:f32,bottom:f32,top:f32){
    let y=(bottom+top)*0.5;
    let x=(left+right)*0.5;
    b.walls.block([x,y,FACE],[right-left,top-bottom,0.073],WHITE);
    let mut rib=left+0.057;
    while rib<right-0.014 {
        b.fixtures.block([rib,y,FACE+0.043],[0.026,top-bottom,0.025],0xd2cfc2);
        rib+=0.129;
    }
    if bottom<0.72 {
        b.fixtures.block([x,0.834,1.574],[right-left,0.187,0.043],0xe67727);
    }
}

pub(super) fn origin(t:f32)->Transform {
    Transform::from_translation(TRAILER+drag(t)).with_rotation(Quat::from_rotation_y(angle(t)))
}

// Parts freed before the collapse stop inheriting office motion. Their
// paths are sampled analytically, including while scrubbing backwards.
fn detach(t:f32,at:f32)->Transform {
    if t<=at{return Transform::IDENTITY;}
    let now=origin(t);
    let then=origin(at);
    let q=now.rotation.inverse();
    Transform::from_translation(q*(then.translation-now.translation)).with_rotation(q*then.rotation)
}

impl Part {
    pub(super) fn local(self,t:f32)->Transform {
        let f=fold(t);
        let left=ramp(f,0.242,0.962);
        let right=ramp(f,0.,0.677);
        let slide=Transform::from_translation(vec3(-1.287*f,-0.452*f,0.386*f));
        match self{
            Self::Chassis=>Transform::from_translation(vec3(-1.321*f,0.,0.502*f)).with_scale(vec3(1.-f*0.26,1.-f*0.802,1.)),
            Self::West=>slide*around(vec3(-CORNER,SILL,0.),Quat::from_rotation_z(1.511*left)),
            Self::East=>slide*around(vec3(CORNER,SILL,0.),Quat::from_rotation_z(1.496*right)),
            Self::WestDoor=>slide*around(vec3(-2.3,SILL,FACE),Quat::from_rotation_x(1.464*left)),
            Self::Window=>slide*around(vec3(0.,SILL,FACE),Quat::from_euler(EulerRot::YXZ,-0.172*f,1.446*f,0.)),
            Self::Back=>slide*around(vec3(0.,SILL,-FACE),Quat::from_rotation_x(-1.528*right)),
            Self::Lid(s)=>{
                let drop=if s<0. {left}else{right};
                let center=vec3(1.708*s,ROOF,0.);
                let q=Quat::from_euler(EulerRot::YXZ,0.269*s*f,0.172*drop,s*0.631*(PI*drop).sin());
                let to=center+vec3(-(1.998+s*0.513)*drop,-2.718*drop,0.64*s*f);
                Transform::from_translation(to-q*center).with_rotation(q)
            }
            Self::End=>{
                let fall=ramp(t,28.639,29.241);
                let q=Quat::from_euler(EulerRot::YXZ,-0.166*f,-1.468*fall,-0.063*f);
                Transform::from_xyz(-1.102*f,-0.457*f,2.209*f)*around(vec3(2.717,SILL,FACE),q)
            }
            Self::Stairs=>{
                let u=ramp(t,14.257,14.95);
                detach(t,14.257)*Transform::from_xyz(0.989*u,0.,3.022*u)
                    *around(vec3(-2.331,0.,2.194),Quat::from_rotation_y(-0.686*u))
            }
            Self::Cooler=>{
                let u=((t-15.067)/0.598).clamp(0.,1.);
                let p=trim::AIR;
                let q=Quat::from_euler(EulerRot::YXZ,0.601*u,-1.581*u,-1.456*u);
                let rise=(PI*ramp(t,15.665,16.047)).sin()*0.178;
                let to=p+vec3(-0.88*u,-1.768*u*u+rise,2.018*u);
                detach(t,15.067)*Transform::from_translation(to-q*p).with_rotation(q)
            }
            Self::Desk=>slide*around(vec3(0.951,SILL,1.214),Quat::from_rotation_z(-0.843*f))
                *Transform::from_scale(vec3(1.,1.-0.813*f,1.)),
            Self::Chair=>{
                let path=ramp(t,22.45,29.943);
                let push=ramp(t,22.448,23.386);
                let height=0.51*(PI*push).sin()-SILL*push;
                let q=Quat::from_rotation_y(-4.666*path);
                let delta=vec3(4.064*path-1.514*push,height,3.997*path+3.253*push);
                Transform::from_translation(CLERK+delta-q*CLERK).with_rotation(q)
            }
        }
    }
}
