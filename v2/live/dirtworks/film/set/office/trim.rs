use super::*;

pub(super) const AIR:Vec3=vec3(-3.507,2.087,0.737);

pub(super) fn stairs()->Block {
    let mut b=Block::default();
    let x=-2.316;
    let f=&mut b.walls;
    for i in 0..4{
        let z=1.846+0.284*i as f32;
        let y=0.626-0.165*i as f32;
        f.block([x,y,z],[1.414,0.079,0.289],0xb97e49);
        f.block([x,y-0.077,z+0.098],[1.391,0.144,0.039],WOOD);
        for s in SIDES {
            b.fixtures.post(x+s*0.532,z,y+0.038,y+0.044,0.019,STEEL);
        }
    }
    for s in SIDES {
        let top=vec3(x+s*0.628,0.503,1.684);
        let foot=vec3(top.x,0.056,2.716);
        plank(f,top,foot,0.103,0.175,WOOD);
        for p in [top,foot] {
            f.block([p.x,(p.y+1.)*0.5,p.z],[0.086,p.y+1.,0.088],0xa87243);
        }
        for y in [0.587,1.] {
            plank(f,top+Vec3::Y*y,foot+Vec3::Y*y,0.079,0.072,0xc98a4e);
        }
    }
    b
}

pub(super) fn cooler()->Block {
    let mut b=Block::default();
    let f=&mut b.fixtures;
    f.block(AIR.to_array(),[0.512,0.64,0.813],WHITE);
    f.block((AIR-Vec3::X*0.261).to_array(),[0.025,0.523,0.641],INK);
    for i in -4..=4 {
        f.block((AIR+vec3(-0.284,0.054*i as f32,0.)).to_array(),[0.033,0.022,0.681],TIN);
        f.block((AIR+vec3(-0.08,0.054*i as f32,0.412)).to_array(),[0.291,0.028,0.021],STEEL);
    }
    f.block((AIR+vec3(0.149,0.147,0.413)).to_array(),[0.108,0.143,0.012],0xb54021);
    b
}

pub(super) fn desk()->Block {
    let mut b=Block::default();
    let f=&mut b.fixtures;
    let p=|x,y,z|(CLERK+vec3(x,y,z)).to_array();
    f.block(p(0.,0.734,0.611),[2.243,0.087,0.788],WOOD);
    f.block(p(0.,0.728,1.013),[2.247,0.083,0.032],WHITE);
    for x in [-0.941,0.941] {f.block(p(x,0.361,0.61),[0.122,0.733,0.701],TEAL);}
    f.block(p(0.,0.803,0.461),[0.541,0.036,0.178],INK);
    f.block(p(0.574,1.119,0.776),[0.672,0.402,0.077],INK);
    f.block(p(0.574,0.944,0.815),[0.104,0.341,0.088],STEEL);
    f.block(p(0.574,0.801,0.796),[0.381,0.045,0.247],STEEL);
    b.windows.block(p(0.574,1.12,0.724),[0.627,0.368,0.036],0xbbe8fe);
    for i in 0..6{
        let pos=vec3(-0.779,0.798+i as f32*0.024,0.617);
        f.add(Cuboid::default().into(),CLERK+pos,vec3(0.251,0.023,0.342),
            Quat::from_rotation_y(i as f32*0.113),if i%3==2{0xe7b457}else{WHITE});
    }
    let mug=CLERK+vec3(-0.423,0.779,0.561);
    f.post(mug.x,mug.z,mug.y,mug.y+0.12,0.061,GOLD);
    f.post(mug.x,mug.z,mug.y+0.119,mug.y+0.122,0.052,0x482019);
    b
}

pub(super) fn chair()->Block {
    let mut b=Block::default();
    let f=&mut b.fixtures;
    let p=|x,y,z|CLERK+vec3(x,y,z);
    for i in 0..5 {
        let yaw=Quat::from_rotation_y(i as f32*TAU/5.);
        let end=p(0.,0.095,0.)+yaw*Vec3::Z*0.323;
        f.rod(p(0.,0.157,0.),end,0.027,TIN);
        for s in SIDES {
            let spindle=end+vec3(0.,-0.047,0.)+yaw*Vec3::X*0.019*s;
            f.rod(spindle,spindle+yaw*Vec3::X*0.018*s,0.049,INK);
        }
    }
    f.rod(p(0.,0.127,0.),p(0.,0.414,0.),0.045,STEEL);
    f.rod(p(0.,0.324,0.),p(0.,0.478,0.),0.036,TIN);
    f.block(p(0.,0.441,0.).to_array(),[0.534,0.109,0.499],INK);
    f.block(p(0.,0.843,-0.253).to_array(),[0.534,0.713,0.096],INK);
    f.block(p(0.,0.841,-0.196).to_array(),[0.473,0.635,0.042],0x37494d);
    for s in SIDES{
        f.rod(p(0.253*s,0.421,0.),p(0.301*s,0.697,0.),0.022,TIN);
        f.block(p(0.299*s,0.716,0.).to_array(),[0.069,0.049,0.381],INK);
    }
    b
}
