//! Bounded color mip generation. Filter diffuse RGB in linear light and
//! keep alpha linear. Cutout and transparent textures do not use this path.
use crate::Texture;
pub fn cost(w:u32,h:u32)->usize{
    let (mut w,mut h)=(w,h);let mut sum=0usize;
    while w>1||h>1{w=(w/2).max(1);h=(h/2).max(1);sum=sum.saturating_add(w as usize*h as usize*4);}
    sum
}
pub fn chain(base:&Texture)->Result<Vec<Texture>,String>{
    base.validate()?;
    let linear:[f32;256]=std::array::from_fn(|i|{let v=i as f32/255.;if v<=0.04045{v/12.92}else{((v+0.055)/1.055).powf(2.4)}});
    let encode:[u8;4096]=std::array::from_fn(|i|{let v=i as f32/4095.;let s=if v<=0.0031308{12.92*v}else{1.055*v.powf(1./2.4)-0.055};(s.clamp(0.,1.)*255.).round() as u8});
    let mut levels:Vec<Texture>=Vec::new();
    loop{
        let p=levels.last().unwrap_or(base);
        if p.width==1&&p.height==1{break;}
        let w=(p.width/2).max(1);let h=(p.height/2).max(1);
        let mut rgba=Vec::with_capacity((w*h*4) as usize);
        for y in 0..h{for x in 0..w{
            let x0=x*p.width/w;let x1=(x+1)*p.width/w;
            let y0=y*p.height/h;let y1=(y+1)*p.height/h;
            let mut s=[0.0_f32;4];let count=((x1-x0)*(y1-y0)) as f32;
            for yy in y0..y1{for xx in x0..x1{
                let i=((yy*p.width+xx)*4) as usize;
                for k in 0..3{s[k]+=linear[p.rgba[i+k] as usize];}
                s[3]+=f32::from(p.rgba[i+3]);
            }}
            for v in &s[..3]{rgba.push(encode[((v/count).clamp(0.,1.)*4095.).round() as usize]);}
            rgba.push((s[3]/count).round() as u8);
        }}
        levels.push(Texture{width:w,height:h,rgba});
    }
    Ok(levels)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn linear_color_average(){
        let t=Texture{width:2,height:1,rgba:vec![0,0,0,0,255,255,255,255]};
        let l=chain(&t).unwrap();assert_eq!(l.len(),1);assert!((i32::from(l[0].rgba[0])-188).abs()<=1);assert_eq!(l[0].rgba[3],128);
    }
    #[test]fn odd_sizes_include_final_texels(){
        let t=Texture{width:3,height:5,rgba:vec![255;60]};
        let l=chain(&t).unwrap();assert_eq!((l[0].width,l[0].height),(1,2));assert_eq!((l[1].width,l[1].height),(1,1));
        assert_eq!(l.iter().map(|t|t.rgba.len()).sum::<usize>(),cost(3,5));
    }
}
