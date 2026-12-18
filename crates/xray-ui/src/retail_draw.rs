//! Renderer-independent retail drawing geometry. The egui adapter submits
//! textured quads using the existing GPU backend; no second device or atlas.
use crate::retail::Rect;
pub const CONTROL_SPRITES:&[&str]=&["ui_checker","ui_ingame2_checkbox","ui_ingame2_opt_slider_bar","ui_slider","ui_ingame2_opt_slider_box","ui_slider_button","ui_ingame2_button","ui_ingame2_servers_list_button","ui_grid_blank","ui_grid_selected"];
pub const FRAME_PREFIXES:&[&str]=&["ui_ingame2_servers_list_frame","ui_ingame2_empty_frameline","ui_ingame2_opt_slider_bar","ui_ingame2_opt_slider_box","ui_inv_grid","ui_inventory_cell","ui_pda"];
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum TextAlign{Left,Center,Right}
#[derive(Clone,Debug)]
pub struct TextStyle{pub font:Option<String>,pub color:Option<[u8;4]>,pub align:TextAlign,pub caption:Option<String>}
/// Transform a logical rectangle into the fitted screen coordinate space.
pub fn project(canvas:Rect,r:Rect)->Rect{
    crate::core::Canvas{screen:canvas}.project(r)
}
/// A fixed-size edge does not stretch with its center. Narrow destinations
/// proportionally shrink both edges to avoid inverted rectangles.
pub fn strip(rect:Rect,left:f32,right:f32)->[Rect;3]{
    let l=left.max(0.);let r=right.max(0.);let scale=if l+r>rect.w&&l+r>0.{rect.w.max(0.)/(l+r)}else{1.};let l=l*scale;let r=r*scale;
    [Rect{w:l,..rect},Rect{x:rect.x+l,w:(rect.w-l-r).max(0.),..rect},Rect{x:rect.x+rect.w-r,w:r,..rect}]
}
pub fn slider_value(x:f32,left:f32,width:f32,min:f32,max:f32,step:f32)->Option<f32>{
    if ![x,left,width,min,max,step].into_iter().all(f32::is_finite)||width<=0.||max<=min||step<=0.{return None;}
    let v=min+(max-min)*((x-left)/width).clamp(0.,1.);Some((min+((v-min)/step).round()*step).clamp(min,max))
}
pub fn fit_glyph_height(requested:f32,width:f32,advance_at_unit_height:f32)->f32{
    if ![requested,width,advance_at_unit_height].into_iter().all(f32::is_finite)||requested<=0.||width<=0.||advance_at_unit_height<=0.{return 0.;}
    requested.min(width/advance_at_unit_height)
}
/// Check a DDS header before allocating a decoded UI image. The decoder
/// remains responsible for format and payload validation.
pub fn dds_rgba_size(data:&[u8],max_dim:u32,budget:usize)->Result<usize,&'static str>{
    if data.len()<128||&data[..4]!=b"DDS "{return Err("invalid DDS header");}
    let u32_at=|offset:usize|u32::from_le_bytes([data[offset],data[offset+1],data[offset+2],data[offset+3]]);
    if u32_at(4)!=124{return Err("invalid DDS header size");}
    let (width,height)=(u32_at(16),u32_at(12));
    if width==0||height==0||width>max_dim||height>max_dim{return Err("DDS dimensions outside UI limit");}
    let size=(width as usize).checked_mul(height as usize).and_then(|n|n.checked_mul(4)).ok_or("DDS size overflow")?;
    if size>budget{return Err("DDS exceeds remaining UI budget");}
    Ok(size)
}
/// Normalize a real alpha mask or an opaque grayscale font sheet.
/// Do not turn an opaque colored texture into an opaque white rectangle.
pub fn font_mask(rgba:&mut [u8]){
    if rgba.is_empty()||rgba.len()%4!=0{return;}
    let alpha=rgba.chunks_exact(4).any(|p|p[3]!=255);
    if !alpha&&!rgba.chunks_exact(4).all(|p|p[0]==p[1]&&p[1]==p[2]){return;}
    for p in rgba.chunks_exact_mut(4){
        if !alpha{p[3]=p[0];}
        p[0]=255;p[1]=255;p[2]=255;
    }
}
/// Prioritize required small shared resources, then base menu/HUD and panels,
/// before optional sequence frames. Budget stays owned by the loader.
pub fn texture_priority(critical:bool,base:bool,panel:bool,sequence:bool)->u8{
    if critical{0}else if base{1}else if panel{2}else if sequence{3}else{4}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn opaque_font_uses_luminance_as_mask(){
        let mut p=[0,0,0,255,128,128,128,255,255,255,255,255];font_mask(&mut p);
        assert_eq!(p,[255,255,255,0,255,255,255,128,255,255,255,255]);
        let mut p=[40,50,60,100];font_mask(&mut p);assert_eq!(p,[255,255,255,100]);
    }
    #[test]fn required_textures_precede_optional_sequences(){assert!(texture_priority(true,false,false,false)<texture_priority(false,true,false,false));assert!(texture_priority(false,false,true,false)<texture_priority(false,false,false,true));}
    #[test]fn projected_16_9(){assert_eq!(project(Rect{x:20.,y:0.,w:1920.,h:1080.},Rect{x:512.,y:384.,w:100.,h:20.}),Rect{x:980.,y:540.,w:187.5,h:28.125});}
    #[test]fn strip_small_destination(){let r=strip(Rect{x:0.,y:0.,w:10.,h:4.},8.,12.);assert_eq!(r[0].w,4.);assert!(r[1].w.abs()<0.0001);assert!((r[2].x-4.).abs()<0.0001);}
    #[test]fn slider_clamps_and_snaps(){assert_eq!(slider_value(52.,0.,100.,0.,1.,0.1),Some(0.5));assert_eq!(slider_value(200.,0.,100.,0.,1.,0.1),Some(1.));assert!(slider_value(0.,0.,0.,0.,1.,0.1).is_none());}
    #[test]fn text_fits_width(){assert_eq!(fit_glyph_height(24.,80.,5.),16.);}
}

#[cfg(test)]
mod dds_budget_tests{
    use super::*;
    fn header(w:u32,h:u32)->[u8;128]{
        let mut b=[0;128];b[..4].copy_from_slice(b"DDS ");b[4..8].copy_from_slice(&124u32.to_le_bytes());
        b[12..16].copy_from_slice(&h.to_le_bytes());b[16..20].copy_from_slice(&w.to_le_bytes());b
    }
    #[test]fn rejects_before_decode(){
        assert_eq!(dds_rgba_size(&header(32,16),4096,2048),Ok(2048));
        assert!(dds_rgba_size(&header(32,16),4096,2047).is_err());
        assert!(dds_rgba_size(&header(u32::MAX,1),4096,usize::MAX).is_err());
        assert!(dds_rgba_size(&[0;16],4096,2048).is_err());
    }
}
