use xray_rust::{audio::{Bank,weather::Clock},render::gpu::environment::EnvironmentView,upstream::native::Installation};
pub fn attach(install:&Installation,level:&str,cycle:&str,hour:f32,clips:[Option<String>;3])->Result<EnvironmentView,String>{
    let cycle=install.weather_cycle(level,cycle)?;
    let mut bank=Bank::new(48*1024*1024);
    let [step,interaction,voice]=clips;
    // Explicit user-selected sounds get priority in the bounded decoded cache.
    for name in [&step,&interaction,&voice].into_iter().flatten(){install.cache_sound(&mut bank,name)?;}
    let mut failed=0;
    for key in cycle.keys(){
        for sound in &key.sounds{
            if install.cache_sound(&mut bank,sound).is_err(){failed+=1;}
        }
    }
    println!("XRAY_ENVIRONMENT: cycle={}; keyframes={}; cached_sounds={}; decoded_bytes={}; unresolved_sound_references={failed}",cycle.name,cycle.keys().len(),bank.len(),bank.bytes());
    Ok(EnvironmentView::new(cycle,Clock::new(hour,60.)?,bank,step,interaction,voice))
}
