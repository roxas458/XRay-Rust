#[cfg(all(feature="viewer",feature="native-xrf"))]
mod session_preview;
#[cfg(all(feature="viewer",feature="native-xrf"))]
mod retail_ui;
#[cfg(all(feature="viewer",feature="native-xrf"))]
mod detail_preview;
#[cfg(all(feature="viewer",feature="native-xrf"))]
mod environment_preview;
#[cfg(feature="native-xrf")]
mod story_preview;
#[cfg(feature="native-xrf")]
mod inventory_preview;
#[cfg(all(feature="viewer",feature="native-xrf"))]
mod item_world;
#[cfg(all(feature="viewer",feature="native-xrf"))]
mod objects;
#[cfg(all(feature="viewer",feature="native-xrf"))]
mod alife_preview;
use std::{env, fs::File, io::Read, path::Path, process::ExitCode};
mod integration_validation;

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let command = args.next();
    match command.as_deref().and_then(|a| a.to_str()) {
        Some("probe") => {
            let path = args.next().ok_or("missing game directory")?;
            let root = Path::new(&path);
            if !root.is_dir() { return Err("game directory not found".into()); }
            for (name, found) in xray_rust::probe(root) { println!("{name}: {found}"); }
        }
        Some("ltx") => {
            let path = args.next().ok_or("missing LTX file")?;
            if !Path::new(&path).is_file() { return Err("not a regular file".into()); }
            let mut bytes = Vec::new();
            File::open(path).map_err(|e| e.to_string())?.take(8 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            let parsed = xray_rust::parse_ltx_bytes(&bytes)?;
            println!("Sections: {}", parsed.len());
        }
        Some("vfs") => {
            let root = args.next().ok_or("missing game directory")?;
            let path = args.next().ok_or("missing resource path")?;
            let path = path.to_str().ok_or("resource path must be UTF-8")?;
            let vfs = xray_rust::vfs::Vfs::from_game(Path::new(&root))?;
            let bytes = vfs.read(path, xray_rust::vfs::DEFAULT_LIMIT)?;
            println!("Resource bytes: {}", bytes.len());
        }
        Some("archive") => {
            let path = args.next().ok_or("missing archive path")?;
            let chunks = xray_rust::archive::inspect_file(Path::new(&path))?;
            println!("Experimental envelope inspection: {} chunks", chunks.len());
            for chunk in chunks {
                println!("id={} compressed={} offset={} size={}", chunk.id, chunk.compressed, chunk.offset, chunk.size);
            }
        }
        Some("dds") => {
            let path = args.next().ok_or("missing DDS file")?;
            if !Path::new(&path).is_file() { return Err("not a regular file".into()); }
            let mut bytes = Vec::new();
            File::open(path).map_err(|e| e.to_string())?.take(148)
                .read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            println!("{:?}", xray_rust::formats::dds_header(&bytes)?);
        }
        Some("ogf") | Some("omf") => {
            let path = args.next().ok_or("missing model or motion file")?;
            if !Path::new(&path).is_file() { return Err("not a regular file".into()); }
            let stream = File::open(path).map_err(|e| e.to_string())?;
            for chunk in xray_rust::formats::model_chunks(stream)? {
                println!("{chunk:?}");
            }
        }
        Some("xrf") => {
            let exe = args.next().ok_or("missing XRF executable path")?;
            let op = args.next().ok_or("missing operation")?;
            let operation = op.to_str().and_then(xray_rust::upstream::Operation::parse)
                .ok_or("unknown XRF operation")?;
            let input = args.next().ok_or("missing input")?;
            if args.next().is_some() { return Err("unexpected extra arguments".into()); }
            xray_rust::upstream::inspect(Path::new(&exe), operation, Path::new(&input))?;
            return Ok(());
        }
        Some("resource") | Some("config") => {
            // Use an explicit operation argument so both source modes share one command.
            let root = args.next().ok_or("missing game directory")?;
            let name = args.next().ok_or("missing logical path")?;
            let name = name.to_str().ok_or("logical path must be UTF-8")?;
            let operation = args.next().ok_or("expected bytes or ltx")?;
            #[cfg(feature = "native-xrf")]
            let mut manager = xray_rust::resources::ResourceManager::installation(Path::new(&root), 16*1024*1024)?;
            #[cfg(not(feature = "native-xrf"))]
            let mut manager = xray_rust::resources::ResourceManager::loose(Path::new(&root), 16*1024*1024)?;
            match operation.to_str() {
                Some("bytes") => println!("Resource bytes: {}", manager.load(name)?.len()),
                Some("ltx") => println!("Sections: {}", manager.ltx(name)?.len()),
                _ => return Err("expected bytes or ltx".into()),
            }
        }
        #[cfg(feature = "native-xrf")]
        Some("db-read") => {
            let path = args.next().ok_or("missing archive path")?;
            let name = args.next().ok_or("missing exact entry name")?;
            let archive = xray_rust::upstream::native::Archives::open(Path::new(&path))?;
            println!("Unpacked bytes: {}", archive.read(name.to_str().ok_or("invalid entry name")?, 64*1024*1024)?.len());
        }
        #[cfg(feature = "native-xrf")]
        Some("texture") | Some("model") | Some("motion") => {
            let root = args.next().ok_or("missing game directory")?;
            let name = args.next().ok_or("missing logical path")?;
            let name = name.to_str().ok_or("invalid logical path")?;
            let mut manager = xray_rust::resources::ResourceManager::installation(Path::new(&root), 16*1024*1024)?;
            match Path::new(name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
                Some("dds") => { let t = manager.texture(name,0)?; println!("RGBA {}x{}: {} bytes",t.width,t.height,t.pixels.len()); }
                Some("ogf") => { xray_rust::upstream::native::read_ogf(manager.load(name)?.to_vec())?; println!("OGF parsed"); }
                Some("omf") => { xray_rust::upstream::native::read_omf(manager.load(name)?.to_vec())?; println!("OMF parsed"); }
                _ => return Err("expected DDS, OGF or OMF".into()),
            }
        }
        Some("check-demo") => {
            let scene=xray_rust::render::Scene::demo();
            let (center,radius)=scene.bounds()?;
            println!("Synthetic scene: {} meshes; center={center:?}; radius={radius}",scene.meshes.len());
        }
        #[cfg(feature = "native-xrf")]
        Some("list-models") => {
            let root=args.next().ok_or("missing game directory")?;
            let installation=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let paths=installation.model_paths();
            println!("OGF models: {}",paths.len());
            for path in paths.iter().take(100){println!("{path}");}
            if paths.len()>100{println!("Showing first 100 paths.");}
        }
        #[cfg(feature = "viewer")]
        Some("view-demo") => {
            if args.next().is_some(){return Err("unexpected extra arguments".into());}
            return xray_rust::render::gpu::run(xray_rust::render::Scene::demo());
        }
        #[cfg(all(feature = "viewer", feature = "native-xrf"))]
        Some("view-model") | Some("check-model") => {
            let strict = command.as_deref().and_then(|a|a.to_str())==Some("check-model");
            use xray_rust::{render::{Scene,Mesh,Vertex,Material,Texture},upstream::native};
            let root=args.next().ok_or("missing game directory")?;
            let name=args.next().ok_or("missing OGF path")?;
            let name=name.to_str().ok_or("invalid model path")?;
            if args.next().is_some(){return Err("unexpected extra arguments".into());}
            let mut resources=xray_rust::resources::ResourceManager::installation(Path::new(&root),16*1024*1024)?;
            let raw=native::preview_meshes(resources.load(name)?.to_vec())?;
            let mut meshes=Vec::new();
            let mut textured=0usize;
            let mut total=0usize;
            for m in raw {
                let (material_name,texture)=match m.texture{
                    Some(t)=>{
                        let t=t.replace('\\',"/");
                        let suffix=if t.to_ascii_lowercase().ends_with(".dds"){""}else{".dds"};
                        let prefix=if t.to_ascii_lowercase().starts_with("textures/"){""}else{"textures/"};
                        let path=format!("{prefix}{t}{suffix}");
                        match resources.texture(&path,0){
                            Ok(img)=>{textured+=1;(path,Texture{width:img.width,height:img.height,rgba:img.pixels})},
                            Err(e)=>{if strict{return Err(format!("texture unavailable {path}: {e}"));} eprintln!("texture unavailable {path}: {e}; using white fallback");(path,Texture::white())}
                        }
                    }
                    None=>("untextured".into(),Texture::white())
                };
                let vertices=m.positions.into_iter().zip(m.uv).map(|(position,uv)|Vertex{position,uv,light:1.}).collect();
                let mesh=Mesh{vertices,indices:m.indices,material:Material{name:material_name,texture,mode:xray_rust::render::DrawMode::Opaque}};
                mesh.validate()?;
                total=total.checked_add(mesh.vertices.len()*std::mem::size_of::<Vertex>()+mesh.indices.len()*4+mesh.material.texture.rgba.len()).ok_or("scene overflow")?;
                if total>128*1024*1024{return Err("scene exceeds memory budget".into());}
                meshes.push(mesh);
            }
            let scene=Scene{impostors:Default::default(),impostor_meshes:Default::default(),archive:None,hom:Vec::new(),topology:None,mesh_sectors:Default::default(),lod:Default::default(),meshes,normal_maps:Default::default(),surface_properties:Default::default(),lights:Vec::new(),detail_maps:Default::default(),height_maps:Default::default()};
            let (center,radius)=scene.bounds()?;
            println!("Model: {name}; meshes={}; decoded textures={textured}; center={center:?}; radius={radius}",scene.meshes.len());
            if strict { if textured==0{return Err("no referenced DDS texture decoded".into());} return Ok(()); }
            return xray_rust::render::gpu::run(scene);
        }
        #[cfg(feature = "native-xrf")]
        Some("level-geometry")=>{
            let root=args.next().ok_or("missing game directory")?;
            let name=args.next().ok_or("missing level.geom logical path")?;
            let mut resources=xray_rust::resources::ResourceManager::installation(Path::new(&root),16*1024*1024)?;
            let (v,i)=xray_rust::upstream::native::level_geometry_counts(resources.load(name.to_str().ok_or("invalid logical path")?)?.to_vec())?;
            println!("Level geometry: {v} vertex buffers, {i} index buffers");
        }
        #[cfg(feature="native-xrf")]
        Some("list-ui") | Some("check-ui")=>{
            let root=args.next().ok_or("missing game directory")?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            if command.as_deref().and_then(|a|a.to_str())==Some("list-ui"){
                let paths=install.ui_paths();println!("UI resources: {}",paths.len());for p in paths.iter().take(500){println!("{p}");}
            }else{
                let p=args.next().ok_or("missing XML path")?;
                println!("XRAY_UI: parsed XML, texture elements={}",install.ui_xml(p.to_str().ok_or("invalid path")?)?);
            }
        }
        #[cfg(feature="native-xrf")]
        Some("list-sounds") | Some("list-weather") | Some("check-sound")=>{
            let root=args.next().ok_or("missing game directory")?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            match command.as_deref().and_then(|a|a.to_str()){
                Some("list-sounds")=>{
                    let filter=args.next().map(|a|a.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    let paths=install.sound_paths();println!("OGG assets: {}",paths.len());
                    for p in paths.iter().filter(|p|p.to_ascii_lowercase().contains(&filter)).take(200){println!("{p}");}
                }
                Some("list-weather")=>for cycle in install.weather_cycles()?{println!("{cycle}");},
                _=>{
                    let name=args.next().ok_or("missing OGG reference")?;
                    let sound=xray_rust::audio::decode(install.sound_bytes(name.to_str().ok_or("invalid OGG reference")?)?)?;
                    println!("XRAY_AUDIO: sample_rate={}; frames={}; seconds={:.2}",sound.sample_rate,sound.frames.len(),sound.duration().as_secs_f32());
                }
            }
        }
        #[cfg(feature="native-xrf")]
        Some("check-inventory") | Some("inventory-preview")=>{
            let root=args.next().ok_or("missing game directory")?;
            let level=args.next().ok_or("missing level name")?;
            let level=level.to_str().ok_or("invalid level name")?;
            if args.next().is_some(){return Err("unexpected arguments".into());}
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            if command.as_deref().and_then(|a|a.to_str())==Some("inventory-preview"){return inventory_preview::run(&install,level);}
            let report=install.load_inventory(level)?;
            inventory_preview::summary(&report.inventory);
            println!("Unresolved items: {}; unreadable spawn records: {}",report.unresolved,report.skipped);
        }
        #[cfg(feature="native-xrf")]
        Some("check-story")=>{
            let root=args.next().ok_or("missing game directory")?;
            let level=args.next().ok_or("missing level name")?;
            let level=level.to_str().ok_or("invalid level name")?.to_ascii_lowercase();
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let c=install.story_catalog();
            println!("XRAY_STORY: scripts={}; dialogue_files={}; task_candidates={}; info_files={}",c.scripts.len(),c.dialogues.len(),c.tasks.len(),c.info.len());
            for p in c.dialogues.iter().chain(&c.tasks).chain(&c.scripts).filter(|p|p.to_ascii_lowercase().contains(&level)||level=="zaton"&&p.to_ascii_lowercase().contains("zat_")).take(80){println!("{p}");}
            story_preview::lua_demo()?;
        }
        #[cfg(feature="native-xrf")]
        Some("check-script")=>{
            let root=args.next().ok_or("missing game directory")?;
            let name=args.next().ok_or("missing script name")?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let (path,bytes)=install.script_bytes(name.to_str().ok_or("invalid script name")?)?;
            xray_rust::script::lua::compile(&path,&bytes)?;
            println!("XRAY_LUA: source compiled, not executed: {path}");
        }
        #[cfg(feature="native-xrf")]
        Some("check-story-alife")=>{
            let root=args.next().ok_or("missing game directory")?;
            let level=args.next().ok_or("missing level name")?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let data=install.load_alife(level.to_str().ok_or("invalid level name")?)?;
            let npcs=xray_rust::script::lua::snapshot(&data.simulation);
            let mut s=xray_rust::script::Story::default();
            xray_rust::script::lua::execute("snapshot",b"assert(type(xray.npcs)=='table'); if #xray.npcs>0 then xray.give_info('preview_npcs_present') end",&mut s,&npcs)?;
            println!("XRAY_STORY_ALIFE: snapshot_npcs={}; info={}",npcs.len(),s.info_count());
        }
        #[cfg(feature="native-xrf")]
        Some("list-dialogs")=>{
            let root=args.next().ok_or("missing game directory")?;
            let path=args.next().ok_or("missing gameplay XML path")?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let file=install.dialog_file(path.to_str().ok_or("invalid XML path")?)?;
            println!("Dialogs: {}; phrases: {}; issues: {}",file.get_dialogs().len(),file.sum_phrases(),file.get_issues().len());
            for d in file.get_dialogs().iter().take(200){println!("{}",d.get_id());}
        }
        #[cfg(feature="native-xrf")]
        Some("dialog-preview")=>{
            let root=args.next().ok_or("missing game directory")?;
            let path=args.next().ok_or("missing gameplay XML path")?;
            let id=args.next().ok_or("missing dialog id")?;
            let language=args.next().ok_or("missing language")?;
            let initial=args.map(|a|a.into_string().map_err(|_|"invalid info portion")).collect::<Result<Vec<_>,_>>()?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            return story_preview::run_dialog(&install,path.to_str().ok_or("invalid XML path")?,id.to_str().ok_or("invalid dialog id")?,language.to_str().ok_or("invalid language")?,&initial);
        }
        #[cfg(feature="native-xrf")]
        Some("list-tasks")=>{
            let root=args.next().ok_or("missing game directory")?;
            let path=args.next().ok_or("missing task LTX path")?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let tasks=install.task_sections(path.to_str().ok_or("invalid LTX path")?)?;
            println!("Task-like sections: {}",tasks.len());
            for t in tasks.iter().take(200){println!("{}; title={:?}; status_functor={:?}",t.id,t.title,t.status_functor);}
        }
        #[cfg(feature="native-xrf")]
        Some("check-details")=>{
            let root=args.next().ok_or("missing game directory")?;
            let level=args.next().ok_or("missing level")?;
            let level=level.to_str().ok_or("invalid level")?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let entities=install.load_entities(level)?;
            let origin=entities.registry.iter().find(|e|e.kind==xray_rust::game::Kind::Actor).map(|e|e.position).ok_or("authored actor missing")?;
            let data=install.detail_preview(level,origin,35.,2200)?;
            println!("XRAY_DETAILS_CHECK: planted_slots={}; authored_models={}; resolved_models={}; sampled_plants={}",data.planted_slots,data.models.len(),data.models.iter().flatten().count(),data.plants.len());
            println!("XRAY_DETAILS_CHECK: no GPU or terrain placement validation");
        }
        #[cfg(feature="native-xrf")]
        Some("check-alife")=>{
            let root=args.next().ok_or("missing game directory")?;
            let level=args.next().ok_or("missing level name")?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let mut data=install.load_alife(level.to_str().ok_or("invalid level name")?)?;
            let sim=&mut data.simulation;
            println!("XRAY_ALIFE: game_vertices={}; ai_nodes={}; level_id={}; patrols={}; smart_terrains={}; squads={}; generated={}; unresolved_squads={}; agents={}; skipped_objects={}",data.game.vertices.len(),sim.nav.len(),data.level_id,sim.patrols.len(),sim.terrains.len(),data.squads,data.generated,data.unresolved_squads,sim.agents.len(),data.skipped_objects);
            let before=sim.agents.iter().map(|a|a.position).collect::<Vec<_>>();
            let observer=before.first().copied().unwrap_or([0.;3]);
            for _ in 0..100{sim.advance(0.1,observer);}
            let moved=sim.agents.iter().zip(&before).filter(|(a,b)|xray_rust::alife::distance(a.position,**b)>0.1).count();
            println!("XRAY_ALIFE_SIM: simulated_seconds=10; moved={moved}; online={}; offline={}",sim.agents.iter().filter(|a|a.online).count(),sim.agents.iter().filter(|a|!a.online).count());
        }
        #[cfg(feature="native-xrf")]
        Some("check-spawn")=>{
            use xray_rust::{game::Kind,upstream::native::Installation};
            let root=args.next().ok_or("missing game directory")?;
            let level=args.next().ok_or("missing level name")?;
            let install=Installation::open(Path::new(&root))?;
            let report=install.load_entities(level.to_str().ok_or("invalid level name")?)?;
            let count=report.registry.iter().count();
            let npcs=report.registry.iter().filter(|e|e.kind==Kind::Npc).count();
            let squads=report.registry.iter().filter(|e|e.kind==Kind::Squad).count();
            println!("XRAY_SPAWN: level_entities={count}; explicit_npcs={npcs}; squads={squads}; global_count={}; global_skipped={}; invalid={}",report.total,report.skipped,report.invalid);
        }
        #[cfg(feature="native-xrf")]
        Some("list-motions")=>{
            let root=args.next().ok_or("missing game directory")?;
            let path=args.next().ok_or("missing OGF path")?;
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let path=install.resolve_model(path.to_str().ok_or("invalid model path")?)?;
            let names=install.motions(&path)?;
            println!("Motions: {}",names.len());for name in names.iter().take(200){println!("{name}");}
        }
        #[cfg(all(feature="viewer",feature="native-xrf"))]
        Some("view-motion")=>{
            let root=args.next().ok_or("missing game directory")?;
            let path=args.next().ok_or("missing OGF path")?;
            let name=args.next().ok_or("missing motion name")?;
            if args.next().is_some(){return Err("unexpected arguments".into());}
            let install=xray_rust::upstream::native::Installation::open(Path::new(&root))?;
            let path=install.resolve_model(path.to_str().ok_or("invalid model path")?)?;
            let a=install.animate(&path,name.to_str().ok_or("invalid motion name")?)?;
            println!("XRAY_MOTION: name={}; frames={}; duration={}",a.name,a.frames.len(),a.seconds);
            return xray_rust::render::gpu::run_animated(objects::animation_scene(&install,&a.meshes)?,a.frames,a.seconds);
        }
        #[cfg(feature="native-xrf")]
        Some("check-physics")=>{
            use xray_rust::{physics::{CollisionWorld,Session,Input,DT},upstream::native::Installation};
            let root=args.next().ok_or("missing game directory")?;
            let level=args.next().ok_or("missing level name")?;
            let level=level.to_str().ok_or("invalid level name")?;
            if args.next().is_some(){return Err("unexpected arguments".into());}
            let install=Installation::open(Path::new(&root))?;
            let data=install.load_collision(level)?;
            println!("CFORM: vertices={}; faces={}; spawn_candidates={}",data.vertices.len(),data.faces.len(),data.candidates.len());
            let mut world=CollisionWorld::new_with_materials(data.vertices,data.faces,data.sectors,data.materials)?;
            install_material_library(&install,&mut world);
            println!("Collision: triangles={}; degenerate_removed={}",world.triangles,world.rejected);
            let mut session=Session::new(world,&data.candidates)?;
            for _ in 0..180{session.advance(DT,Input::default());}
            println!("XRAY_PHYSICS: level={level}; feet={:?}; grounded={}",session.player.feet,session.player.grounded);
            if !session.player.grounded{return Err("player did not settle on static ground".into());}
        }
        #[cfg(all(feature="viewer",feature="native-xrf"))]
        Some("check-world") | Some("view-world") | Some("play-world") | Some("play-populated-world") | Some("play-alife") | Some("play-inventory") | Some("play-environment") | Some("play-session") => {
            use xray_rust::{render::world::Quality,upstream::native::Installation};
            let root=args.next().ok_or("missing game directory")?;
            let level=args.next().ok_or("missing level name")?;
            let level=level.to_str().ok_or("invalid level name")?;
            let quality=match args.next(){None=>Quality::Low,Some(s)=>Quality::parse(s.to_str().ok_or("invalid quality")?)?};
            let alife_mode=command.as_deref().and_then(|a|a.to_str())==Some("play-alife");
            let session_mode=command.as_deref().and_then(|a|a.to_str())==Some("play-session");
            let session_args=if session_mode{
                let cycle=args.next().ok_or("missing weather cycle")?.into_string().map_err(|_|"invalid cycle")?;
                let hour=args.next().ok_or("missing game hour")?.to_string_lossy().parse::<f32>().map_err(|_|"invalid game hour")?;
                let save=std::path::PathBuf::from(args.next().ok_or("missing local save path (.xrsave)")?);
                if save.extension().and_then(|s|s.to_str())!=Some("xrsave"){return Err("save path must use .xrsave, not a retail save extension".into());}
                let background=args.next().map(|a|a.into_string().map_err(|_|"invalid UI background")).transpose()?.filter(|s|s!="-");
                let dialog=if let Some(p)=args.next(){Some((p.into_string().map_err(|_|"invalid dialog path")?,args.next().ok_or("missing dialog id")?.into_string().map_err(|_|"invalid dialog id")?))}else{None};
                Some((cycle,hour,save,background,dialog))
            }else{None};
            let environment_mode=command.as_deref().and_then(|a|a.to_str())==Some("play-environment");
            let env_args=if environment_mode{
                let cycle=args.next().ok_or("missing weather cycle; use list-weather")?.into_string().map_err(|_|"invalid cycle")?;
                let hour=args.next().ok_or("missing game hour")?.to_string_lossy().parse::<f32>().map_err(|_|"invalid game hour")?;
                let mut clips=[None,None,None];
                for c in &mut clips{if let Some(a)=args.next(){let s=a.into_string().map_err(|_|"invalid sound reference")?;if s!="-"{*c=Some(s);}}}
                Some((cycle,hour,clips))
            }else{None};
            let fallback=if alife_mode{args.next().map(|a|a.into_string().map_err(|_|"invalid preview model")).transpose()?}else{None};
            if args.next().is_some(){return Err("unexpected extra arguments".into());}
            let install=Installation::open(Path::new(&root))?;
            let physics=matches!(command.as_deref().and_then(|a|a.to_str()),Some("play-world"|"play-populated-world"|"play-alife"|"play-inventory"|"play-environment"|"play-session"));
            if let Some((cycle,hour,save,background,dialog))=session_args{
                return session_preview::launch(std::path::PathBuf::from(root),install,level.to_owned(),quality,cycle,hour,save,background,dialog);
            }
            let (mut scene,session)=prepare_scene(&install,level,quality,physics,false,&mut |_,_|Ok(()))?;
            if let Some(mut session)=session{
                if let Some((cycle,hour,clips))=env_args{
                    let view=environment_preview::attach(&install,level,&cycle,hour,clips)?;
                    return xray_rust::render::gpu::play_environment(scene,session,view);
                }
                if command.as_deref().and_then(|a|a.to_str())==Some("play-inventory"){
                    let view=item_world::attach(&install,level,&mut scene,session.player.feet)?;
                    return xray_rust::render::gpu::play_inventory(scene,session,view);
                }
                if alife_mode{
                    let data=install.load_alife(level)?;
                    // Keep the 0.9 placed-object preview separate to avoid duplicate explicit NPC visuals.
                    let live=alife_preview::attach(&install,data.simulation,&mut scene,session.player.feet,fallback.as_deref())?;
                    return xray_rust::render::gpu::play_alife(scene,session,Vec::new(),live);
                }
                if command.as_deref().and_then(|a|a.to_str())==Some("play-populated-world"){
                    let doors=objects::populate(&install,level,&mut scene,&mut session)?;
                    return xray_rust::render::gpu::play_populated(scene,session,doors);
                }
                return xray_rust::render::gpu::play_world(scene,session);
            }
            if command.as_deref().and_then(|a|a.to_str())==Some("view-world"){return xray_rust::render::gpu::run_world(scene);}
            return Ok(());
        }
        Some("check-runtime")=>{
            use xray_rust::{game::inventory::{Inventory,ItemDef,Item,Owner},script::{Story,TaskState},ui::{Save,Settings,FORMAT},audio::weather::Clock};
            let mut inv=Inventory::new(50_000,5000)?;
            inv.define(ItemDef{section:"preview_item".into(),name:"Preview item".into(),grams:250,price:Some(10),slots:vec![],visual:None})?;
            inv.insert(Item{id:1,section:"preview_item".into(),owner:Owner::Ground,position:[0.;3]})?;
            inv.pickup(1,[0.;3])?;
            let mut story=Story::default();
            xray_rust::script::inventory_events(&mut story,&inv.drain())?;
            xray_rust::script::lua::execute_with_inventory("runtime-smoke",b"assert(xray.item_count('preview_item')==1); db.actor:give_info_portion('preview_ready'); xray.set_task('preview_task','active')",&mut story,&[],Some(&inv))?;
            let clock=Clock::new(18.,60.)?;
            let save=Save{format:FORMAT,level:"diagnostic".into(),cycle:"diagnostic".into(),feet:[0.;3],yaw:0.,pitch:0.,health:1.,stamina:1.,radiation:0.,time:clock.seconds(),inventory:inv.snapshot(),story:story.snapshot(),campaign_timers:Default::default(),npc_nodes:vec![],npc_logic:vec![],npc_game_timers:vec![],npc_animations:vec![],npc_graph_cycles:vec![],npc_exits:vec![],npc_channels:vec![],npc_motion:vec![],settings:Settings::default(),crouched:false,doors:vec![]};
            save.validate()?;
            let path=std::env::temp_dir().join(format!("xray-runtime-{}-{}.xrsave",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos()));
            let check=(||->Result<(),String>{save.write(&path)?;let loaded=Save::read(&path)?;inv.drop_item(1,[0.;3])?;inv.restore(&loaded.inventory)?;story=Story::default();story.restore(&loaded.story)?;
                if inv.count("preview_item")!=1||!story.has("preview_ready")||story.task("preview_task")!=Some(TaskState::Active){return Err("runtime roundtrip mismatch".into());}Ok(())})();
            let _=std::fs::remove_file(&path);check?;
            println!("XRAY_RUNTIME: synthetic inventory, Lua and save roundtrip passed (no retail assets or GPU)");
            integration_validation::check()?;
        }
        Some("--version") => println!("XRay-Rust {}", env!("CARGO_PKG_VERSION")),
        None | Some("--help") => println!("XRay-Rust prototype\nUsage: xray-rust probe <game-directory> | ltx <file> | vfs <game-directory> <resource> | archive <file> | dds <file> | ogf <file> | omf <file> | xrf <executable> <operation> <input> | resource <game> <logical-path> <bytes|ltx> | native-xrf: db-read <archive> <entry>, texture/model/motion <game> <logical-path> | check-demo | check-runtime | viewer: view-demo | native-xrf: list-models <game> | viewer+native-xrf: view-model/check-model <game> <ogf> | native-xrf: level-geometry <game> <level.geom> | viewer+native-xrf: check-world/view-world/play-world/play-populated-world/play-inventory <game> <level> [low|medium|high] | native-xrf: check-physics/check-spawn/check-alife/check-details <game> <level> | viewer+native-xrf: play-alife <game> <level> [quality] [preview-ogf] | list-motions <game> <ogf> | viewer+native-xrf: view-motion <game> <ogf> <name> | native-xrf: check-story/check-story-alife <game> <level> | check-script <game> <script> | list-dialogs/list-tasks <game> <path> | dialog-preview <game> <xml> <id> <language> [info...] | native-xrf: check-inventory/inventory-preview <game> <level> | native-xrf: list-sounds <game> [filter] | list-weather <game> | check-sound <game> <ogg> | viewer+native-xrf: play-environment <game> <level> <quality> <cycle> <hour> [step|-] [interaction|-] [voice|-] | native-xrf: list-ui <game> | check-ui <game> <xml> | viewer+native-xrf: play-session <game> <level> <quality> <cycle> <hour> <file.xrsave> [background|-] [dialog-xml dialog-id] | --version"),
        _ => return Err("unknown command; use --help".into()),
    }
    if args.next().is_some() { return Err("unexpected extra arguments".into()); }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("{e}"); ExitCode::FAILURE }
    }
}

#[cfg(all(feature="viewer",feature="native-xrf"))]
fn prepare_scene(install:&xray_rust::upstream::native::Installation,level:&str,quality:xray_rust::render::world::Quality,physics:bool,authored:bool,report:&mut dyn FnMut(f32,&str)->Result<(),String>)->Result<(xray_rust::render::Scene,Option<xray_rust::physics::Session>),String>{
    use xray_rust::{render::{world::{Part,batch_quality_sized,light_channel,pack_baked_light,terrain_with_scale,terrain_atlas,terrain_placeholder,shrink},Vertex,Texture,DrawMode},upstream::native::{decode_texture,MAX_RESOURCE}};
    use std::collections::BTreeMap;
            report(0.08,"collision")?;
    let session=if physics{
                let data=install.load_collision(level)?;
                let mut collision=xray_rust::physics::CollisionWorld::new_with_materials(data.vertices,data.faces,data.sectors,data.materials)?;
                install_material_library(install,&mut collision);
                let mut candidates=data.candidates;
                if authored{
                    match install.load_entities(level){
                        Ok(report)=>{
                            let actor=report.registry.iter().find(|e|e.kind==xray_rust::game::Kind::Actor&&!e.attached);
                            if let Some(actor)=actor{candidates.insert(0,actor.position);println!("XRAY_SPAWN: authored actor candidate found; collision clearance will be checked");}
                            else{println!("XRAY_SPAWN: no authored actor; using respawn/geometry fallback");}
                        },
                        Err(e)=>eprintln!("XRAY_SPAWN: authored actor unavailable: {e}"),
                    }
                }
                let session=xray_rust::physics::Session::new(collision,&candidates)?;
                println!("XRAY_PHYSICS: static triangles={}; spawn={:?}",session.world.triangles,session.player.feet);
                Some(session)
            }else{None};
            report(0.22,"world geometry")?;
            let world=if physics{install.load_world_for_session(level)?}else{install.load_world(level)?};
            println!("World {level}: {:?}",world.stats);
            let read=|path:&str|->Result<Texture,String>{
                let t=install.decoded_texture(path,0)?;
                Ok(Texture{width:t.width,height:t.height,rgba:t.pixels})
            };
            let sized=|path:&str,side:u32|->Result<Texture,String>{
                let t=install.decoded_texture_sized(path,side)?;
                Ok(Texture{width:t.width,height:t.height,rgba:t.pixels})
            };
            let mut lightmaps:BTreeMap<String,Option<Texture>>=BTreeMap::new();
            let mut light_bytes=0usize;
            let mut parts=Vec::new();let mut terrain_uv=BTreeMap::<usize,([f32;2],[f32;2])>::new();
            let impostor_children=world.impostors.iter().flat_map(|g|g.children.iter().map(move |&id|(id,g.id))).collect::<BTreeMap<_,_>>();
            let mesh_count=world.meshes.len().max(1);
            for (ordinal,entry) in world.meshes.into_iter().enumerate(){
                if ordinal%2048==0{let label=format!("world mesh {ordinal}/{mesh_count}");report(0.22+0.17*(ordinal as f32/mesh_count as f32),&label)?;}
                let s=&world.surfaces[entry.surface];
                let light=if let Some(path)=&s.lightmap {
                    if !lightmaps.contains_key(path){
                        let t=sized(path,512).ok().filter(|t|light_bytes+t.rgba.len()<=32*1024*1024);
                        if let Some(t)=&t{light_bytes+=t.rgba.len();}
                        else{eprintln!("lightmap unavailable or over budget: {path}");}
                        lightmaps.insert(path.clone(),t);
                    }
                    lightmaps.get(path).and_then(Option::as_ref)
                }else{None};
                let m=entry.mesh;
                if s.terrain{let bounds=terrain_uv.entry(entry.surface).or_insert(([f32::INFINITY;2],[f32::NEG_INFINITY;2]));for uv in &m.uv{for axis in 0..2{bounds.0[axis]=bounds.0[axis].min(uv[axis]);bounds.1[axis]=bounds.1[axis].max(uv[axis]);}}}
                let (min_y,max_y)=if s.foliage{m.positions.iter().fold((f32::INFINITY,f32::NEG_INFINITY),|(lo,hi),p|(lo.min(p[1]),hi.max(p[1])))}else{(0.,1.)};
                let vertices=m.positions.into_iter().zip(m.uv).zip(entry.light_uv).zip(entry.vertex_light).map(|(((position,uv),lm),(vertex_hemi,vertex_sun))|{
                    let mut hemi=f32::from(vertex_hemi)/255.;let mut sun=vertex_sun.map(|v|f32::from(v)/255.).unwrap_or(1.);
                    if let Some(t)=light{if s.terrain{sun=light_channel(t,uv,3);}else if let Some(lm)=lm{[hemi,sun]=xray_rust::render::world::light_channels(t,lm,[3,1]);}}
                    let ao=0.15+0.85*hemi;
                    let light=if s.foliage{let bend=((position[1]-min_y)/(max_y-min_y).max(0.01)).clamp(0.,1.);-(1.+(bend*255.).round()+ao*0.5)}else{pack_baked_light(ao,sun)};
                    Vertex{position,uv,light}
                }).collect();
                let mode=match s.mode{1=>DrawMode::Cutout(s.cutoff),2=>DrawMode::Blend(s.cutoff),4=>DrawMode::Water,5=>DrawMode::Additive(s.cutoff),6=>DrawMode::Multiply,_=>DrawMode::Opaque};
                parts.push(Part{impostor:impostor_children.get(&entry.visual_id).copied(),sectors:entry.sectors,vertices,indices:m.indices,far_indices:entry.far_indices,texture:if s.terrain{format!("terrain:{}",entry.surface)}else if s.foliage{format!("foliage:{}",entry.surface)}else{entry.surface.to_string()},mode});
            }
            println!("Lightmaps loaded: {}",lightmaps.values().filter(|t|t.is_some()).count());
            for (id,(min,max)) in terrain_uv{println!("XRAY_TERRAIN_UV: surface={id}; min={min:?}; max={max:?}");}
            drop(lightmaps);
            report(0.40,"materials and lightmaps")?;
            let mut terrain_baked=0usize;
            let mut terrain_fallback=0usize;
            let mut terrain_gpu=BTreeMap::<String,(Texture,Texture,f32)>::new();let mut terrain_bytes=0usize;
            let terrain_budget=match quality{xray_rust::render::world::Quality::Low=>9,xray_rust::render::world::Quality::Medium=>15,xray_rust::render::world::Quality::High=>24}*1024*1024;
            let mut material_count=0usize;
            // Texture resolution failures may be recoverable inside batching; cancellation is not.
            let mut cancelled:Option<String>=None;
            let batch=batch_quality_sized(parts,quality,|key,cap|{
                if let Some(error)=&cancelled{return Err(error.clone());}
                material_count+=1;if material_count%64==0{let label=format!("material batch {material_count}");if let Err(error)=report(0.40+0.06*(material_count as f32/(material_count+64) as f32),&label){cancelled=Some(error.clone());return Err(error);}}
                let id=key.strip_prefix("terrain:").or_else(||key.strip_prefix("foliage:")).unwrap_or(key).parse::<usize>().map_err(|e|e.to_string())?;
                let s=world.surfaces.get(id).ok_or("invalid surface")?;
                let base=s.base.as_deref().and_then(|p|if s.terrain{read(p).ok()}else{sized(p,cap).ok()});
                if s.terrain{
                    let mask=s.mask.as_deref().and_then(|p|read(p).ok());
                    let layers:[Option<Texture>;4]=std::array::from_fn(|i|s.layers[i].as_deref().and_then(|p|sized(p,quality.terrain_side()).ok()));
                    println!("XRAY_TERRAIN_INPUT: {key}; name={}; base={}; mask={}; layers={}/4; scale={}",s.name,base.is_some(),mask.is_some(),layers.iter().flatten().count(),s.terrain_scale);
                    if let Some(mask)=mask.as_ref(){
                        if base.is_some()&&std::env::var("XRAY_DISABLE_DETAIL").as_deref()!=Ok("1"){
                            let tile=quality.normal_side().max(256);
                            if let Ok(atlas)=terrain_atlas(std::array::from_fn(|i|layers[i].as_ref()),tile){
                                if let Ok(mask)=xray_rust::render::world::shrink_ref(mask,quality.terrain_side()){
                                    let cost=atlas.rgba.len()+mask.rgba.len();
                                    if terrain_bytes+cost<=terrain_budget{
                                        terrain_bytes+=cost;terrain_gpu.insert(key.to_owned(),(mask,atlas,s.terrain_scale));return Ok(base.unwrap());
                                    }
                                }
                            }
                        }
                        if let Ok(t)=terrain_with_scale(base.as_ref(),mask,std::array::from_fn(|i|layers[i].as_ref()),quality.terrain_side(),s.terrain_scale){terrain_baked+=1;return Ok(t);}
                    }
                    if base.is_none(){terrain_fallback+=1;eprintln!("terrain {}: original texture unresolved, using neutral placeholder",s.name);return Ok(terrain_placeholder());}
                }
                if s.name.is_empty(){return Ok(Texture::white());}
                base.ok_or_else(||format!("unresolved material {} (path {:?})",s.name,s.base))
            });
            if let Some(error)=cancelled{return Err(error);}
            let (mut scene,missing)=batch?;
            report(0.46,"finalizing geometry")?;
            let mut impostor_bytes=0usize;
            for g in world.impostors{
                if scene.meshes.len()>=4096{break;}
                let Ok(texture)=sized(&g.texture,quality.side())else{continue;};
                if texture.rgba.chunks_exact(4).all(|p|p[3]>=250){continue;}
                let vertices=g.positions.into_iter().zip(g.uv).zip(g.light).map(|((position,uv),(hemi,sun))|Vertex{position,uv,light:pack_baked_light(0.15+0.85*f32::from(hemi)/255.,f32::from(sun)/255.)}).collect::<Vec<_>>();
                let indices=(0..8u32).flat_map(|i|{let a=i*4;[a,a+1,a+2,a,a+2,a+3]}).collect::<Vec<_>>();
                let cost=vertices.len()*std::mem::size_of::<Vertex>()+indices.len()*4+texture.rgba.len();
                if cost>scene.remaining_bytes()||impostor_bytes+cost>8*1024*1024{continue;}
                let name=format!("mt_lod:{}",g.id);
                let mesh=xray_rust::render::Mesh{vertices,indices,material:xray_rust::render::Material{name:name.clone(),texture,mode:DrawMode::Cutout(96)}};
                if mesh.validate().is_err(){continue;}
                scene.impostors.insert(g.id,xray_rust::render::impostor::Group{center:g.center,radius:g.radius,normals:g.normals});
                scene.impostor_meshes.insert(scene.meshes.len(),g.id);
                scene.surface_properties.insert(name,xray_rust::render::SurfaceProperties{clamped:true,shadowless:true,emission:0,legacy_metal:false,legacy_glass:false});
                scene.meshes.push(mesh);impostor_bytes+=cost;
            }
            println!("XRAY_MT_LOD: groups={}; bytes={impostor_bytes}",scene.impostors.len());
            if world.hom.len().saturating_mul(36)<=scene.remaining_bytes(){scene.hom=world.hom;}
            scene.topology=world.portals.and_then(|portals|xray_rust::render::portal::Topology::new(world.sector_count,portals.into_iter().map(|p|xray_rust::render::portal::Portal{sectors:p.sectors,vertices:p.vertices}).collect()));
            if std::env::var("XRAY_ARCHIVE_STREAM").as_deref()==Ok("1"){
                let paths=scene.meshes.iter().filter_map(|m|{
                    if !matches!(m.material.mode,DrawMode::Opaque){return None;}
                    let id=m.material.name.parse::<usize>().ok()?;
                    let p=world.surfaces.get(id)?.base.as_ref()?;
                    Some((m.material.name.clone(),p.clone()))
                }).collect::<BTreeMap<_,_>>();
                if !paths.is_empty(){
                    let root=install.root().to_path_buf();
                    scene.archive=Some(xray_rust::render::archive::spawn(paths,move||{
                        let install=xray_rust::upstream::native::Installation::open(&root);
                        move |path:&str,side:u32|->Result<Texture,String>{
                            let install=install.as_ref().map_err(|e|e.clone())?;
                            let t=install.decoded_texture_sized(path,side)?;
                            Ok(Texture{width:t.width,height:t.height,rgba:t.pixels})
                        }
                    }));
                }
            }
            let mut terrain_gpu_count=0;let mut terrain_gpu_bytes=0;
            for (key,(mask,atlas,scale)) in terrain_gpu{let cost=mask.rgba.len()+atlas.rgba.len();if cost<=scene.remaining_bytes(){terrain_gpu_bytes+=cost;terrain_gpu_count+=1;scene.height_maps.insert(key.clone(),std::sync::Arc::new(mask));scene.detail_maps.insert(key,xray_rust::render::DetailTexture{texture:std::sync::Arc::new(atlas),scale});}else{eprintln!("XRAY_TERRAIN_BUDGET_SKIP: {key}");}}
            println!("XRAY_TERRAIN_GPU: surfaces={terrain_gpu_count}; bytes={terrain_gpu_bytes}; budget={terrain_budget}");
            if std::env::var("XRAY_DISABLE_LOCAL_LIGHTS").as_deref()!=Ok("1"){
                scene.lights=world.lights.iter().filter_map(|l|xray_rust::render::lighting::LocalLight{position:l.position,color:l.color,range:l.range,direction:l.direction,cone:l.cone,attenuation:l.attenuation}.validated()).collect();
            }
            println!("XRAY_LEVEL_LIGHTS: authored={}; accepted={}; spot={}",world.lights.len(),scene.lights.len(),scene.lights.iter().filter(|l|l.cone.is_some()).count());
            for mesh in &scene.meshes{
                let key=&mesh.material.name;
                let id=key.strip_prefix("terrain:").or_else(||key.strip_prefix("foliage:")).unwrap_or(key);
                if let Some(s)=id.parse::<usize>().ok().and_then(|i|world.surfaces.get(i)){
                    scene.surface_properties.insert(key.clone(),xray_rust::render::SurfaceProperties{clamped:s.clamped,shadowless:s.shadowless,emission:s.emission,legacy_metal:xray_rust::render::pbr::legacy_profile(&s.name,mesh.material.mode)[0]>0.5||xray_rust::render::pbr::legacy_profile(&s.shader_name,mesh.material.mode)[0]>0.5,legacy_glass:xray_rust::render::pbr::is_glass(&s.name)||xray_rust::render::pbr::is_glass(&s.shader_name)});
                }
            }
            println!("XRAY_MATERIAL_FLAGS: clamped={}; shadowless={}; emissive={}",scene.surface_properties.values().filter(|s|s.clamped).count(),scene.surface_properties.values().filter(|s|s.shadowless).count(),scene.surface_properties.values().filter(|s|s.emission!=0).count());
            report(0.47,"normal maps")?;
            // Optional linear normal maps: bounded by both quality and remaining scene budget.
            let normal_cap=quality.normal_budget().min(scene.remaining_bytes());
            let mut used=0usize;let mut pairs=BTreeMap::<(String,String),Option<std::sync::Arc<Texture>>>::new();
            if std::env::var("XRAY_DISABLE_BUMP").as_deref()!=Ok("1"){
                for mesh in &scene.meshes{
                    let key=&mesh.material.name;
                    if (mesh.material.mode.transparent()&&!matches!(mesh.material.mode,DrawMode::Water))||key.starts_with("terrain:")||key.starts_with("foliage:"){continue;}
                    let Some(pair)=key.parse::<usize>().ok().and_then(|i|world.surfaces.get(i)).and_then(|s|s.bump.as_ref())else{continue;};
                    if !pairs.contains_key(pair){
                        let data=if normal_cap.saturating_sub(used)<4{None}else{
                            read(&pair.0).and_then(|n|read(&pair.1).and_then(|e|xray_rust::render::normal::decode_pair_sized(&n,&e,quality.normal_side()))).ok().filter(|t|used+t.rgba.len()<=normal_cap).map(std::sync::Arc::new)
                        };
                        if let Some(t)=&data{used+=t.rgba.len();}
                        pairs.insert(pair.clone(),data);
                    }
                    if let Some(t)=pairs.get(pair).and_then(Option::as_ref){scene.normal_maps.insert(key.clone(),t.clone());}
                }
            }
            println!("XRAY_BUMP: surfaces={}; unique_pairs={}; bytes={used}; budget={normal_cap}",scene.normal_maps.len(),pairs.values().filter(|p|p.is_some()).count());
            report(0.48,"height maps")?;
            let height_cap=scene.remaining_bytes().min(2*1024*1024);
            let mut height_used=0usize;let mut height_cache=BTreeMap::<String,Option<std::sync::Arc<Texture>>>::new();
            if std::env::var("XRAY_PARALLAX").as_deref()==Ok("1"){
                for mesh in &scene.meshes{
                    let key=&mesh.material.name;
                    if !matches!(mesh.material.mode,DrawMode::Opaque)||!scene.normal_maps.contains_key(key){continue;}
                    let Some(s)=key.parse::<usize>().ok().and_then(|i|world.surfaces.get(i)).filter(|s|s.parallax)else{continue;};
                    let Some((_,path))=s.bump.as_ref()else{continue;};
                    if !height_cache.contains_key(path){
                        let t=sized(path,128).and_then(|t|xray_rust::render::normal::decode_height(&t)).ok().filter(|t|height_used+t.rgba.len()<=height_cap).map(std::sync::Arc::new);
                        if let Some(t)=&t{height_used+=t.rgba.len();}height_cache.insert(path.clone(),t);
                    }
                    if let Some(t)=height_cache.get(path).and_then(Option::as_ref){scene.height_maps.insert(key.clone(),t.clone());}
                }
            }
            println!("XRAY_PARALLAX: surfaces={}; bytes={height_used}; budget={height_cap}",scene.height_maps.keys().filter(|k|!k.starts_with("terrain:")).count());
            report(0.49,"detail maps")?;
            let detail_cap=scene.remaining_bytes().min(match quality{ xray_rust::render::world::Quality::Low=>4,xray_rust::render::world::Quality::Medium=>8,xray_rust::render::world::Quality::High=>12}*1024*1024);
            let mut detail_used=0usize;let mut detail_cache=BTreeMap::<String,Option<std::sync::Arc<Texture>>>::new();
            if std::env::var("XRAY_DISABLE_DETAIL").as_deref()!=Ok("1"){
                for mesh in &scene.meshes{
                    let key=&mesh.material.name;
                    if mesh.material.mode.transparent(){continue;}
                    let Some((path,scale))=key.parse::<usize>().ok().and_then(|i|world.surfaces.get(i)).and_then(|s|s.detail.as_ref())else{continue;};
                    if !detail_cache.contains_key(path){
                        let t=sized(path,quality.normal_side()).ok().filter(|t|detail_used+t.rgba.len()<=detail_cap).map(std::sync::Arc::new);
                        if let Some(t)=&t{detail_used+=t.rgba.len();}detail_cache.insert(path.clone(),t);
                    }
                    if let Some(t)=detail_cache.get(path).and_then(Option::as_ref){scene.detail_maps.insert(key.clone(),xray_rust::render::DetailTexture{texture:t.clone(),scale:*scale});}
                }
            }
            println!("XRAY_DETAIL_MAPS: surfaces={}; bytes={detail_used}; budget={detail_cap}",scene.detail_maps.keys().filter(|k|!k.starts_with("terrain:")).count());
            report(0.50,"finalizing materials")?;
            // Extra scene headroom only, after existing material allocations.
            let bump_budget=scene.remaining_bytes().saturating_sub(24*1024*1024).min(8*1024*1024);
            let mut terrain_bump_bytes=0usize;let mut terrain_bump_layers=0usize;let mut terrain_bump_count=0usize;
            if std::env::var("XRAY_DISABLE_BUMP").as_deref()!=Ok("1"){
                for mesh in &scene.meshes{
                    let key=&mesh.material.name;
                    let Some(surface)=key.strip_prefix("terrain:").and_then(|k|k.parse::<usize>().ok()).and_then(|i|world.surfaces.get(i))else{continue;};
                    let Some(detail)=scene.detail_maps.get(key)else{continue;};
                    if !scene.height_maps.contains_key(key){continue;}
                    let side=detail.texture.width/2-2;
                    let cost=detail.texture.rgba.len();
                    if cost>bump_budget.saturating_sub(terrain_bump_bytes){continue;}
                    let layers:[Option<Texture>;4]=std::array::from_fn(|i|{
                        let path=surface.layers[i].as_deref()?;
                        let (a,b)=install.model_bump_pair(path)?;
                        let main=read(&a).ok()?;let correction=read(&b).ok()?;
                        xray_rust::render::normal::decode_pair_sized(&main,&correction,side).ok()
                    });
                    if let Ok(atlas)=xray_rust::render::normal::terrain_atlas(std::array::from_fn(|i|layers[i].as_ref()),side){
                        terrain_bump_layers+=layers.iter().flatten().count();terrain_bump_bytes+=atlas.rgba.len();terrain_bump_count+=1;
                        scene.normal_maps.insert(key.clone(),std::sync::Arc::new(atlas));
                    }
                }
            }
            println!("XRAY_TERRAIN_BUMP: surfaces={terrain_bump_count}; layers={terrain_bump_layers}; bytes={terrain_bump_bytes}; budget={bump_budget}");
            install.texture_cache_report();
            let (center,radius)=scene.bounds()?;
            println!("XRAY_WORLD: level={level}; quality={quality:?}; batches={}; fallback={missing}; terrain_baked={terrain_baked}; terrain_fallback={terrain_fallback}; center={center:?}; radius={radius}",scene.meshes.len());

    Ok((scene,session))
}

#[cfg(feature="native-xrf")]
fn install_material_library(install:&xray_rust::upstream::native::Installation,world:&mut xray_rust::physics::CollisionWorld){
    use xray_rust::physics::material::{Library,Surface};
    let result=install.game_materials().and_then(|rows|{
        let mut skipped=0usize;
        let rows=rows.into_iter().filter_map(|(id,[friction,damping,spring,bounce,flotation,sound_transmission])|{
            let m=Surface{friction,damping,spring,bounce,flotation,sound_transmission};
            if m.valid(){Some((id,m))}else{skipped+=1;None}
        }).collect::<Vec<_>>();
        let lib=Library::new(rows)?;println!("XRAY_GAME_MATERIALS: resolved={}; invalid={skipped}; player_flotation=true",lib.len());Ok(lib)
    });
    match result{Ok(lib)=>world.install_materials(lib),Err(e)=>eprintln!("XRAY_GAME_MATERIALS_FALLBACK: {e}")}
}
