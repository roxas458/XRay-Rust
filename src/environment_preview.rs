use xray_rust::{audio::{Bank,weather::Clock},render::gpu::environment::EnvironmentView,upstream::native::Installation};
// Equality checks use the decoded pixels, not a possibly colliding hash.
fn equal_texture(a:&xray_rust::render::Texture,b:&xray_rust::render::Texture)->bool{
    a.width==b.width&&a.height==b.height&&a.rgba==b.rgba
}
fn insert_texture(textures:&mut Vec<xray_rust::render::Texture>,t:xray_rust::render::Texture,cap:usize)->Option<usize>{
    if let Some(i)=textures.iter().position(|a|equal_texture(a,&t)){return Some(i);}
    if textures.len()>=cap{return None;}
    let i=textures.len();textures.push(t);Some(i)
}
pub fn attach(install:&Installation,level:&str,cycle:&str,hour:f32,clips:[Option<String>;3])->Result<EnvironmentView,String>{
    let mut view=prepare(install,level,cycle,hour,clips)?;view.enable_audio();Ok(view)
}
/// Decode mounted assets without creating a playback device on the worker.
pub fn prepare(install:&Installation,level:&str,cycle:&str,hour:f32,clips:[Option<String>;3])->Result<EnvironmentView,String>{
    let cycle=install.weather_cycle(level,cycle)?;
    let mut bank=Bank::new(48*1024*1024);
    let [step,interaction,voice]=clips;
    // Explicit user-selected sounds get priority in the bounded decoded cache.
    for name in [&step,&interaction,&voice].into_iter().flatten(){install.cache_sound(&mut bank,name)?;}
    let mut failed=0;let mut attempted=std::collections::BTreeSet::new();
    let initial=cycle.sample(hour*3600.).key;
    for key in std::iter::once(&cycle.keys()[initial]).chain(cycle.keys()){
        for sound in &key.sounds{
            if !attempted.insert(sound.clone()){continue;}
            if let Err(e)=install.cache_ambient(&mut bank,sound){failed+=1;if failed<=20{println!("XRAY_AUDIO_SKIP: {sound}: {e}");}}
        }
    }
    println!("XRAY_ENVIRONMENT: cycle={}; keyframes={}; cached_sounds={}; decoded_bytes={}; unresolved_unique_sounds={failed}",cycle.name,cycle.keys().len(),bank.len(),bank.bytes());
    use xray_rust::render::{Texture,world::shrink,gpu::sky::SkyAssets};
    let mut cubes:Vec<[Texture;6]>=Vec::new();let mut mapping=std::collections::BTreeMap::<String,Option<usize>>::new();
    let mut reused_cubes=0usize;
    let mut frames=vec![None;cycle.keys().len()];
    // Prioritise the starting key and then the rest of the authored day.
    for index in std::iter::once(initial).chain(0..cycle.keys().len()){
        let key=&cycle.keys()[index].sky_texture;
        if key.is_empty(){continue;}
        let id=*mapping.entry(key.clone()).or_insert_with(||{
            if cubes.len()>=24{return None;}
            let cube=install.sky_cube(key).and_then(|faces|{
                faces.into_iter().map(|t|shrink(Texture{width:t.width,height:t.height,rgba:t.pixels},128)).collect::<Result<Vec<_>,_>>()
            });
            match cube{
                Ok(faces)=>{let Ok(faces):Result<[Texture;6],_>=faces.try_into() else{return None;};
                    if let Some(id)=cubes.iter().position(|cube|cube.iter().zip(&faces).all(|(a,b)|equal_texture(a,b))){reused_cubes+=1;return Some(id);}
                    let id=cubes.len();cubes.push(faces);Some(id)},
                Err(e)=>{println!("XRAY_SKY_SKIP: {key}: {e}");None}
            }
        });
        frames[index]=id;
    }
    println!("XRAY_SKY: unique_cubes={}; keyframes_resolved={}/{}; identical_cubes_reused={reused_cubes}",cubes.len(),frames.iter().flatten().count(),frames.len());
    let mut view=EnvironmentView::new_silent(cycle,Clock::new(hour,60.)?,bank,step,interaction,voice);
    let mut clouds=Vec::new();let mut cloud_frames=vec![None;frames.len()];
    let mut cloud_map=std::collections::BTreeMap::<String,Option<usize>>::new();
    let mut reused_clouds=0usize;
    for i in std::iter::once(initial).chain(0..view.weather_keys().len()){
        let k=&view.weather_keys()[i];
        if k.clouds_texture.is_empty(){continue;}
        cloud_frames[i]=*cloud_map.entry(k.clouds_texture.clone()).or_insert_with(||{
            if clouds.len()>=8{return None;}
            match install.cloud_image(&k.clouds_texture).and_then(|t|shrink(Texture{width:t.width,height:t.height,rgba:t.pixels},256)){
                Ok(t)=>{let count=clouds.len();let id=insert_texture(&mut clouds,t,8);
                    if id.is_some()&&clouds.len()==count{reused_clouds+=1;}id},
                Err(e)=>{println!("XRAY_CLOUD_SKIP: {}: {e}",k.clouds_texture);None}
            }
        });
    }
    println!("XRAY_CLOUDS: textures={}; keyframes={}; identical_clouds_reused={reused_clouds}",clouds.len(),cloud_frames.iter().flatten().count());
    if !cubes.is_empty(){view.set_sky(SkyAssets{cubes,frames,clouds,cloud_frames});}
    match install.local_environment(level){Ok(m)=>{println!("XRAY_ENV_MOD: count={}",m.len());view.set_modifiers(m);},Err(e)=>eprintln!("XRAY_ENV_MOD: {e}")}
    Ok(view)
}

#[cfg(test)]mod tests{
    use super::*;
    use xray_rust::render::Texture;
    #[test]fn identical_weather_textures_reuse_allocation(){
        let mut v=Vec::new();let t=||Texture{width:1,height:1,rgba:vec![10,20,30,40]};
        assert_eq!(insert_texture(&mut v,t(),1),Some(0));assert_eq!(insert_texture(&mut v,t(),1),Some(0));assert_eq!(v.len(),1);
        let mut different=t();different.rgba[3]=41;assert_eq!(insert_texture(&mut v,different,1),None);
    }
}
