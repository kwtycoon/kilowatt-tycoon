use super::*;
use crate::live::people::{Worker,Headgear,Contact,FOREMAN};
const DISPATCHER:u8=18;
const ROLL:Vec3=vec3(0.284,1.207,0.385);
const MUG:Vec3=vec3(-0.285,1.166,0.347);

#[derive(Component,Clone,Copy)]
pub enum Mark {Waiting,Typing,Coffee}

pub(super) fn cast(root:&mut ChildSpawnerCommands,meshes:&mut Assets<Mesh>,materials:&mut Assets<StandardMaterial>,server:&AssetServer){
    for stage in [Mark::Waiting,Mark::Typing,Mark::Coffee] {
        let person=Worker::new(if matches!(stage,Mark::Waiting){FOREMAN}else{DISPATCHER},0.);
        root.spawn((stage,person,Transform::IDENTITY,Visibility::Hidden))
            .with_children(|p|{
                match stage{
                    Mark::Waiting=>bake(paper(),p,meshes,materials,server),
                    Mark::Coffee=>bake(mug(),p,meshes,materials,server),
                    _=>{}
                }
                if !matches!(stage,Mark::Waiting) {
                    p.spawn((Headgear,Visibility::Inherited,Transform::IDENTITY))
                        .with_children(|p|bake(headset(),p,meshes,materials,server));
                }
            });
    }
}

fn paper()->Block {
    let mut b=Block::default();
    let f=&mut b.walls;
    let p=ROLL;
    f.rod(p-Vec3::X*0.082,p+Vec3::X*0.082,0.104,0xfffefd);
    for s in SIDES {
        f.rod(p+Vec3::X*s*0.08,p+Vec3::X*s*0.084,0.036,0x97704f);
        f.rod(p+Vec3::X*s*0.083,p+Vec3::X*s*0.086,0.027,INK);
    }
    plank(f,p+vec3(0.,0.,0.099),p+vec3(0.,-0.173,0.124),0.152,0.012,WHITE);
    plank(f,p+vec3(0.,-0.173,0.124),p+vec3(0.,-0.272,0.091),0.152,0.012,WHITE);
    b
}

fn mug()->Block {
    let mut b=Block::default();
    let p=MUG;
    let f=&mut b.fixtures;
    f.post(p.x,p.z,p.y-0.07,p.y+0.07,0.067,GOLD);
    f.post(p.x,p.z,p.y+0.065,p.y+0.071,0.071,WHITE);
    f.post(p.x,p.z,p.y+0.07,p.y+0.072,0.059,0x542e1c);
    let hook=|t:f32|p+vec3(-0.057-0.048*t.cos(),0.049*t.sin(),0.);
    for i in 0..8 {
        let u=PI/8.;
        f.rod(hook(i as f32*u-FRAC_PI_2),hook((i+1)as f32*u-FRAC_PI_2),0.009,GOLD);
    }
    b
}

fn headset()->Block{
    let mut b=Block::default();
    let f=&mut b.fixtures;
    for s in SIDES {
        let ear=vec3(s*0.079,0.049,-0.033);
        f.rod(ear-Vec3::X*s*0.017,ear+Vec3::X*s*0.036,0.058,INK);
        f.rod(ear+Vec3::X*s*0.036,ear+Vec3::X*s*0.041,0.047,TIN);
        f.rod(ear+Vec3::X*s*0.041,ear+Vec3::X*s*0.044,0.033,INK);
    }
    let band=|a:f32|vec3(0.099*a.cos(),0.049+0.131*a.sin(),-0.034);
    for i in 0..18 {f.rod(band(i as f32*PI/18.),band((i+1)as f32*PI/18.),0.012,STEEL);}
    f.rod(vec3(-0.104,0.049,-0.033),vec3(-0.062,-0.003,0.083),0.008,STEEL);
    f.rod(vec3(-0.062,-0.003,0.083),vec3(-0.021,0.003,0.107),0.012,INK);
    b
}

impl Mark {
    fn sample(self,t:f32)->Option<(Transform,Worker)> {
        match self {
            Self::Waiting if t<WALK=>{
                let at=t.min(7.015);
                let stopped=ramp(t,6.761,7.21);
                let walked=(at-0.976).max(0.)*1.168;
                let mut person=Worker::new(FOREMAN,at);
                person.metres=Some(walked+0.43);
                person.gaze=vec2(-0.376*stopped,0.238*stopped);
                person.hands[0]=Some(Contact::grasp(ROLL+vec3(0.093,0.,-0.017),1.));
                let pos=vec3(5.783-walked,0.,-6.496-0.088*walked);
                Some((Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(-1.543)),person))
            }
            Self::Typing if (WALK..22.668).contains(&t)=>{
                let mut clerk=Worker::new(DISPATCHER,t);
                clerk.seated=true;
                clerk.gaze=vec2(0.382+0.042*(t*3.8).sin(),0.259);
                clerk.hands=SIDES.map(|side|{
                    let x=0.114*-side+0.031*(t*4.06).cos();
                    Some(Contact{at:vec3(x,0.858+0.019*(t*26.472+side).sin(),0.418),
                        along:vec3(0.,-0.35,1.),inside:Vec3::NEG_Y,grip:0.289})
                });
                Some((office::origin(t)*Transform::from_translation(office::CLERK),clerk))
            }
            Self::Coffee if (23.062..CHARGE).contains(&t)=>{
                let mut clerk=Worker::new(DISPATCHER,t);
                let metres=(t-23.062)*1.215;
                clerk.metres=Some(metres);
                clerk.hands[1]=Some(Contact::grasp(MUG-Vec3::X*0.107,-1.));
                clerk.gaze=vec2(0.526*ramp(t,23.51,24.985),0.081);
                let pos=vec3(19.462+metres*0.064,0.,-5.828+metres);
                Some((Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(0.065)),clerk))
            }
            _=>None,
        }
    }
}

pub(in crate::live::dirtworks::film) fn animate(take:Res<Take>,mut stage:Query<(&Mark,&mut Worker,&mut Transform,&mut Visibility)>){
    for (&mark,mut cast,mut pose,mut show) in &mut stage {
        if let Some((at,person))=mark.sample(take.time){
            show.set_if_neq(Visibility::Inherited);
            pose.set_if_neq(at);
            cast.set_if_neq(person);
        } else {show.set_if_neq(Visibility::Hidden);}
    }
}
