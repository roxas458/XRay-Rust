//! Mount the retail UI from the user's existing game, never from bundled assets.
use xray_rust::{render::{Texture,gpu::ui::RetailAssets},ui::retail::{Catalog,expand,parse_atlas,parse_layout_with_colors},upstream::native::{Installation,decode_texture,MAX_RESOURCE}};
use std::collections::BTreeMap;
pub fn load(install:&Installation,sections:&[String],level:&str,menu_only:bool)->RetailAssets{
    let paths=install.ui_paths();
    let mounted=install.mounted_paths();
    let index=xray_rust::ui::retail::ResourceIndex::new(&mounted);
    let mut catalog=Catalog::default();
    let mut failed=0usize;
    let norm=|s:&str|s.replace('/',"\\").to_ascii_lowercase();
    let atlas_files=paths.iter().filter(|p|{
        let n=norm(p);n.starts_with("configs\\ui\\")&&n.ends_with(".xml")&&(n.contains("textures_descr")||n.contains("texture_descr")||n.contains("ui_textures"))
    }).take(512).collect::<Vec<_>>();
    println!("XRAY_UI_ATLAS: files={}",atlas_files.len());
    for p in atlas_files{
        match expand(&norm(p),&mut |p|install.ui_source(p)).and_then(|s|parse_atlas(&s)){
            Ok(rows)=>{println!("XRAY_UI_ATLAS_FILE: {p}; sprites={}",rows.len());for (k,v) in rows{if catalog.sprites.len()<65536{let available=|p:&str|index.ui_texture(p).is_some()||index.exact(p).is_some();match catalog.sprites.entry(k){std::collections::btree_map::Entry::Vacant(e)=>{e.insert(v);},std::collections::btree_map::Entry::Occupied(mut e)=>{if !available(&e.get().texture)&&available(&v.texture){e.insert(v);}}}}}},
            Err(e)=>{failed+=1;if failed<=8{println!("XRAY_UI_SKIP: {p}: {e}");}}
        }
    }
    let colors=expand("configs\\ui\\color_defs.xml",&mut |p|install.ui_source(p)).and_then(|s|xray_rust::ui::retail::parse_color_defs(&s)).unwrap_or_default();
    println!("XRAY_UI_COLOR_DEFS: {}",colors.len());
    let names=["ui_mm_main","ui_mm_main_16","maingame","maingame_16","zone_map","zone_map_16","ui_inventory","ui_inventory_16","actor_menu","actor_menu_16","talk","talk_16","ui_talk","ui_talk_16","ui_mm_opt","ui_mm_opt_16","ui_mm_save_dlg","ui_mm_save_dlg_16","ui_mm_load_dlg","ui_mm_load_dlg_16","pda","pda_16","pda_wnd","pda_wnd_16","pda_tasks","pda_tasks_16","pda_map","pda_map_16","map_wnd","map_wnd_16","ui_cursor","ui_cursor_16","ui_mm_loading","ui_mm_loading_16","loading","loading_16","load_screen","load_screen_16"];
    for name in names{
        if menu_only&&!name.starts_with("ui_mm")&&!name.contains("loading")&&!name.contains("load_screen")&&!name.starts_with("ui_cursor"){continue;}
        let p=format!("configs\\ui\\{name}.xml");
        if !paths.iter().any(|v|norm(v)==p){continue;}
        match expand(&p,&mut |p|install.ui_source(p)).and_then(|s|parse_layout_with_colors(&p,&s,&colors)){
            Ok(layout)=>{if name.starts_with("ui_mm_main")&&catalog.menu_sounds.is_empty(){if let Ok(source)=expand(&p,&mut |p|install.ui_source(p)){if let Ok((music,click))=xray_rust::ui::retail::menu_audio(&source){catalog.menu_sounds=music;catalog.click_sound=click;}}}if name.starts_with("actor_menu"){if let Ok(source)=expand(&p,&mut |p|install.ui_source(p)){if let Ok(sounds)=xray_rust::ui::retail::action_sounds(&source){for (k,v) in sounds{catalog.action_sounds.entry(k).or_insert(v);}}}}println!("XRAY_UI_LAYOUT: {name}; pictures={}; anchors={}; pages={}",layout.pictures.len(),layout.anchors.len(),layout.pages.len());catalog.layouts.insert(name.to_owned(),layout);},
            Err(e)=>{failed+=1;println!("XRAY_UI_SKIP: {p}: {e}");}
        }
    }
    // Some releases place shared menu resources in a separate UI XML.
    if catalog.menu_sounds.is_empty()||catalog.click_sound.is_none(){
        for p in paths.iter().filter(|p|{let n=norm(p);n.ends_with(".xml")&&(n.contains("menu_sound")||n.contains("ui_mm")||n.contains("main_menu"))}).take(64){
            if let Ok((music,click))=expand(&norm(p),&mut |p|install.ui_source(p)).and_then(|s|xray_rust::ui::retail::menu_audio(&s)){
                if catalog.menu_sounds.is_empty(){catalog.menu_sounds=music;}
                if catalog.click_sound.is_none(){catalog.click_sound=click;}
                if !catalog.menu_sounds.is_empty()&&catalog.click_sound.is_some(){break;}
            }
        }
    }
    println!("XRAY_UI_STAGE: item_icons");
    let icon_path=["textures\\ui\\ui_icon_equipment.dds","textures\\ui\\ui_item_icons.dds"].into_iter().find(|p|index.ui_texture(p).is_some()||install.resolve_ui_texture(p).is_ok()).unwrap_or("textures\\ui\\ui_icon_equipment.dds");
    println!("XRAY_UI_ITEM_ATLAS: {icon_path}");
    if !menu_only{if let Ok(rows)=install.item_icon_cells(sections){
        for (section,[x,y,w,h]) in rows{
            use xray_rust::ui::retail::{Rect,Sprite};
            if w==0||h==0{continue;}
            // Convert before multiplication: malformed grid metadata must not overflow.
            catalog.sprites.insert(format!("item:{}",section.to_ascii_lowercase()),Sprite{texture:icon_path.into(),rect:Some(Rect{x:x as f32*50.,y:y as f32*50.,w:w as f32*50.,h:h as f32*50.})});
        }
    }}
    println!("XRAY_UI_STAGE: mounted_paths");
    println!("XRAY_UI_MOUNT: textures={}; ui_dds={}",mounted.iter().filter(|p|norm(p).ends_with(".dds")).count(),mounted.iter().filter(|p|norm(p).starts_with("textures\\ui\\")&&norm(p).ends_with(".dds")).count());
    println!("XRAY_UI_STAGE: bitmap_font");
    // Resolve only the declared menu font, no fabricated glyphs.
    let mut font_names=catalog.layouts.values().flat_map(|l|l.font.iter().chain(l.page_styles.values().filter_map(|s|s.font.as_ref())).chain(l.text_styles.values().filter_map(|s|s.font.as_ref()))).cloned().collect::<std::collections::BTreeSet<_>>();
    if catalog.layouts.contains_key("ui_mm_opt")||catalog.layouts.contains_key("ui_mm_opt_16"){font_names.extend(["letterica16".to_owned(),"letterica18".to_owned(),"graffiti32".to_owned()]);}
    if !menu_only{font_names.extend(["letterica16".to_owned(),"graffiti22".to_owned()]);}
    for font in font_names.iter().take(16){
        let alias=install.font_texture(font).unwrap_or_else(|_|font.clone());
        let alias=norm(&alias);
        println!("XRAY_UI_FONT: {font}; texture={alias}");
        let mut best=None;
        for ini in index.font_candidates(font,&alias){
            let path=ini[..ini.len()-4].to_owned()+".dds";
            if index.exact(&path).is_none()&&index.ui_texture(&path).is_none()&&install.resolve_ui_texture(&path).is_err(){continue;}
            let Ok(source)=install.read(&ini,2*1024*1024)else{continue;};
            // Font metadata is ASCII in most releases; decode legacy text with
            // the same engine XML text decoder rather than rejecting non-UTF8 comments.
            let source=if source.starts_with(&[0xff,0xfe])||source.starts_with(&[0xfe,0xff]){
                let little=source[0]==0xff;
                String::from_utf16_lossy(&source[2..].chunks_exact(2).map(|p|if little{u16::from_le_bytes([p[0],p[1]])}else{u16::from_be_bytes([p[0],p[1]])}).collect::<Vec<_>>())
            }else{String::from_utf8_lossy(&source).into_owned()};
            match xray_rust::ui::retail::bitmap_font(norm(&path),&source){
                Ok(parsed)=>{
                    let score=parsed.glyphs.keys().filter(|c|c.is_ascii_alphabetic()||('А'..='я').contains(c)).count();
                    let stem=norm(&ini);let native=!stem.ends_with("_cent.ini")&&!stem.ends_with("_west.ini");
                    let rank=(native,score,stem.contains("_1024"));
                    if best.as_ref().is_none_or(|(old,_)|rank>*old){best=Some((rank,parsed));}
                }
                Err(e)=>println!("XRAY_UI_FONT_SKIP: {ini}: {e}")
            }
        }
        if let Some(((native,score,_),parsed))=best{
            println!("XRAY_UI_FONT_VARIANT: {font}; native_cyrillic_sheet={native}");
            println!("XRAY_UI_FONT_READY: {font}; texture={}; alphabet_glyphs={score}",parsed.texture);
            if catalog.menu_font.is_none()||catalog.layouts.get("ui_mm_main").and_then(|l|l.font.as_ref())==Some(font){catalog.menu_font=Some(parsed.clone());}
            catalog.fonts.insert(font.clone(),parsed);
        }else{println!("XRAY_UI_FONT_MISSING: {font}; alias={alias}");}
    }
    println!("XRAY_UI_STAGE: cursor");
    let cursor="textures\\ui\\ui_ani_cursor.dds";
    let authored_cursor=catalog.layouts.iter().filter(|(k,_)|k.starts_with("ui_cursor")).flat_map(|(_,l)|l.pictures.iter()).find_map(|p|catalog.sprite(&p.reference,p.crop).filter(|s|index.exact(&s.texture).is_some()||index.ui_texture(&s.texture).is_some()));
    if let Some(sprite)=authored_cursor{catalog.sprites.insert("retail_cursor".into(),sprite);}
    else if index.ui_texture(cursor).is_some()||install.resolve_ui_texture(cursor).is_ok(){
        catalog.sprites.insert("retail_cursor".into(),xray_rust::ui::retail::Sprite{texture:cursor.into(),rect:Some(xray_rust::ui::retail::Rect{x:0.,y:0.,w:40.,h:40.})});
    }
    println!("XRAY_UI_STAGE: map");
    if !menu_only{match install.level_map_resource(level){Ok((texture,bounds))=>{println!("XRAY_UI_MAP_READY: {level}; {texture}; {bounds:?}");catalog.map=Some(xray_rust::ui::retail::MapImage{texture:norm(&texture),bounds});},Err(e)=>println!("XRAY_UI_MAP_MISSING: {level}: {e}")}catalog.global_map=install.global_map_texture().ok().map(|p|norm(&p));}
    println!("XRAY_UI_STAGE: video_discovery");
    let mut videos=BTreeMap::new();
    // Match video by the same texture reference in an authored menu picture.
    let candidates=catalog.layouts.values().filter(|l|l.source.contains("ui_mm_"))
        .flat_map(|l|l.pictures.iter().map(move |p|(!l.source.contains("ui_mm_main"),p)))
        .filter_map(|(secondary,p)|{
        let mut path=catalog.sprite(&p.reference,p.crop).map(|s|s.texture).unwrap_or_else(||{
            let path=norm(&p.reference);
            if path.starts_with("textures\\"){path}else{format!("textures\\{path}")}
        });
        if path.ends_with(".dds"){path.truncate(path.len()-4);}
        if !path.ends_with(".ogm"){path.push_str(".ogm");}
        let actual=index.exact(&path)?;
        Some(((secondary,p.reference.clone()),actual.to_owned()))
    }).collect::<BTreeMap<_,_>>();
    let disabled=std::env::var("XRAY_DISABLE_MENU_VIDEO").as_deref()==Ok("1");
    if disabled{println!("XRAY_MENU_VIDEO: disabled by XRAY_DISABLE_MENU_VIDEO");}
    let mut video_bytes=0usize;
    for ((_,picture),path) in candidates.into_iter().filter(|_|!disabled){
        if videos.len()>=4{break;}
        if videos.contains_key(&picture){continue;}
        println!("XRAY_UI_STAGE: video_open; {path}");
        let Ok(bytes)=install.read(&path,32*1024*1024)else{continue;};
        if video_bytes.saturating_add(bytes.len())>32*1024*1024{continue;}
        let size=bytes.len();
        use xray_rust::ui::video::{NativeVideo,MenuVideo};
        match NativeVideo::open(bytes.clone()){
            Ok(v)=>{println!("XRAY_MENU_VIDEO: {picture}; native Theora {}x{} {:.2} fps",v.width,v.height,v.fps);videos.insert(picture,MenuVideo::Native(v));video_bytes+=size;},
            Err(e)=>{
                println!("XRAY_MENU_VIDEO_NATIVE_SKIP: {picture}: {e}");
                // Keep the optional buffered FFmpeg fallback to at most one clip.
                if videos.is_empty(){if let Some(exe)=std::env::var_os("XRAY_FFMPEG"){
                    if let Ok(clip)=xray_rust::ui::video::decode_preview(std::path::Path::new(&exe),bytes){videos.insert(picture,MenuVideo::Preview(clip));video_bytes+=size;}
                }}
            }
        }
    }
    println!("XRAY_MENU_VIDEOS: streams={}; compressed_bytes={video_bytes}",videos.len());
    println!("XRAY_UI_STAGE: dds_textures");
    let mut images=BTreeMap::new();let mut bytes=0usize;
    // Keep pause/menu art resident alongside the HUD; the old 64 MiB combined
    // cap discarded the menu background after the deferred world load.
    let ui_budget:usize=if menu_only{64}else{96}*1024*1024;
    let mut wanted=catalog.textures().into_iter().collect::<Vec<_>>();
    // Menu first, then the remaining HUD and panel resources.
    let mut menu=catalog.layouts.values().filter(|l|l.source.contains("ui_mm_main")).flat_map(|l|l.pictures.iter()).filter_map(|p|catalog.sprite(&p.reference,p.crop).map(|s|s.texture)).collect::<std::collections::BTreeSet<_>>();
    menu.extend(catalog.fonts.values().map(|f|f.texture.clone()));
    if let Some(cursor)=catalog.sprites.get("retail_cursor"){menu.insert(cursor.texture.clone());}
    if catalog.sprites.values().any(|s|s.texture==icon_path)&&!wanted.iter().any(|s|s==icon_path){wanted.push(icon_path.to_owned());}
    for extra in [catalog.menu_font.as_ref().map(|f|f.texture.clone()),catalog.map.as_ref().map(|m|m.texture.clone()),catalog.global_map.clone(),catalog.sprites.get("retail_cursor").map(|s|s.texture.clone())].into_iter().flatten(){
        if !wanted.contains(&extra){wanted.push(extra);}
    }
    for font in catalog.fonts.values(){if !wanted.contains(&font.texture){wanted.push(font.texture.clone());}}
    let mut essential=catalog.fonts.values().map(|f|f.texture.clone()).collect::<std::collections::BTreeSet<_>>();
    for (key,sp) in &catalog.sprites{if xray_rust::ui::retail_draw::CONTROL_SPRITES.iter().any(|base|key==*base||key.starts_with(&format!("{base}_"))){essential.insert(sp.texture.clone());}}
    essential.extend(catalog.map.iter().map(|m|m.texture.clone()));essential.extend(catalog.global_map.iter().cloned());
    if !menu_only{essential.insert(icon_path.to_owned());essential.extend(catalog.layouts.values().filter(|l|l.source.contains("maingame")||l.source.contains("zone_map")||l.source.contains("actor_menu")).flat_map(|l|l.pictures.iter()).filter_map(|p|catalog.sprite(&p.reference,p.crop).map(|s|s.texture)));}
    // Prioritize locally mounted gameplay map/icon data ahead of optional fonts and menu art.
    // The byte budget remains unchanged.
    let mut gameplay=std::collections::BTreeSet::new();
    if let Some(m)=&catalog.map{gameplay.insert(m.texture.clone());}
    if !menu_only{gameplay.insert(icon_path.to_owned());}
    // Reserve ordering for core UI data before optional animated decoration.
    let mut critical=catalog.fonts.values().map(|f|f.texture.clone()).collect::<std::collections::BTreeSet<_>>();
    if let Some(s)=catalog.sprites.get("retail_cursor"){critical.insert(s.texture.clone());}
    if let Some(m)=&catalog.map{critical.insert(m.texture.clone());}
    if !menu_only{critical.insert(icon_path.to_owned());}
    let hud=catalog.layouts.values().filter(|l|l.source.contains("maingame")||l.source.contains("zone_map")).flat_map(|l|l.pictures.iter()).filter_map(|p|catalog.sprite(&p.reference,p.crop).map(|s|s.texture)).collect::<std::collections::BTreeSet<_>>();
    wanted.sort_by_key(|p|(!gameplay.contains(p),xray_rust::ui::retail_draw::texture_priority(critical.contains(p),menu.contains(p)||hud.contains(p),essential.contains(p),false)));
    let mut seq_frames=std::collections::BTreeSet::new();
    for path in wanted.clone().into_iter().take(128){
        let seq=format!("{}.seq",path.trim_end_matches(".dds"));
        let Some(actual)=index.exact(&seq)else{continue;};
        let parsed=install.read(actual,128*1024).and_then(|b|String::from_utf8(b).map_err(|e|e.to_string())).and_then(|s|xray_rust::ui::retail::Sequence::parse(&s));
        match parsed{Ok(s)=>{if seq_frames.len()+s.frames.len()>128{continue;}seq_frames.extend(s.frames.iter().cloned());println!("XRAY_UI_SEQ: {path}; frames={}; fps={}",s.frames.len(),s.fps);catalog.sequences.insert(path,s);},Err(e)=>println!("XRAY_UI_SEQ_SKIP: {seq}: {e}")}
    }
    for frame in &seq_frames{if !wanted.contains(frame){wanted.push(frame.clone());}}
    wanted.sort_by_key(|p|(!gameplay.contains(p),xray_rust::ui::retail_draw::texture_priority(critical.contains(p),menu.contains(p)||hud.contains(p),essential.contains(p),seq_frames.contains(p))));
    for path in wanted.into_iter().take(128){
        let actual=index.exact(&path).or_else(||index.ui_texture(&path)).map(str::to_owned).or_else(||install.resolve_ui_texture(&path).ok());
        let Some(actual)=actual else{
            // A video reference is not expected to have a separate DDS.
            if index.exact(&format!("{}.ogm",path.trim_end_matches(".dds"))).is_none(){failed+=1;if failed<=20{println!("XRAY_UI_TEXTURE_SKIP: {path}: unresolved mounted DDS");}}
            continue;
        };
        match install.read(&actual,MAX_RESOURCE).and_then(|b|{
            xray_rust::ui::retail_draw::dds_rgba_size(&b,4096,ui_budget.saturating_sub(bytes)).map_err(|e|e.to_owned())?;
            decode_texture(&b,0)
        }){
            Ok(t)=>{
                if t.width.max(t.height)>4096||bytes.saturating_add(t.pixels.len())>ui_budget{failed+=1;println!("XRAY_UI_TEXTURE_BUDGET_SKIP: {path}; {}x{}; bytes={}",t.width,t.height,t.pixels.len());continue;}
                let mut rgba=t.pixels;
                // The original font shader uses the alpha channel as the glyph mask.
                if catalog.fonts.values().any(|f|f.texture==path){xray_rust::ui::retail_draw::font_mask(&mut rgba);}
                let image=Texture{width:t.width,height:t.height,rgba};
                if image.validate().is_ok(){bytes+=image.rgba.len();println!("XRAY_UI_TEXTURE: {path} -> {actual}; {}x{}",image.width,image.height);images.insert(path,image);}
            },
            Err(e)=>{failed+=1;if failed<=12{println!("XRAY_UI_TEXTURE_SKIP: {path}: {e}");}}
        }
    }
    let before=catalog.sequences.len();
    catalog.sequences.retain(|_,s|s.frames.iter().all(|p|images.contains_key(p)));
    println!("XRAY_UI_RESOURCE_PRIORITY: critical_ready={}/{}; hud_ready={}/{}; menu_ready={}/{}; complete_sequences={}/{}",critical.iter().filter(|p|images.contains_key(*p)).count(),critical.len(),hud.iter().filter(|p|images.contains_key(*p)).count(),hud.len(),menu.iter().filter(|p|images.contains_key(*p)).count(),menu.len(),catalog.sequences.len(),before);
    let validate_font=|font:&mut xray_rust::ui::retail::BitmapFont|{
        let Some(t)=images.get(&font.texture)else{return false;};
        font.glyphs.retain(|_,rect|xray_rust::ui::retail::uv(Some(*rect),t.width,t.height).is_some());
        !font.glyphs.is_empty()
    };
    catalog.fonts.retain(|_,font|validate_font(font));
    if !catalog.menu_font.as_mut().is_some_and(validate_font){catalog.menu_font=catalog.fonts.values().next().cloned();}
    if catalog.map.as_ref().is_some_and(|map|!images.contains_key(&map.texture)){println!("XRAY_UI_MAP_NOT_UPLOADED");catalog.map=None;}
    if catalog.global_map.as_ref().is_some_and(|map|!images.contains_key(map)){catalog.global_map=None;}
    let items=catalog.sprites.iter().filter(|(k,_)|k.starts_with("item:")).count();
    let icons=catalog.sprites.iter().filter(|(k,sp)|k.starts_with("item:")&&images.get(&sp.texture).is_some_and(|t|xray_rust::ui::retail::uv(sp.rect,t.width,t.height).is_some())).count();
    println!("XRAY_UI_GAMEPLAY_RESOURCES: map={}; item_icons={icons}/{items}",catalog.map.is_some());
    println!("XRAY_UI_SEQ_READY: {}",catalog.sequences.len());
    println!("XRAY_RETAIL_UI: layouts={}; sprites={}; textures={}; rgba_bytes={bytes}; unresolved={failed}",catalog.layouts.len(),catalog.sprites.len(),images.len());
    println!("XRAY_UI_STAGE: menu_audio");
    let mut audio=xray_rust::audio::Bank::new(xray_rust::audio::MENU_BANK_BYTES);
    let mut music=None;
    println!("XRAY_MENU_SOUND_REFS: music={}; click={}",catalog.menu_sounds.len(),catalog.click_sound.as_deref().unwrap_or("-"));
    for key in &catalog.menu_sounds{
        match install.cache_menu_music(&mut audio,key){Ok(())=>{music=Some(key.clone());break;},Err(e)=>println!("XRAY_MENU_SOUND_SKIP: {key}: {e}")}
    }
    let click=catalog.click_sound.clone().filter(|k|match install.cache_sound(&mut audio,k){Ok(())=>true,Err(e)=>{println!("XRAY_MENU_SOUND_SKIP: {k}: {e}");false}});
    catalog.action_sounds.retain(|_,key|install.cache_sound(&mut audio,key).is_ok());
    let resolved=catalog.layouts.values().flat_map(|l|&l.pictures).filter(|p|catalog.sprite(&p.reference,p.crop).is_some_and(|sp|images.get(&sp.texture).is_some_and(|t|xray_rust::ui::retail::uv(sp.rect,t.width,t.height).is_some())||videos.contains_key(&p.reference))).count();
    let pictures=catalog.layouts.values().map(|l|l.pictures.len()).sum::<usize>();
    println!("XRAY_UI_BUDGET: decoded_rgba_bytes={bytes}; limit_bytes={}; texture_count={}; resolved_pictures={resolved}/{pictures}; audio_bytes={}; inventory_sounds={}",ui_budget,images.len(),audio.bytes(),catalog.action_sounds.len());
    println!("XRAY_MENU_MEDIA: bitmap_font={}; map={}; music={}; click={}; audio_bytes={}",catalog.menu_font.is_some(),catalog.map.is_some(),music.is_some(),click.is_some(),audio.bytes());
    RetailAssets{catalog,images,audio,music,click,videos}
}
