//! Mount the retail UI from the user's existing game, never from bundled assets.
use xray_rust::{render::{Texture,gpu::ui::RetailAssets},ui::retail::{Catalog,expand,parse_atlas,parse_layout},upstream::native::{Installation,decode_texture,MAX_RESOURCE}};
use std::collections::BTreeMap;
pub fn load(install:&Installation,sections:&[String])->RetailAssets{
    let paths=install.ui_paths();
    let mut catalog=Catalog::default();
    let mut failed=0usize;
    let norm=|s:&str|s.replace('/',"\\").to_ascii_lowercase();
    for p in paths.iter().filter(|p|norm(p).starts_with("configs\\ui\\textures_descr\\")&&p.to_ascii_lowercase().ends_with(".xml")).take(256){
        match expand(&norm(p),&mut |p|install.ui_source(p)).and_then(|s|parse_atlas(&s)){
            Ok(rows)=>{for (k,v) in rows{if catalog.sprites.len()<65536{catalog.sprites.entry(k).or_insert(v);}}},
            Err(e)=>{failed+=1;if failed<=8{println!("XRAY_UI_SKIP: {p}: {e}");}}
        }
    }
    let names=["ui_mm_main","ui_mm_main_16","maingame","maingame_16","ui_inventory","ui_inventory_16","actor_menu","actor_menu_16","talk","talk_16","ui_talk","ui_talk_16","ui_mm_opt","ui_mm_opt_16","ui_mm_save_dlg","ui_mm_load_dlg"];
    for name in names{
        let p=format!("configs\\ui\\{name}.xml");
        if !paths.iter().any(|v|norm(v)==p){continue;}
        match expand(&p,&mut |p|install.ui_source(p)).and_then(|s|parse_layout(&p,&s)){
            Ok(layout)=>{println!("XRAY_UI_LAYOUT: {name}; pictures={}; anchors={}; pages={}",layout.pictures.len(),layout.anchors.len(),layout.pages.len());catalog.layouts.insert(name.to_owned(),layout);},
            Err(e)=>{failed+=1;println!("XRAY_UI_SKIP: {p}: {e}");}
        }
    }
    let icon_path="textures\\ui\\ui_item_icons.dds";
    if let Ok(rows)=install.item_icon_cells(sections){
        for (section,[x,y,w,h]) in rows{
            use xray_rust::ui::retail::{Rect,Sprite};
            catalog.sprites.insert(format!("item:{}",section.to_ascii_lowercase()),Sprite{texture:icon_path.into(),rect:Some(Rect{x:(x*50) as f32,y:(y*50) as f32,w:(w*50) as f32,h:(h*50) as f32})});
        }
    }
    let mut images=BTreeMap::new();let mut bytes=0usize;
    let mut wanted=catalog.textures().into_iter().collect::<Vec<_>>();
    // Menu first, then the remaining HUD and panel resources.
    let menu=catalog.layouts.values().filter(|l|l.source.contains("ui_mm_main")).flat_map(|l|l.pictures.iter()).filter_map(|p|catalog.sprite(&p.reference,p.crop).map(|s|s.texture)).collect::<std::collections::BTreeSet<_>>();
    if catalog.sprites.values().any(|s|s.texture==icon_path)&&!wanted.iter().any(|s|s==icon_path){wanted.push(icon_path.to_owned());}
    wanted.sort_by_key(|p|if menu.contains(p){0}else if p==icon_path{1}else{2});
    for path in wanted.into_iter().take(128){
        match install.read(&path,MAX_RESOURCE).and_then(|b|decode_texture(&b,0)){
            Ok(t)=>{
                if t.width.max(t.height)>4096||bytes+t.pixels.len()>64*1024*1024{failed+=1;continue;}
                let image=Texture{width:t.width,height:t.height,rgba:t.pixels};
                if image.validate().is_ok(){bytes+=image.rgba.len();images.insert(path,image);}
            },
            Err(e)=>{failed+=1;if failed<=12{println!("XRAY_UI_TEXTURE_SKIP: {path}: {e}");}}
        }
    }
    println!("XRAY_RETAIL_UI: layouts={}; sprites={}; textures={}; rgba_bytes={bytes}; unresolved={failed}",catalog.layouts.len(),catalog.sprites.len(),images.len());
    RetailAssets{catalog,images}
}
