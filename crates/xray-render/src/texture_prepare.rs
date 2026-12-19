//! Backend-independent decoded texture preparation and bounded upload cursor.
//! Worker code only owns CPU-side images; no GPU handles cross the boundary.
use crate::{DrawMode,Texture};
use std::{hash::{Hash,Hasher},sync::Arc};
#[derive(Clone,Copy,Debug,Hash,PartialEq,Eq)]
pub enum MipPolicy{None,Color,AlphaWeighted,Cutout(u8)}
impl MipPolicy{
    pub fn for_material(mode:DrawMode,large:bool,cutout:bool)->Self{
        if !large{return Self::None;}
        match mode{
            DrawMode::Opaque=>Self::Color,
            DrawMode::Cutout(a) if cutout=>Self::Cutout(a),
            DrawMode::Blend(_)|DrawMode::Additive(_)|DrawMode::Multiply=>Self::AlphaWeighted,
            _=>Self::None,
        }
    }
    pub fn levels(self,base:&Texture,budget:usize)->Result<Vec<Texture>,String>{
        match self{
            Self::None=>{base.validate()?;Ok(Vec::new())},
            Self::Color=>crate::mip::chain_budgeted(base,budget),
            Self::AlphaWeighted=>crate::mip::alpha_chain_budgeted(base,budget),
            Self::Cutout(a)=>crate::mip::cutout_chain_budgeted(base,budget,a),
        }
    }
}
/// Process-local cache identity. Not a cryptographic digest or on-disk key.
#[derive(Clone,Copy,Debug,Hash,PartialEq,Eq)]
pub struct TextureKey{pub width:u32,pub height:u32,pub fingerprint:u64,pub policy:MipPolicy}
impl TextureKey{
    pub fn new(t:&Texture,policy:MipPolicy)->Self{
        let mut h=std::collections::hash_map::DefaultHasher::new();
        t.width.hash(&mut h);t.height.hash(&mut h);t.rgba.hash(&mut h);
        Self{width:t.width,height:t.height,fingerprint:h.finish(),policy}
    }
}
pub struct PreparedTexture{base:Arc<Texture>,mips:Vec<Texture>,key:TextureKey,bytes:usize}
impl PreparedTexture{
    pub fn new(base:Arc<Texture>,policy:MipPolicy,budget:usize)->Result<Self,String>{
        base.validate()?;
        if base.rgba.len()>budget{return Err("texture base exceeds preparation budget".into());}
        let key=TextureKey::new(&base,policy);
        let mips=policy.levels(&base,budget-base.rgba.len())?;
        let bytes=mips.iter().fold(base.rgba.len(),|s,t|s.saturating_add(t.rgba.len()));
        if bytes>budget{return Err("texture preparation limit".into());}
        Ok(Self{base,mips,key,bytes})
    }
    pub fn key(&self)->TextureKey{self.key}
    pub fn bytes(&self)->usize{self.bytes}
    pub fn base_bytes(&self)->usize{self.base.rgba.len()}
    pub fn shares_base(&self,source:&Arc<Texture>)->bool{Arc::ptr_eq(&self.base,source)}
    pub fn level_count(&self)->u32{1+self.mips.len() as u32}
    pub fn level(&self,index:u32)->Option<&Texture>{if index==0{Some(&self.base)}else{self.mips.get(index as usize-1)}}
}
/// A cursor never bisects a texel row. The encoder can queue one or more
/// consecutive rows of a level, then continue later without binding a
/// partially initialized image. The final row of odd mips is retained.
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct UploadCursor{level:u32,row:u32}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct UploadSlice{pub level:u32,pub row:u32,pub rows:u32,pub offset:usize,pub bytes:usize}
impl UploadCursor{
    pub fn next(&mut self,texture:&PreparedTexture,budget:usize)->Option<UploadSlice>{
        let t=texture.level(self.level)?;
        let pitch=(t.width as usize).checked_mul(4)?;
        let rows=(budget/pitch).min((t.height-self.row) as usize) as u32;
        if rows==0{return None;}
        let result=UploadSlice{level:self.level,row:self.row,rows,offset:self.row as usize*pitch,bytes:rows as usize*pitch};
        self.row+=rows;
        if self.row==t.height{self.row=0;self.level+=1;}
        Some(result)
    }
    pub fn complete(&self,texture:&PreparedTexture)->bool{self.level>=texture.level_count()}
}
#[cfg(test)]
mod tests{
    use super::*;
    fn image(w:u32,h:u32)->Arc<Texture>{Arc::new(Texture{width:w,height:h,rgba:vec![128;(w*h*4) as usize]})}
    #[test]fn mip_policy_distinguishes_alpha_cutoffs_and_roles(){
        let t=image(5,9);
        assert_ne!(TextureKey::new(&t,MipPolicy::Cutout(32)),TextureKey::new(&t,MipPolicy::Cutout(96)));
        assert_ne!(TextureKey::new(&t,MipPolicy::Color),TextureKey::new(&t,MipPolicy::AlphaWeighted));
        assert_eq!(MipPolicy::for_material(DrawMode::Additive(9),true,true),MipPolicy::AlphaWeighted);
        assert_eq!(MipPolicy::for_material(DrawMode::Water,true,true),MipPolicy::None);
    }
    #[test]fn prepared_image_respects_budget_and_shares_base(){
        let t=image(5,9);let p=PreparedTexture::new(t.clone(),MipPolicy::Color,212).unwrap();
        assert_eq!(p.bytes(),212);assert_eq!(p.level_count(),2);assert!(std::ptr::eq(p.level(0).unwrap(),t.as_ref()));
        assert!(PreparedTexture::new(t,MipPolicy::Color,179).is_err());
    }
    #[test]fn shared_base_identity_is_not_pixel_equality(){let a=image(4,4);let b=image(4,4);let p=PreparedTexture::new(a.clone(),MipPolicy::Color,1024).unwrap();assert!(p.shares_base(&a));assert!(!p.shares_base(&b));assert_eq!(p.base_bytes(),64);}
    #[test]fn rows_cover_every_mip_under_a_small_cap(){
        let p=PreparedTexture::new(image(5,9),MipPolicy::Color,1024).unwrap();
        let mut cursor=UploadCursor::default();let mut sum=0;let mut slices=0;
        assert!(cursor.next(&p,19).is_none());
        while !cursor.complete(&p){let s=cursor.next(&p,41).unwrap();assert!(s.bytes<=41);let t=p.level(s.level).unwrap();assert!(s.offset+s.bytes<=t.rgba.len());sum+=s.bytes;slices+=1;}
        assert_eq!(sum,p.bytes());assert!(slices>p.level_count() as usize);
    }
    #[test]fn malformed_base_and_changed_pixels_fail_identity(){
        let a=image(2,2);let mut b=Texture{width:2,height:2,rgba:a.rgba.clone()};b.rgba[0]^=1;
        assert_ne!(TextureKey::new(&a,MipPolicy::Color),TextureKey::new(&b,MipPolicy::Color));
        b.rgba.pop();assert!(PreparedTexture::new(Arc::new(b),MipPolicy::Color,1024).is_err());
    }
}
