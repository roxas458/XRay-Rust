use xray_rust::{alife::{Simulation,distance},game::Motion,render::{Scene,Vertex,gpu::live::{LivePreview,ActorVisual,Model,Clip}},upstream::native::{Installation,PreviewMesh}};
use std::{collections::BTreeMap,sync::Arc};

pub fn attach(install:&Installation,sim:Simulation,scene:&mut Scene,observer:[f32;3],fallback:Option<&str>)->Result<LivePreview,String>{
    attach_with_progress(install,sim,scene,observer,fallback,&mut |_,_|Ok(()))
}
pub fn attach_with_progress(install:&Installation,mut sim:Simulation,scene:&mut Scene,observer:[f32;3],fallback:Option<&str>,progress:&mut dyn FnMut(f32,&str)->Result<(),String>)->Result<LivePreview,String>{
    let first_model=scene.meshes.len();
    let budget=scene.remaining_bytes().min(24*1024*1024);
    let mut authored=std::collections::BTreeSet::new();
    for file in ["scripts\\state_mgr_animation_list.script","scripts\\state_mgr_animation_list_animpoint.script"]{
        if let Ok(bytes)=install.read(file,1024*1024){authored.extend(xray_rust::alife::animation::literal_motion_names(&bytes));}
    }
    println!("XRAY_ANIMATION_LIBRARY: literal_names={}",authored.len());
    let mut order=(0..sim.agents.len()).collect::<Vec<_>>();
    order.sort_by(|&a,&b|distance(sim.agents[a].position,observer).total_cmp(&distance(sim.agents[b].position,observer)).then(sim.agents[a].seed.id.cmp(&sim.agents[b].seed.id)));
    let mut paths=BTreeMap::<String,Option<String>>::new();
    let agent_models=sim.agents.iter().map(|a|{
        let reference=a.seed.visual.as_deref().or(fallback)?.trim().trim_matches('"');
        let key=reference.replace('/',"\\").to_ascii_lowercase();
        paths.entry(key).or_insert_with(||install.resolve_model(reference).ok()).clone()
    }).collect::<Vec<_>>();
    // Reserve slots for distinct authored models first, then allocate nearby duplicates.
    let mut unique=std::collections::BTreeSet::new();
    let mut duplicates=Vec::new();let mut preferred=Vec::new();
    // Reserve the first slots for authored non-random identities, then
    // prefer distinct generic models. Keep distance ordering within each set.
    let (named,generic):(Vec<_>,Vec<_>)=order.into_iter().partition(|&i|sim.characters.get(&sim.agents[i].seed.id).is_some_and(|c|c.no_random));
    for index in named{
        if let Some(path)=&agent_models[index]{unique.insert(path.clone());}
        preferred.push(index);
    }
    for index in generic{
        if agent_models[index].as_ref().is_some_and(|p|unique.insert(p.clone())){preferred.push(index);}else{duplicates.push(index);}
    }
    preferred.extend(duplicates);
    let mut visuals=Vec::new();let mut models=BTreeMap::<String,Option<(Arc<Vec<PreviewMesh>>,Arc<Model>)>>::new();
    let mut motion_cache=xray_rust::upstream::native::entities::MotionBankCache::default();
    let mut textures=BTreeMap::new();let mut texture_bytes=0;let mut frame_bytes=0usize;let mut geometry_bytes=0usize;
    let mut missing_visual=0;let mut missing_model=0;let mut missing_idle=0usize;let mut baked_clips=0;let mut skeletal_models=0;let mut skeletal_clips=0;let mut legacy_models=0;let mut rig_bytes=0usize;
    let total=preferred.len().min(24).max(1);let mut model_count=0usize;
    for (ordinal,index) in preferred.into_iter().enumerate(){if visuals.len()>=24{break;}
        let a=&sim.agents[index];
        let reference=a.seed.visual.as_deref().or(fallback);
        let Some(reference)=reference else{missing_visual+=1;continue;};
        let Some(path)=agent_models[index].clone() else{missing_model+=1;continue;};
        if !models.contains_key(&path){
            model_count+=1;let started=std::time::Instant::now();
            let label=format!("NPC model {model_count}: {path}");progress(0.66+0.019*((ordinal.min(total) as f32)/total as f32),&label)?;
            let model_budget=npc_model_budget(frame_bytes,visuals.len());
            let value=(||{
                let mut clips=[None,None,None];let mut named=BTreeMap::new();
                let names=agent_models.iter().enumerate().filter(|(_,key)|key.as_deref()==Some(path.as_str())).flat_map(|(i,_)|sim.animation_names(sim.agents[i].seed.id)).collect::<std::collections::BTreeSet<_>>();
                let active=agent_models.iter().enumerate().filter(|(_,key)|key.as_deref()==Some(path.as_str())).filter_map(|(i,_)|{
                    let id=sim.agents[i].seed.id;
                    let state=sim.active_scheme(id)?;
                    sim.animation_for_state(id,state).map(|(n,_)|n.to_owned())
                }).collect::<std::collections::BTreeSet<_>>();
                let mut named_requests=active.iter().take(16).cloned().collect::<Vec<_>>();
                for name in &names{if named_requests.len()<16&&!named_requests.contains(name){named_requests.push(name.clone());}}
                for name in &names{
                    let mut exits=xray_rust::alife::animation::exit_candidates(name);
                    exits.sort_by_key(|n|!authored.contains(n));
                    for candidate in exits{if named_requests.len()<32&&!named_requests.contains(&candidate){named_requests.push(candidate);}}
                }
                // Prefer exact names mentioned by the local original scripts;
                // fallback probes remain bounded and must resolve in OMF.
                for prefer_authored in [true,false]{
                    for name in &names{
                        for (candidate,kind) in xray_rust::alife::animation::variants(name){
                            if kind!=xray_rust::alife::animation::Variant::Idle&&authored.contains(&candidate)==prefer_authored&&named_requests.len()<32&&!named_requests.contains(&candidate){named_requests.push(candidate);}
                        }
                    }
                }
                let mut requested=vec!["auto-idle".to_owned()];
                requested.extend(active.iter().take(3).cloned());
                requested.extend(["auto-walk".to_owned(),"auto-run".to_owned()]);
                for name in &named_requests{if !requested.contains(name)&&requested.len()<35{requested.push(name.clone());}}
                let (parts,asset,legacy)=match install.skeletal_model_with_meshes_cached(&path,&requested,model_budget,&mut motion_cache){
                    Ok((parts,asset))=>(parts,Some(asset),Vec::new()),
                    Err(e)=>{
                        println!("XRAY_NPC_SKELETAL_FALLBACK: model={path}; reason={e}; budget={model_budget}");
                        let primary=["auto-idle","auto-walk","auto-run"].into_iter().map(str::to_owned).chain(active.iter().take(5).cloned()).collect::<Vec<_>>();
                        println!("XRAY_NPC_LEGACY_DEFERRED: model={path}; secondary={}",requested.len().saturating_sub(primary.len()));
                        match install.npc_legacy_batch(&path,&primary,model_budget,&mut motion_cache){
                            Ok((parts,clips))=>(parts,None,clips),
                            Err(e)=>{println!("XRAY_NPC_LEGACY_SKIP: model={path}; reason={e}");(install.object_meshes(&path).ok()?,None,Vec::new())}
                        }
                    },
                };
                let count:usize=parts.iter().map(|p|p.positions.len()).sum();
                if count==0||count>100_000{return None;}
                let rest=parts.iter().map(|p|p.positions.clone()).collect();
                if let Some(asset)=asset{
                    frame_bytes+=asset.bytes;rig_bytes+=asset.rig.bytes();skeletal_models+=1;skeletal_clips+=asset.clips.len();
                    for (key,(bones,seconds)) in asset.clips{baked_clips+=1;let clip=Clip{frames:Vec::new(),bones:Some(bones),seconds};match key.as_str(){"auto-idle"=>clips[0]=Some(clip),"auto-walk"=>clips[1]=Some(clip),"auto-run"=>clips[2]=Some(clip),_=>{named.insert(key,clip);}}}
                    return Some((Arc::new(parts),Arc::new(Model{rest,clips,named,rig:Some(asset.rig),masks:asset.masks,metadata:asset.metadata})));
                }
                for (key,animation) in legacy{
                    let bytes=animation.frames.len().saturating_mul(count).saturating_mul(12);
                    if frame_bytes.saturating_add(bytes)>32*1024*1024{continue;}
                    frame_bytes+=bytes;baked_clips+=1;
                    let clip=Clip{frames:animation.frames,bones:None,seconds:animation.seconds};
                    match key.as_str(){"auto-idle"=>clips[0]=Some(clip),"auto-walk"=>clips[1]=Some(clip),"auto-run"=>clips[2]=Some(clip),_=>{named.insert(key,clip);}}
                }
                legacy_models+=1;
                Some((Arc::new(parts),Arc::new(Model{rest,clips,named,rig:None,masks:Default::default(),metadata:Default::default()})))
            })();
            println!("XRAY_NPC_MODEL_LOAD: model={path}; success={}; ms={}",value.is_some(),started.elapsed().as_millis());
            models.insert(path.clone(),value);
        }
        let Some((parts,model))=models.get(&path).and_then(Option::as_ref) else{continue;};
        if model.clips[0].is_none(){
            missing_idle+=1;
            println!("XRAY_NPC_IDLE_MISSING: id={}; model={path}; walk={}; run={}; named={}",a.seed.id,model.clips[1].is_some(),model.clips[2].is_some(),model.named.len());
        }
        let Ok(mut meshes)=parts.iter().map(|p|crate::objects::mesh(install,p,None,&mut textures,&mut texture_bytes)).collect::<Result<Vec<_>,_>>() else{continue;};
        let cost:usize=meshes.iter().map(|m|m.vertices.len()*std::mem::size_of::<Vertex>()+m.indices.len()*4+m.material.texture.rgba.len()).sum();
        if geometry_bytes+cost>budget||scene.meshes.len()+meshes.len()>4096{continue;}
        for m in &mut meshes{for v in &mut m.vertices{for i in 0..3{v.position[i]+=a.position[i];}}}
        let first=scene.meshes.len();scene.meshes.extend(meshes);geometry_bytes+=cost;
        visuals.push(ActorVisual{agent:index,actor_id:a.seed.id,first,model:Arc::clone(model),key:path,elapsed:0.,motion:Motion::Idle,blend:Default::default()});
    }
    motion_cache.report();drop(motion_cache);
    crate::objects::attach_model_normals(install,scene,first_model);
    scene.bounds()?;
    // Initial online admission occurs after authored root motion is registered,
    // using the normal collision-checked runtime rather than a free movement tick.
    println!("XRAY_ALIFE_RENDER: simulated={}; rendered_models={}; animation_bytes={frame_bytes}; baked_clips={baked_clips}; missing_visual={missing_visual}; missing_model={missing_model}",sim.agents.len(),visuals.len());
    println!("XRAY_NPC_NAMED_RENDER: rendered={}; known={}",visuals.iter().filter(|v|sim.characters.get(&v.actor_id).is_some_and(|c|c.no_random)).count(),sim.characters.values().filter(|c|c.no_random).count());
    println!("XRAY_NPC_IDLE: visual_slots_without_idle={missing_idle}");
    println!("XRAY_SKELETAL: models={skeletal_models}; bone_clips={skeletal_clips}; legacy_models={legacy_models}; rig_bytes={rig_bytes}; retained_animation_bytes={frame_bytes}");
    // Register only clips actually loaded by the original resource reader.
    let exits=sim.agents.iter().enumerate().flat_map(|(i,a)|{
        let mut out=Vec::new();
        if let Some(model)=agent_models[i].as_ref().and_then(|p|models.get(p)).and_then(Option::as_ref).map(|p|&p.1){
            for base in sim.animation_names(a.seed.id){
                if let Some((name,seconds))=xray_rust::alife::animation::exit_candidates(&base).into_iter().find_map(|n|model.named.get(&n).map(|c|(n,c.seconds))){
                    out.push((a.seed.id,base,name,seconds));
                }
            }
        }out
    }).collect::<Vec<_>>();
    let registered=exits.into_iter().filter(|(id,base,clip,seconds)|sim.register_exit(*id,base,clip,*seconds)).count();
    println!("XRAY_ANIMATION_EXITS: registered={registered}");
    let paces=sim.agents.iter().enumerate().filter_map(|(i,a)|{
        let model=&models.get(agent_models[i].as_ref()?)?.as_ref()?.1;
        Some((a.seed.id,model.metadata.get("auto-walk").and_then(|m|m.root_speed),model.metadata.get("auto-run").and_then(|m|m.root_speed)))
    }).collect::<Vec<_>>();
    let paced=paces.into_iter().filter(|(id,w,r)|sim.register_root_speeds(*id,*w,*r)).count();
    let curves=sim.agents.iter().enumerate().filter_map(|(i,a)|{
        let model=&models.get(agent_models[i].as_ref()?)?.as_ref()?.1;
        Some((a.seed.id,model.metadata.get("auto-walk").and_then(|m|m.root_curve.clone()),model.metadata.get("auto-run").and_then(|m|m.root_curve.clone())))
    }).collect::<Vec<_>>();
    let curved=curves.into_iter().map(|(id,w,r)|usize::from(sim.register_root_curves(id,w,r))).sum::<usize>();
    println!("XRAY_ROOT_NAVIGATION: models_resolved={paced}; sampled_curves={curved}");
    let supported=visuals.iter().map(|v|v.key.as_str()).collect::<std::collections::BTreeSet<_>>();
    let unresolved_slots=agent_models.iter().filter(|k|k.as_deref().is_some_and(|k|!supported.contains(k))).count();
    println!("XRAY_NPC_VISUAL_COVERAGE: agents_without_loaded_model_slot={unresolved_slots}");
    let agent_models=sim.agents.iter().zip(agent_models).filter_map(|(a,key)|key.map(|k|(a.seed.id,k))).collect();
    Ok(LivePreview{sim,visuals,player_visual:None,agent_models,upload_clock:0.,playbacks:Default::default(),pending_channels:Default::default()})
}

fn npc_model_budget(used:usize,slots:usize)->usize{
    (32usize*1024*1024).saturating_sub(used)/24usize.saturating_sub(slots).max(1)
}
#[cfg(test)]mod npc_loading_tests{
    use super::*;
    #[test]fn per_model_budget_preserves_remaining_slots(){
        let total=32*1024*1024;let first=npc_model_budget(0,0);
        assert!(first>0&&first<2*1024*1024);
        assert_eq!(npc_model_budget(first,1),(total-first)/23);
        assert_eq!(npc_model_budget(total,23),0);
        assert_eq!(npc_model_budget(total-1024,23),1024);
    }
}

pub fn attach_actor(install:&Installation,section:&str,scene:&mut Scene,feet:[f32;3])->Result<xray_rust::render::gpu::live::PlayerVisual,String>{
    let path=install.actor_visual(section)?;
    let requested=["auto-idle","auto-walk","auto-run"].map(str::to_owned);
    let mut cache=xray_rust::upstream::native::entities::MotionBankCache::default();
    let (parts,asset)=install.skeletal_model_with_meshes_cached(&path,&requested,8*1024*1024,&mut cache)?;
    let rest=parts.iter().map(|p|p.positions.clone()).collect();
    let mut clips=[None,None,None];
    for (key,(bones,seconds)) in asset.clips{if let Some(i)=requested.iter().position(|k|k==&key){clips[i]=Some(Clip{frames:Vec::new(),bones:Some(bones),seconds});}}
    let mut textures=BTreeMap::new();let mut bytes=0;
    let mut meshes=parts.iter().map(|p|crate::objects::mesh(install,p,None,&mut textures,&mut bytes)).collect::<Result<Vec<_>,_>>()?;
    let cost=meshes.iter().fold(0usize,|n,m|n.saturating_add(m.vertices.len()*std::mem::size_of::<Vertex>()).saturating_add(m.indices.len()*4).saturating_add(m.material.texture.rgba.len()));
    if meshes.is_empty()||cost>scene.remaining_bytes()||scene.meshes.len()+meshes.len()>4096{return Err("actor visual exceeds scene budget".into());}
    for m in &mut meshes{for v in &mut m.vertices{for i in 0..3{v.position[i]+=feet[i];}}}
    let first=scene.meshes.len();scene.meshes.extend(meshes);
    crate::objects::attach_model_normals(install,scene,first);
    Ok(xray_rust::render::gpu::live::PlayerVisual::new(first,Arc::new(Model{rest,clips,named:Default::default(),rig:Some(asset.rig),masks:asset.masks,metadata:asset.metadata})))
}
