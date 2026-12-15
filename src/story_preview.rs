use std::io::{self,Write};
use xray_rust::{script::{self,Story,dialogue::Conversation},upstream::native::Installation};

pub fn run_dialog(install:&Installation,path:&str,id:&str,language:&str,initial:&[String])->Result<(),String>{
    let d=install.dialogue(path,id)?;
    let text=install.text_table(language)?;
    let mut story=Story::default();
    for key in initial.iter().take(128){story.set_info(key,true)?;}
    let mut c=Conversation::start(&d,&mut story)?;
    let line=|key:Option<&str>|->String{
        match key{None=>String::new(),Some(k)=>text.get(k).cloned().unwrap_or_else(||format!("[{k}]"))}
    };
    println!("Dialogue preview: {}",d.id);
    for _ in 0..256{
        println!("\n{}",line(c.phrase().text.as_deref()));
        if c.finished{println!("Conversation ended.");break;}
        let options=c.options(&story);
        if options.is_empty(){println!("No supported choices; conditions or callbacks may block progression.");break;}
        for (i,p) in options.iter().enumerate(){println!("{}: {}",i+1,line(p.text.as_deref()));}
        print!("Choose (0 = exit): ");io::stdout().flush().map_err(|e|e.to_string())?;
        let mut input=String::new();if io::stdin().read_line(&mut input).map_err(|e|e.to_string())?==0{break;}
        let n=match input.trim().parse::<usize>(){Ok(0)=>break,Ok(n)=>n,Err(_)=>continue};
        let Some(p)=options.get(n-1) else{continue;};
        let id=p.id.clone();c.choose(&id,&mut story)?;
        for event in story.drain(){println!("XRAY_STORY: {event:?}");}
    }
    Ok(())
}
pub fn lua_demo()->Result<(),String>{
    let mut story=Story::default();
    script::lua::execute("preview",b"db.actor:give_info_portion('preview_started'); xray.set_task('preview_task','active'); xray.signal('preview_enter')",&mut story,&[])?;
    let events=story.drain();
    let mut triggers=[script::Trigger{event:script::Event::Signal("preview_enter".into()),effects:vec![script::Effect::Task("preview_task".into(),script::TaskState::Completed)],once:true,fired:false}];
    script::dispatch(&mut story,&mut triggers,&events)?;
    println!("XRAY_LUA: info={}; task={:?}",story.info_count(),story.task("preview_task"));
    Ok(())
}
