//! One cue sheet drives the edit and performance. Keys within each
//! line are relative frame offsets at 30 Hz and tenths of a full pose.
use super::*;
use std::sync::OnceLock;

type Line=(u16,u16,String,Vec<(u16,u8,u8)>);
fn script(french:bool)->&'static [Line] {
    static EN:OnceLock<Vec<Line>>=OnceLock::new();
    static FR:OnceLock<Vec<Line>>=OnceLock::new();
    let (cache,script)=if french {
        (&FR,include_str!("dialogue.fr-CA.json"))
    }else{(&EN,include_str!("dialogue.json"))};
    cache.get_or_init(||serde_json::from_str(script).expect("Dirtworks dialogue"))
}

pub(in crate::live) fn speak(t:f32)->[f32;2] {
    sample(t,super::super::french())
}

fn sample(t:f32,french:bool)->[f32;2] {
    let at=t*30.;
    let Some((start,end,_,keys))=script(french).iter().find(|(a,b,..)|at>=f32::from(*a)&&at<f32::from(*b)) else {
        return [0.;2];
    };
    let local=at-f32::from(*start);
    let mut prev=(0.,Vec2::ZERO);
    for (frame,open,round) in keys.iter().copied().chain([(end-start,0,0)]) {
        let next=vec2(f32::from(open),f32::from(round))*0.1;
        if local<=f32::from(frame) {
            return prev.1.lerp(next,ramp(local,prev.0,f32::from(frame))).to_array();
        }
        prev=(f32::from(frame),next);
    }
    [0.;2]
}

#[cfg(test)]
#[test]
fn performance_stays_inside_the_subtitle_and_blend_limits() {
    for french in [false,true]{
    let mut last=0;
    for (start,end,text,keys) in script(french) {
        assert!(keys.len()>5);
        assert!(*start>=last && start<end && *end<=900 && !text.is_empty());
        let mut beat=0;
        for &(key,open,round) in keys {
            assert!(key>beat && key<end-start && open+round<=10);
            beat=key;
        }
        last=*end;
    }
    for i in 0..900*8 {
        let [a,b]=sample(i as f32/240.,french);
        assert!(a>=0. && b>=0. && a+b<=1.00001);
    }
    for t in [0.,5.,7.591,22.5,24.5,28.68,30.] {assert_eq!(sample(t,french),[0.,0.]);}
    }
    assert!((140..600).any(|i|sample(i as f32/60.,false)!=sample(i as f32/60.,true)));
}
