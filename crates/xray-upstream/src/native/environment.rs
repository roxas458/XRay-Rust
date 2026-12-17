use super::{Installation,err};
use xrf_vfs::XrayAssetType;
use xrf_environment::{EnvironmentReader,WeatherDescriptor,AmbientKey,SoundChannelKey};
use xrf_engine_target::XrayEngine;
use xrf_ltx_project::{LtxProject,LtxProjectOptions};
use xray_audio::{weather::{Cycle,Keyframe},decode,MAX_OGG,Bank};

impl Installation{
    pub fn sound_paths(&self)->Vec<String>{
        let mut paths=self.search.list_assets(XrayAssetType::Ogg).iter().map(|a|a.get_logical_path().as_str().to_owned()).collect::<Vec<_>>();
        paths.sort();paths.dedup();paths
    }
    pub fn sound_bytes(&self,reference:&str)->Result<Vec<u8>,String>{
        let input=reference.trim().trim_matches('"').replace('/',"\\");
        if input.is_empty()||input.contains(':')||input.split('\\').any(|v|matches!(v,""|"."|"..")){return Err("invalid sound reference".into());}
        let mut logical=if input.to_ascii_lowercase().starts_with("sounds\\"){input.clone()}else{format!("sounds\\{input}")};
        if !logical.to_ascii_lowercase().ends_with(".ogg"){logical.push_str(".ogg");}
        if self.search.read_size(&logical).is_some(){return self.read(&logical,MAX_OGG);}
        let reference=XrayAssetType::sound_reference_name(&input);
        let r=self.search.resolve(XrayAssetType::Ogg,&reference).map_err(err)?;
        let p=r.get_asset().ok_or("OGG not found")?.get_logical_path().as_str().to_owned();
        self.read(&p,MAX_OGG)
    }
    pub fn cache_sound(&self,bank:&mut Bank,name:&str)->Result<(),String>{
        if bank.get(name).is_some(){return Ok(());}
        bank.insert(name.to_owned(),decode(self.sound_bytes(name)?)?)
    }
    pub fn cache_ambient(&self,bank:&mut Bank,name:&str)->Result<(),String>{
        if bank.get(name).is_some(){return Ok(());}
        bank.insert(name.to_owned(),xray_audio::compact_ambient(decode(self.sound_bytes(name)?)?))
    }
    pub fn weather_cycles(&self)->Result<Vec<String>,String>{
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let catalog=EnvironmentReader::read(&project,XrayEngine::Vanilla).map_err(err)?;
        println!("Environment configs: {}; findings: {}",catalog.configs.len(),catalog.findings.len());
        Ok(catalog.cycles.into_iter().filter(|c|c.keyframes.iter().filter(|k|k.time.is_some()).count()>=2).map(|c|c.name).collect())
    }
    pub fn weather_cycle(&self,level:&str,name:&str)->Result<Cycle,String>{
        let project=LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),LtxProjectOptions::default()).map_err(err)?;
        let engine=XrayEngine::Vanilla;
        let catalog=EnvironmentReader::read(&project,engine).map_err(err)?;
        let valid=|c:&&xrf_environment::WeatherCycle|c.keyframes.iter().filter(|k|k.time.is_some()).count()>=2;
        let cycle=catalog.find_cycle(name).filter(valid).or_else(||{
            // The GOG retail catalog reports a pseudo-cycle [default].
            // An explicit default request can use the authored clear day;
            // this is not the original weather probability scheduler.
            matches!(name,"default"|"[default]").then(||catalog.find_cycle("default_clear").filter(valid)).flatten()
        }).ok_or("weather cycle not found; use list-weather")?;
        if cycle.name!=name{println!("XRAY_WEATHER_ALIAS: {name} -> {}",cycle.name);}
        let mut keys=Vec::new();let mut authored_channels=Vec::new();
        for k in cycle.keyframes.iter().filter(|k|k.time.is_some()){
            let d=WeatherDescriptor::new(k,engine);
            let mut sounds=Vec::new();let mut channels=Vec::new();
            if let Some(a)=d.ambient.as_deref().and_then(|n|catalog.find_level_ambient(level,n)){
                for channel in AmbientKey::list_channels(a,engine){
                    if let Some(c)=catalog.find_sound_channel(channel){
                        // CoP's explicit millisecond periods. Legacy vector
                        // forms remain in the existing flat fallback.
                        use SoundChannelKey as K;
                        let mut channel_sounds=Vec::new();
                        for s in c.get_list(K::Sounds){
                            let s=XrayAssetType::sound_reference_name(s.trim().trim_matches('"'));
                            if !s.is_empty()&&!channel_sounds.contains(&s)&&channel_sounds.len()<64{channel_sounds.push(s);}
                        }
                        if [K::Period0,K::Period1,K::Period2,K::Period3,K::MinDistance,K::MaxDistance].into_iter().all(|k|c.has(k)){
                            let period=|k|c.get_integer(k,engine) as f32/1000.;
                            let profile=xray_audio::ambient::Channel{name:c.name.clone(),sounds:channel_sounds,distance:[c.get_number(K::MinDistance,engine),c.get_number(K::MaxDistance,engine)],initial:[period(K::Period0),period(K::Period1)],repeat:[period(K::Period2),period(K::Period3)]};
                            if profile.valid()&&channels.len()<32{channels.push(profile);}
                        }
                        for s in c.get_list(SoundChannelKey::Sounds){
                            let s=XrayAssetType::sound_reference_name(s.trim().trim_matches('"'));
                            if !s.is_empty()&&sounds.len()<64&&!sounds.contains(&s){sounds.push(s);}
                        }
                    }
                }
            }
            authored_channels.push((d.time as f32,channels));
            keys.push(Keyframe{time:d.time as f32,sky_texture:d.sky_texture,clouds_texture:d.clouds_texture,clouds:d.clouds_color,sky:d.sky_color,fog:d.fog_color,fog_density:d.fog_density,fog_distance:d.fog_distance,
                ambient:[d.ambient_color[0],d.ambient_color[1],d.ambient_color[2]],hemi:[d.hemi_color[0],d.hemi_color[1],d.hemi_color[2]],sun:d.sun_color,direction:d.sun_direction.unwrap_or([0.,-1.,0.]),rain:d.rain_density,sun_shafts:d.sun_shafts_intensity,sounds});
        }
        let mut result=Cycle::new(cycle.name.clone(),keys)?;
        let total=authored_channels.iter().map(|(_,c)|c.len()).sum::<usize>();
        for (time,channels) in authored_channels{result.set_channels(time,channels);}
        println!("XRAY_AMBIENT_CHANNELS: authored_keyframe_channels={total}");Ok(result)
    }
}


impl Installation{
    pub fn local_environment(&self,level:&str)->Result<Vec<xray_audio::weather::LocalEnvironment>,String>{
        if level.is_empty()||!level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid level".into());}
        let path=format!("levels\\{level}\\level.env_mod");
        if self.search.read_size(&path).is_none(){return Ok(vec![]);}
        let data=xrf_level::LevelEnvModFile::read_from_bytes(self.read(&path,4*1024*1024)?).map_err(err)?;
        Ok(data.modifiers.into_iter().take(4096).map(|m|xray_audio::weather::LocalEnvironment{
            position:[m.position.x,m.position.y,m.position.z],radius:m.radius,power:m.power,distance:m.far_plane,
            fog:[m.fog_color.x,m.fog_color.y,m.fog_color.z],density:m.fog_density,ambient:[m.ambient.x,m.ambient.y,m.ambient.z],
            sky:[m.sky_color.x,m.sky_color.y,m.sky_color.z],hemi:[m.hemi_color.x,m.hemi_color.y,m.hemi_color.z],flags:m.use_flags.unwrap_or(u16::MAX)
        }).filter(|m|m.valid()).collect())
    }
}

impl Installation{
    pub fn cloud_image(&self,reference:&str)->Result<super::RgbaTexture,String>{
        let r=self.search.resolve(XrayAssetType::Dds,reference.trim().trim_matches('"')).map_err(err)?;
        let p=r.get_asset().ok_or("cloud texture not found")?.get_logical_path().as_str().to_owned();
        super::decode_texture(&self.read(&p,super::MAX_RESOURCE)?,0)
    }
}


impl Installation{
    pub fn cache_menu_music(&self,bank:&mut Bank,name:&str)->Result<(),String>{
        if bank.get(name).is_some(){return Ok(());}
        let direct_error=match self.sound_bytes(name).and_then(xray_audio::decode_menu).and_then(|clip|bank.insert(name.to_owned(),clip)){Ok(())=>return Ok(()),Err(e)=>e};
        let stem=name.trim().trim_matches('"').replace('/',"\\");
        let stem=stem.strip_suffix(".ogg").unwrap_or(&stem);
        let pair=(self.sound_bytes(&format!("{stem}_l")),self.sound_bytes(&format!("{stem}_r")));
        if let (Ok(l),Ok(r))=pair{
            match xray_audio::decode_menu(l).and_then(|l|xray_audio::decode_menu(r).and_then(|r|xray_audio::stereo_pair(l,r))){
                Ok(clip)=>return bank.insert(name.to_owned(),clip),
                Err(e)=>println!("XRAY_MENU_MUSIC_PAIR_SKIP: {stem}: {e}"),
            }
        }
        // Some installations store multiple authored menu tracks under the
        // declared directory. Never substitute arbitrary ambient/music assets.
        let prefix=format!("{}\\",stem.trim_start_matches("sounds\\").to_ascii_lowercase());
        for path in self.sound_paths().into_iter().filter(|p|{
            let p=p.replace('/',"\\").to_ascii_lowercase();let p=p.trim_start_matches("sounds\\");
            p.starts_with(&prefix)&&p.ends_with(".ogg")&&!p.ends_with("_l.ogg")&&!p.ends_with("_r.ogg")
        }).take(8){
            if let Ok(clip)=self.read(&path,MAX_OGG).and_then(xray_audio::decode_menu){
                println!("XRAY_MENU_MUSIC_RESOLVED: {name} -> {path}");return bank.insert(name.to_owned(),clip);
            }
        }
        // Directory-style menu references may contain a stereo pair rather
        // than a single OGG. Match only a complete authored left/right pair.
        for path in self.sound_paths().into_iter().filter(|p|{
            let p=p.replace('/',"\\").to_ascii_lowercase();
            p.trim_start_matches("sounds\\").starts_with(&prefix)&&p.ends_with("_l.ogg")
        }).take(8){
            let Some(left)=path.strip_suffix("_l.ogg").or_else(||path.strip_suffix("_L.OGG"))else{continue;};
            if let (Ok(l),Ok(r))=(self.read(&path,MAX_OGG),self.sound_bytes(&format!("{left}_r"))){
                if let Ok(clip)=xray_audio::decode_menu(l).and_then(|l|xray_audio::decode_menu(r).and_then(|r|xray_audio::stereo_pair(l,r))){
                    println!("XRAY_MENU_MUSIC_RESOLVED: {name} -> {left}_l/r");return bank.insert(name.to_owned(),clip);
                }
            }
        }
        // A declared reference may differ only by case in the mounted archive.
        // Match the exact path or its complete stereo pair; log candidates.
        let logical=stem.trim_start_matches("sounds\\").to_ascii_lowercase();
        let paths=self.sound_paths();
        let exact=|suffix:&str|paths.iter().find(|p|p.replace('/',"\\").to_ascii_lowercase().trim_start_matches("sounds\\")==format!("{logical}{suffix}"));
        if let Some(path)=exact(".ogg"){
            if let Ok(clip)=self.read(path,MAX_OGG).and_then(xray_audio::decode_menu){return bank.insert(name.to_owned(),clip);}
        }
        if let (Some(l),Some(r))=(exact("_l.ogg"),exact("_r.ogg")){
            if let Ok(clip)=self.read(l,MAX_OGG).and_then(xray_audio::decode_menu).and_then(|l|self.read(r,MAX_OGG).and_then(xray_audio::decode_menu).and_then(|r|xray_audio::stereo_pair(l,r))){
                return bank.insert(name.to_owned(),clip);
            }
        }
        println!("XRAY_MENU_MUSIC_AUDIT: declared={name:?}; direct_error={direct_error}; candidates={:?}",paths.iter().filter(|p|p.to_ascii_lowercase().contains("menu")).take(16).collect::<Vec<_>>());
        Err(format!("menu music not found: {name}"))
    }
}
