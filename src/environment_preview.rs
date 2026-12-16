use xray_rust::{audio::{Bank,weather::Clock},render::gpu::environment::EnvironmentView,upstream::native::Installation};
pub fn attach(install:&Installation,level:&str,cycle:&str,hour:f32,clips:[Option<String>;3])->Result<EnvironmentView,String>{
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
    let mut cubes=Vec::new();let mut mapping=std::collections::BTreeMap::<String,Option<usize>>::new();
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
                Ok(faces)=>{let Ok(faces):Result<[Texture;6],_>=faces.try_into() else{return None;};let id=cubes.len();cubes.push(faces);Some(id)},
                Err(e)=>{println!("XRAY_SKY_SKIP: {key}: {e}");None}
            }
        });
        frames[index]=id;
    }
    println!("XRAY_SKY: unique_cubes={}; keyframes_resolved={}/{}",cubes.len(),frames.iter().flatten().count(),frames.len());
    let mut view=EnvironmentView::new(cycle,Clock::new(hour,60.)?,bank,step,interaction,voice);
    let mut clouds=Vec::new();let mut cloud_frames=vec![None;frames.len()];
    let mut cloud_map=std::collections::BTreeMap::<String,Option<usize>>::new();
    for (i,k) in view.weather_keys().iter().enumerate(){
        if k.clouds_texture.is_empty(){continue;}
        cloud_frames[i]=*cloud_map.entry(k.clouds_texture.clone()).or_insert_with(||{
            if clouds.len()>=8{return None;}
            match install.cloud_image(&k.clouds_texture).and_then(|t|shrink(Texture{width:t.width,height:t.height,rgba:t.pixels},256)){
                Ok(t)=>{let id=clouds.len();clouds.push(t);Some(id)},
                Err(e)=>{println!("XRAY_CLOUD_SKIP: {}: {e}",k.clouds_texture);None}
            }
        });
    }
    println!("XRAY_CLOUDS: textures={}; keyframes={}",clouds.len(),cloud_frames.iter().flatten().count());
    if !cubes.is_empty(){view.set_sky(SkyAssets{cubes,frames,clouds,cloud_frames});}
    match install.local_environment(level){Ok(m)=>{println!("XRAY_ENV_MOD: count={}",m.len());view.set_modifiers(m);},Err(e)=>eprintln!("XRAY_ENV_MOD: {e}")}
    Ok(view)
}
