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
    let mut view=EnvironmentView::new(cycle,Clock::new(hour,60.)?,bank,step,interaction,voice);
    match install.local_environment(level){Ok(m)=>{println!("XRAY_ENV_MOD: count={}",m.len());view.set_modifiers(m);},Err(e)=>eprintln!("XRAY_ENV_MOD: {e}")}
    Ok(view)
}
