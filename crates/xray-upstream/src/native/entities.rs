//! Read-only spawn and skeletal model integration, in engine coordinates.
use super::{Installation,PreviewMesh,MAX_RESOURCE,err,read_ogf};
use xray_game::{Entity,Kind,Life,Registry};
use xrf_spawn::AlifeClass;
use xrf_visual::{VisualPacker,VisualPackage,VisualSection,VisualTransform,VisualDependencies,VisualMotions,VisualRestPose,VisualPoser};
use xrf_vfs::XrayAssetType;

/// Session-local parsed OMF reuse. Cache identity includes the resolved
/// physical container, not just the logical name. Source-size accounting
/// and entry caps bound retention; decoded heap size is not measured here.
#[derive(Default)]
pub struct MotionBankCache{
    rows:std::collections::VecDeque<(xrf_vfs::XrayAsset,usize,std::sync::Arc<xrf_omf::OmfFile>)>,
    bytes:usize,hits:usize,reads:usize,
}
impl MotionBankCache{
    fn load(&mut self,install:&Installation,asset:&xrf_vfs::XrayAsset)->Option<(usize,std::sync::Arc<xrf_omf::OmfFile>)>{
        if let Some(i)=self.rows.iter().position(|(key,_,_)|key==asset){
            let row=self.rows.remove(i)?;let result=(row.1,row.2.clone());self.rows.push_back(row);self.hits+=1;return Some(result);
        }
        let start=std::time::Instant::now();
        let raw=install.search.read_asset(asset).ok()?;let size=raw.len();
        if size>MAX_RESOURCE{return None;}
        self.reads+=1;
        let bank=std::sync::Arc::new(xrf_omf::OmfFile::read_from_bytes(raw).ok()?);
        println!("XRAY_OMF_READ: bytes={size}; ms={}",start.elapsed().as_millis());
        const LIMIT:usize=64*1024*1024;
        if size<=LIMIT{
            while self.rows.len()>=16||self.bytes.saturating_add(size)>LIMIT{
                let Some((_,n,_))=self.rows.pop_front()else{break;};self.bytes-=n;
            }
            self.rows.push_back((asset.clone(),size,bank.clone()));self.bytes+=size;
        }
        Some((size,bank))
    }
    fn referenced(&mut self,install:&Installation,deps:&VisualDependencies)->Vec<std::sync::Arc<xrf_omf::OmfFile>>{
        let mut seen=Vec::<xrf_vfs::XrayAsset>::new();let mut result=Vec::new();let mut total=0usize;
        for asset in deps.motions.iter().flat_map(|d|d.resolution.get_assets()).take(16){
            if seen.iter().any(|a|a==asset){continue;}seen.push(asset.clone());
            let Some((size,bank))=self.load(install,asset)else{continue;};
            if total.saturating_add(size)>MAX_RESOURCE{continue;}
            total+=size;result.push(bank);
        }
        result
    }
    pub fn report(&self){println!("XRAY_OMF_CACHE: hits={}; reads={}; entries={}; retained_source_bytes={}",self.hits,self.reads,self.rows.len(),self.bytes);}
}
fn legacy_sample_count(frames:usize,vertices:usize,budget:usize)->usize{
    let Some(stride)=vertices.checked_mul(12).filter(|n|*n>0)else{return 0;};
    frames.min(90).min(budget/stride)
}
pub struct SpawnReport {pub registry:Registry,pub total:u32,pub skipped:usize,pub invalid:usize}
impl Installation{
    pub fn load_entities(&self,level:&str)->Result<SpawnReport,String>{
        if level.is_empty()||!level.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'){return Err("invalid level name".into());}
        let placed=self.level_objects(level)?;
        let project=xrf_ltx_project::LtxProject::open_lean_at_search_opt(".", &self.search,Some("configs"),xrf_ltx_project::LtxProjectOptions::default()).ok();
        let system=project.as_ref().and_then(|p|p.system_ltx().ok());
        let mut registry=Registry::default();let mut invalid=0;let mut config_visuals=0usize;let mut props=0usize;let mut doors=0usize;
        for (i,o) in placed.objects.iter().enumerate(){
            let h=&o.header;
            let class=o.inherited.get_class();
            let door_name=format!("{} {}",h.name,h.section).to_ascii_lowercase();
            let kind=match class {
                AlifeClass::SeActor=>Kind::Actor,
                AlifeClass::SimSquadScripted=>Kind::Squad,
                AlifeClass::SeStalker|AlifeClass::SeMonster|AlifeClass::CseAlifeTrader=>Kind::Npc,
                AlifeClass::CseAlifeObjectPhysic|AlifeClass::CseAlifePhSkeletonObject|AlifeClass::CseAlifeDynamicObjectVisual|AlifeClass::CseAlifeObjectHangingLamp|AlifeClass::CseAlifeObjectBreakable|AlifeClass::CseAlifeInventoryBox=>{
                    if door_name.contains("door") {Kind::Door}else{Kind::Prop}
                }
                c if c.is_inventory_item()=>Kind::Item,
                _=>Kind::Other,
            };
            let transform=VisualTransform::of_spawn(&h.position,&h.direction).mirrored().to_matrix();
            let visual=o.inherited.get_visual().filter(|s|!s.trim().is_empty()).map(str::to_owned).or_else(||{
                let v=system.as_ref().and_then(|c|c.ltx.get_from(&h.section,"visual")).map(str::trim).filter(|s|!s.is_empty()).map(str::to_owned);
                if v.is_some(){config_visuals+=1;}v
            });
            if kind==Kind::Prop&&visual.is_some(){props+=1;}
            if kind==Kind::Door&&visual.is_some(){doors+=1;}
            let e=Entity{id:i as u32,spawn_id:h.spawn_id,section:h.section.clone(),name:h.name.clone(),kind,
                position:[h.position.x,h.position.y,h.position.z],transform,visual,
                health:o.inherited.get_creature().map(|c|c.update_health).filter(|v|v.is_finite()),
                attached:h.has_parent(),life:Life::Offline};
            if registry.insert(e).is_err(){invalid+=1;}
        }
        println!("XRAY_ENTITY_MODELS: props={props}; doors={doors}; config_visuals={config_visuals}");
        Ok(SpawnReport{registry,total:placed.total,skipped:placed.skipped.len(),invalid})
    }
    pub fn resolve_model(&self,reference:&str)->Result<String,String>{
        let r=self.search.resolve(XrayAssetType::Ogf,reference).map_err(err)?;
        r.get_asset().map(|a|a.get_logical_path().as_str().to_owned()).ok_or_else(||format!("model missing: {reference}"))
    }
    pub fn object_meshes(&self,path:&str)->Result<Vec<PreviewMesh>,String>{
        let ogf=read_ogf(self.read(path,MAX_RESOURCE)?)?;
        packed_meshes(&VisualPacker::pack(&ogf))
    }
    pub fn motions(&self,path:&str)->Result<Vec<String>,String>{
        let ogf=read_ogf(self.read(path,MAX_RESOURCE)?)?;
        let package=VisualPacker::pack(&ogf);
        let deps=VisualDependencies::resolve(&package.description,&self.search);
        let motions=VisualMotions::of(&ogf).ok_or("model has no complete skeleton")?;
        Ok(motions.list_names(&self.search,&deps))
    }
    pub fn animate(&self,path:&str,name:&str)->Result<AnimatedModel,String>{
        self.animate_budgeted(path,name,MAX_RESOURCE,&mut MotionBankCache::default())
    }
    pub fn animate_budgeted(&self,path:&str,name:&str,budget:usize,cache:&mut MotionBankCache)->Result<AnimatedModel,String>{
        let (meshes,mut rows)=self.legacy_batch(path,&[name.to_owned()],budget,cache,false)?;
        let (_,clip)=rows.pop().ok_or("no supported motion")?;
        let clip=clip?;
        Ok(AnimatedModel{meshes,frames:clip.frames,seconds:clip.seconds,name:clip.name})
    }
    /// Prepare all startup fallback clips from one OGF and one resolved bank set.
    /// Secondary authored variants are not baked here; a runtime loader is future work.
    pub fn npc_legacy_batch(&self,path:&str,requested:&[String],budget:usize,cache:&mut MotionBankCache)->Result<(Vec<PreviewMesh>,Vec<(String,LegacyClip)>),String>{
        let (meshes,rows)=self.legacy_batch(path,requested,budget.min(768*1024),cache,true)?;
        Ok((meshes,rows.into_iter().filter_map(|(key,clip)|clip.ok().map(|c|(key,c))).collect()))
    }
    fn legacy_batch(&self,path:&str,requested:&[String],budget:usize,cache:&mut MotionBankCache,npc:bool)->Result<(Vec<PreviewMesh>,Vec<(String,Result<LegacyClip,String>)>),String>{
        let start=std::time::Instant::now();
        let ogf=read_ogf(self.read(path,MAX_RESOURCE)?)?;
        let package=VisualPacker::pack(&ogf);
        let meshes=packed_meshes(&package)?;
        let vertices:usize=meshes.iter().map(|m|m.positions.len()).sum();
        if npc&&legacy_sample_count(2,vertices,budget)<2{return Ok((meshes,vec![]));}
        let motions=VisualMotions::of(&ogf).ok_or("model has no complete skeleton")?;
        let deps=VisualDependencies::resolve(&package.description,&self.search);
        let referenced=cache.referenced(self,&deps);
        let banks=motions.embedded.iter().chain(referenced.iter().map(|f|&f.bank)).collect::<Vec<_>>();
        let available=banks.iter().flat_map(|b|b.list_motion_names()).map(str::to_owned).collect::<Vec<_>>();
        let names=motions.bones.iter().map(|b|b.name.clone()).collect::<Vec<_>>();
        let mut rows=Vec::new();let mut remaining=budget.min(MAX_RESOURCE);
        // Account for attempted work too, including a clip that fails during posing.
        let mut pose_work=300_000usize;let mut bone_work=500_000usize;
        let mut seen=std::collections::BTreeSet::new();
        println!("XRAY_NPC_LEGACY_PREP: model={path}; npc={npc}; banks={}; vertices={vertices}; ms={}",banks.len(),start.elapsed().as_millis());
        for key in requested.iter().filter(|k|seen.insert(k.as_str())).take(if npc{8}else{35}){
            let started=std::time::Instant::now();
            let result=(||->Result<LegacyClip,String>{
                let name=match key.as_str(){
                    "auto-idle"|"auto-walk"|"auto-run"=>{
                        let mode=match key.as_str(){"auto-walk"=>xray_game::Motion::Walk,"auto-run"=>xray_game::Motion::Run,_=>xray_game::Motion::Idle};
                        xray_game::select_clip(&available,mode).ok_or("no matching motion")?.to_owned()
                    },_=>key.clone()
                };
                let (bank,motion)=banks.iter().find_map(|bank|bank.find_motion(&name).map(|m|(*bank,m))).ok_or("motion not found")?;
                let desc=xrf_visual::VisualMotionBaker::describe(&motions.bones,&motions.binds,&bank.parts,motion).map_err(err)?;
                let bone_count=desc.bone_count as usize;let count=desc.frame_count as usize;
                if bone_count==0||bone_count>256||count==0||count>3600||!desc.duration.is_finite()||desc.duration<=0.||count.saturating_mul(bone_count)>500_000{return Err("motion exceeds pose budget".into());}
                if !package.description.submeshes.iter().any(|s|s.geometry().is_some_and(|g|g.skin.is_some())){return Err("model has no supported skin".into());}
                if package.description.bones.len()!=bone_count||!package.description.bones.iter().all(|b|b.bind_transform.is_some()){return Err("incomplete model bind transforms".into());}
                let samples=if npc{npc_legacy_samples(count,vertices,remaining,pose_work)}else{legacy_sample_count(count,vertices,remaining)};
                if samples==0{return Err("animation frame budget exceeded".into());}
                if npc{
                    let work=count.saturating_mul(bone_count);
                    if work>bone_work{return Err("NPC legacy bone work budget exceeded".into());}
                    bone_work-=work;pose_work=pose_work.saturating_sub(samples.saturating_mul(vertices));
                }
                let baked=xrf_visual::VisualMotionBaker::bake(&motions.bones,&motions.binds,&bank.parts,motion).map_err(err)?;
                let stride=bone_count*VisualTransform::FLOATS;
                if baked.transforms.len()!=count*stride{return Err("motion transform count mismatch".into());}
                let mut frames=Vec::with_capacity(samples);
                for i in 0..samples{
                    let frame=i*count/samples;
                    let floats=&baked.transforms[frame*stride..(frame+1)*stride];
                    if floats.iter().any(|v|!v.is_finite()){return Err("nonfinite bone transform".into());}
                    let pose=VisualRestPose::of_floats(names.clone(),floats).ok_or("invalid motion pose")?;
                    let posed=VisualPoser::pose(&package,Some(&pose));
                    let parts=packed_meshes(&posed)?;
                    if parts.len()!=meshes.len()||parts.iter().zip(&meshes).any(|(a,b)|a.positions.len()!=b.positions.len()||a.indices!=b.indices){return Err("animated topology changed".into());}
                    frames.push(parts.into_iter().map(|p|p.positions).collect());
                }
                remaining=remaining.saturating_sub(samples.saturating_mul(vertices).saturating_mul(12));
                Ok(LegacyClip{frames,seconds:desc.duration,name})
            })();
            match &result{
                Ok(c)=>println!("XRAY_NPC_CLIP_LOAD: model={path}; key={key}; motion={}; path=legacy; frames={}; ms={}; status=ready",c.name,c.frames.len(),started.elapsed().as_millis()),
                Err(e)=>println!("XRAY_NPC_CLIP_LOAD: model={path}; key={key}; path=legacy; ms={}; status=rejected; reason={e}",started.elapsed().as_millis())
            }
            rows.push((key.clone(),result));
        }
        Ok((meshes,rows))
    }
}
pub struct LegacyClip{pub frames:Vec<Vec<Vec<[f32;3]>>>,pub seconds:f32,pub name:String}
fn npc_legacy_samples(frames:usize,vertices:usize,budget:usize,work:usize)->usize{
    if vertices==0{return 0;}
    let n=legacy_sample_count(frames,vertices,budget/3).min(12).min(work/vertices);
    if n<2&&frames>1{0}else{n}
}
pub struct AnimatedModel{pub meshes:Vec<PreviewMesh>,pub frames:Vec<Vec<Vec<[f32;3]>>>,pub seconds:f32,pub name:String}
fn section(p:&VisualPackage,s:VisualSection)->Result<&[u8],String>{
    let start=s.byte_offset as usize;
    let end=start.checked_add(s.byte_length as usize).ok_or("section overflow")?;
    p.buffer.get(start..end).ok_or_else(||"section out of range".into())
}
fn floats(p:&VisualPackage,s:VisualSection)->Result<Vec<f32>,String>{
    let b=section(p,s)?;if b.len()%4!=0{return Err("unaligned float section".into());}
    Ok(b.chunks_exact(4).map(|x|f32::from_le_bytes(x.try_into().unwrap())).collect())
}
fn packed_meshes(p:&VisualPackage)->Result<Vec<PreviewMesh>,String>{
    if p.buffer.len()>96*1024*1024{return Err("packed visual too large".into());}
    let mut meshes=Vec::new();
    for sub in &p.description.submeshes{
        let Some(g)=sub.geometry() else{continue;};
        let pos=floats(p,g.positions)?;let uv=floats(p,g.uvs)?;
        if pos.len()!=g.vertex_count as usize*3||uv.len()!=g.vertex_count as usize*2{return Err("invalid packed vertex count".into());}
        let ib=section(p,g.indices)?;
        let range=g.get_default_level();
        let start=range.start as usize*2;let end=start.checked_add(range.count as usize*2).ok_or("index range overflow")?;
        let mut indices:Vec<u32>=ib.get(start..end).ok_or("index range out of bounds")?.chunks_exact(2).map(|x|u16::from_le_bytes(x.try_into().unwrap()) as u32).collect();
        if indices.is_empty()||indices.len()%3!=0||indices.iter().any(|&i|i>=g.vertex_count){return Err("invalid packed indices".into());}
        // XRF packs mirrored Z and reversed winding; undo both for our engine-space renderer.
        for t in indices.chunks_exact_mut(3){t.swap(1,2);}
        let positions=pos.chunks_exact(3).map(|v|[v[0],v[1],-v[2]]).collect::<Vec<_>>();
        let uv=uv.chunks_exact(2).map(|v|[v[0],v[1]]).collect::<Vec<_>>();
        if positions.iter().flatten().chain(uv.iter().flatten()).any(|x|!x.is_finite()){return Err("nonfinite visual coordinate".into());}
        meshes.push(PreviewMesh{positions,uv,indices,texture:sub.texture_name.clone()});
    }
    if meshes.is_empty()||meshes.len()>128{return Err("no supported packed meshes".into());}
    Ok(meshes)
}

/// Native rig and model-local bone keyframes, not pre-skinned vertex frames.
pub struct SkeletalModel{
    pub rig:xray_game::skeleton::Rig,
    pub clips:std::collections::BTreeMap<String,(xray_game::skeleton::BoneClip,f32)>,
    pub bytes:usize,
    pub masks:std::collections::BTreeMap<String,Vec<f32>>,
    pub metadata:std::collections::BTreeMap<String,xray_game::skeleton::MotionMeta>
}
impl Installation{
    pub fn skeletal_model(&self,path:&str,requested:&[String],budget:usize)->Result<SkeletalModel,String>{
        self.skeletal_model_inner(path,requested,budget,false,&mut MotionBankCache::default()).map(|(_,model)|model)
    }
    pub fn skeletal_model_with_meshes(&self,path:&str,requested:&[String],budget:usize)->Result<(Vec<PreviewMesh>,SkeletalModel),String>{
        self.skeletal_model_with_meshes_cached(path,requested,budget,&mut MotionBankCache::default())
    }
    pub fn skeletal_model_with_meshes_cached(&self,path:&str,requested:&[String],budget:usize,cache:&mut MotionBankCache)->Result<(Vec<PreviewMesh>,SkeletalModel),String>{
        self.skeletal_model_inner(path,requested,budget,true,cache)
    }
    fn skeletal_model_inner(&self,path:&str,requested:&[String],budget:usize,with_meshes:bool,cache:&mut MotionBankCache)->Result<(Vec<PreviewMesh>,SkeletalModel),String>{
        use xray_game::skeleton::{Rig,Influence,BoneClip};
        let ogf=read_ogf(self.read(path,MAX_RESOURCE)?)?;
        let package=VisualPacker::pack(&ogf);
        let motions=VisualMotions::of(&ogf).ok_or("model has no skeleton")?;
        let deps=VisualDependencies::resolve(&package.description,&self.search);
        let bones=&package.description.bones;
        let bone_order=bone_name_order(bones.iter().map(|b|b.name.as_str()),motions.bones.iter().map(|b|b.name.as_str())).ok_or("bone name mapping mismatch")?;
        if bone_order.iter().enumerate().any(|(i,j)|i!=*j){println!("XRAY_NPC_BONE_REMAP: model={path}; bones={}",bone_order.len());}
        let parents=bones.iter().map(|b|b.parent_index.map(|i|i as usize)).collect();
        let binds=bones.iter().map(|b|b.bind_transform.as_ref().map(VisualTransform::to_matrix).ok_or("missing bind transform")).collect::<Result<Vec<_>,_>>()?;
        let mut skins=Vec::new();let mut skinned=false;
        for sub in &package.description.submeshes{
            let Some(g)=sub.geometry()else{continue;};
            if let Some(s)=&g.skin{
                let indices=section(&package,s.indices)?;
                let weights=floats(&package,s.weights)?;
                let count=g.vertex_count as usize;
                if count>100_000||indices.len()!=count*8||weights.len()!=count*4{return Err("skin size mismatch".into());}
                let links=indices.chunks_exact(2).map(|b|u16::from_le_bytes([b[0],b[1]])).collect::<Vec<_>>();
                let influences=links.chunks_exact(4).zip(weights.chunks_exact(4)).map(|(i,w)|Influence{indices:i.try_into().unwrap(),weights:w.try_into().unwrap()}).collect();
                skins.push(Some(influences));skinned=true;
            }else{skins.push(None);}
        }
        if !skinned{return Err("no supported skin".into());}
        let rig=Rig::new(parents,&binds,skins)?.with_names(bones.iter().map(|b|b.name.clone()).collect());
        use xray_game::skeleton::{BonePhysics,BoneShape};
        let mut shapes=Vec::new();
        if let (Some(raw),Some(ik))=(&ogf.bones,&ogf.ik_data){
            if raw.bones.len()==bones.len()&&ik.bones.len()==bones.len()&&raw.bones.iter().zip(bones).all(|(a,b)|a.name.eq_ignore_ascii_case(&b.name)){
                for (bone,record) in ik.bones.iter().enumerate(){
                    let s=&record.shape;if s.flags&4!=0{continue;}
                    macro_rules! v{($p:expr)=>{{let p=&$p;[p.x,p.y,p.z]}};}
                    let shape=match u16::from(s.kind){
                        1=>BoneShape::Box{center:v!(s.obb.center),axes:s.obb.rotation.each_ref().map(|p|[p.x,p.y,p.z]),half:v!(s.obb.half_extents)},
                        2=>BoneShape::Sphere{center:v!(s.sphere.center),radius:s.sphere.radius},
                        3=>BoneShape::Cylinder{center:v!(s.cylinder.center),axis:v!(s.cylinder.direction),height:s.cylinder.height,radius:s.cylinder.radius},
                        _=>continue,
                    };
                    shapes.push(BonePhysics{bone,mass:record.mass,center_of_mass:v!(record.center_of_mass),shape});
                }
            }
        }
        let rig=rig.with_physics(shapes);
        let mut bytes=rig.bytes();if bytes>budget{return Err("rig budget exceeded".into());}
        // Resolve each OMF once per model, instead of re-reading it for
        // every list/describe/bake/metadata request. Keep embedded precedence.
        let referenced=cache.referenced(self,&deps);
        let banks=motions.embedded.iter().chain(referenced.iter().map(|f|&f.bank)).collect::<Vec<_>>();
        let mut names_seen=std::collections::BTreeSet::new();
        let available=banks.iter().flat_map(|bank|bank.list_motion_names()).filter(|n|names_seen.insert(n.to_string())).map(str::to_owned).collect::<Vec<_>>();
        println!("XRAY_OMF_BANKS: model={path}; referenced={}; unique_names={}",referenced.len(),available.len());
        let mut clips=std::collections::BTreeMap::new();let mut sources=std::collections::BTreeMap::<String,String>::new();
        let mut attempted_work=0usize;
        for key in requested.iter().take(35){
            let mut timing=ClipTiming{model:path,key,started:std::time::Instant::now(),samples:0};
            let automatic=match key.as_str(){"auto-idle"=>Some(xray_game::Motion::Idle),"auto-walk"=>Some(xray_game::Motion::Walk),"auto-run"=>Some(xray_game::Motion::Run),_=>None};
            let candidates=if let Some(mode)=automatic{
                let mut pool=available.clone();let mut out=Vec::new();
                for _ in 0..4{
                    let Some(name)=xray_game::select_clip(&pool,mode).map(str::to_owned)else{break;};
                    pool.retain(|n|!n.eq_ignore_ascii_case(&name));out.push(name);
                }out
            }else{available.iter().find(|n|n.as_str()==key.as_str()).cloned().into_iter().collect()};
            for candidate in &candidates{
            let name=candidate.as_str();
            let Some((bank,motion))=banks.iter().find_map(|bank|bank.find_motion(name).map(|m|(*bank,m)))else{continue;};
            if automatic.is_some()&&motion.definition.flags&1!=0{continue;}
            let Ok(desc)=xrf_visual::VisualMotionBaker::describe(&motions.bones,&motions.binds,&bank.parts,motion)else{continue;};
            let count=desc.frame_count as usize;let n=bones.len();
            if desc.bone_count as usize!=n||count==0||count>3600||count.saturating_mul(n)>500_000||!desc.duration.is_finite()||desc.duration<=0.{continue;}
            let samples=skeletal_samples(count,n,budget.saturating_sub(bytes),automatic.is_some());
            if samples==0{continue;}
            let work=count.saturating_mul(n);
            if attempted_work.saturating_add(work)>2_000_000{continue;}
            attempted_work+=work;
            let Ok(baked)=xrf_visual::VisualMotionBaker::bake(&motions.bones,&motions.binds,&bank.parts,motion)else{continue;};
            let stride=n*VisualTransform::FLOATS;
            if baked.transforms.len()!=count*stride{continue;}
            let mut frames=Vec::with_capacity(samples);
            for i in 0..samples{
                let frame=if samples==1{0}else{i*(count-1)/(samples-1)};
                let raw=&baked.transforms[frame*stride..(frame+1)*stride];
                let world=bone_order.iter().map(|&index|VisualTransform::from_floats(raw[index*12..(index+1)*12].try_into().unwrap()).to_matrix()).collect::<Vec<_>>();
                let Some(local)=rig.local_pose(&world)else{break;};frames.push(local);
            }
            if frames.len()!=samples{continue;}
            timing.samples=frames.len();let clip=BoneClip{frames};bytes+=clip.bytes();clips.insert(key.clone(),(clip,desc.duration));sources.insert(key.clone(),name.to_owned());
            break;
            }
        }
        if clips.is_empty(){return Err("no supported skeletal clip".into());}
        // Match the source precedence of VisualMotions::bake_named:
        // embedded first, then each resolved OMF. Retain only validated masks.
        let mut masks=std::collections::BTreeMap::new();let mut metadata=std::collections::BTreeMap::new();
        let mut seen=std::collections::BTreeSet::new();
        for bank in banks{
            for (key,name) in &sources{
                if seen.contains(key){continue;}
                let Some(motion)=bank.find_motion(name)else{continue;};
                seen.insert(key.clone());
                use xray_game::skeleton::{MotionMeta,MotionMark};
                let d=&motion.definition;
                let mut meta=MotionMeta{flags:d.flags,power:d.power,accrue:d.get_engine_accrue(),falloff:d.get_engine_falloff(),..Default::default()};
                if let Some((clip,seconds))=clips.get(key){
                    let speed=d.get_playback_speed();
                    if d.flags&(1<<5)!=0{
                        meta.root_speed=rig.root_speed(clip,*seconds);meta.root_yaw=rig.root_yaw(clip);
                        if let Some(c)=rig.root_curve(clip,*seconds){let cost=c.bytes();if bytes.saturating_add(cost)<=budget{bytes+=cost;meta.root_curve=Some(std::sync::Arc::new(c));}}
                    }
                    for mark in d.marks.iter().take(32){
                        if mark.name.is_empty()||mark.name.len()>96{continue;}
                        for &(from,to) in mark.intervals.iter().take(32){
                            let (start,end)=(from/speed,to/speed);
                            if !start.is_finite()||!end.is_finite()||start<0.||end<start||end>*seconds+0.001||meta.marks.len()>=64{continue;}
                            let cost=std::mem::size_of::<MotionMark>()+mark.name.len();
                            if bytes.saturating_add(cost)>budget{continue;}
                            bytes+=cost;meta.marks.push(MotionMark{name:mark.name.clone(),start,end});
                        }
                    }
                }
                if matches!(key.as_str(),"auto-walk"|"auto-run"){
                    if let Some((clip,seconds))=clips.get(key){
                        let measured=rig.measured_root_speed(clip,*seconds);
                        let range=if key=="auto-walk"{0.5..=2.5}else{2.5..=6.};
                        let reason=if d.flags&(1<<5)==0{"no_rootmover_flag"}
                            else if measured.is_none(){"missing_root_samples"}
                            else if meta.root_speed.is_none(){"in_place_or_speed_outside_limits"}
                            else if !meta.root_speed.is_some_and(|s|range.contains(&s)){"navigation_speed_outside_limits"}
                            else if meta.root_curve.is_none(){"mean_speed_only_curve_rejected_or_budget"}
                            else{"curve_ready"};
                        println!("XRAY_ROOT_CLIP: model={path}; slot={key}; motion={name}; flags=0x{:08x}; measured_speed={measured:?}; samples={}; status={reason}",d.flags,clip.frames.len());
                    }
                }
                metadata.insert(key.clone(),meta);
                // Original FX targets a bone subtree; cycle targets a partition.
                // NoMix and auto-selected base cycles keep their previous path.
                if key.starts_with("auto-")||d.flags&0b100!=0{continue;}
                let mask=if d.flags&1!=0{
                    let target=if d.bone_or_part==u16::MAX{Some(u16::MAX)}else{bone_order.iter().position(|&i|i==d.bone_or_part as usize).map(|i|i as u16)};
                    target.and_then(|i|rig.fx_mask(i))
                }else{
                    bank.parts.get(d.bone_or_part as usize).and_then(|part|rig.partition_mask(part.list_bone_names()))
                };
                if let Some(mask)=mask{
                    let cost=mask.len()*std::mem::size_of::<f32>();
                    if bytes.saturating_add(cost)<=budget{bytes+=cost;masks.insert(key.clone(),mask);}
                }
            }
            if seen.len()==sources.len(){break;}
        }
        for key in ["auto-walk","auto-run"]{
            if !clips.contains_key(key){println!("XRAY_ROOT_CLIP: model={path}; slot={key}; status=clip_missing_or_rejected");}
            else if !metadata.contains_key(key){println!("XRAY_ROOT_CLIP: model={path}; slot={key}; status=definition_unresolved");}
        }
        let parts=if with_meshes{packed_meshes(&package)?}else{Vec::new()};
        Ok((parts,SkeletalModel{rig,clips,bytes,masks,metadata}))
    }
}

fn bone_name_order<'a>(packed:impl IntoIterator<Item=&'a str>,motion:impl IntoIterator<Item=&'a str>)->Option<Vec<usize>>{
    let mut by_name=std::collections::BTreeMap::new();
    for (i,name) in motion.into_iter().enumerate(){
        if name.is_empty()||i>=256||by_name.insert(name.to_ascii_lowercase(),i).is_some(){return None;}
    }
    let mut order=Vec::new();
    for name in packed{order.push(by_name.remove(&name.to_ascii_lowercase())?);}
    (!order.is_empty()&&by_name.is_empty()).then_some(order)
}
fn skeletal_samples(frames:usize,bones:usize,remaining:usize,primary:bool)->usize{
    let Some(stride)=bones.checked_mul(std::mem::size_of::<xray_game::skeleton::Joint>()).filter(|n|*n>0)else{return 0;};
    let full=remaining/stride;
    let share=if primary{(full/3).max(2).min(full)}else{full};
    let n=frames.min(60).min(share);
    if frames>1&&n<2{0}else{n}
}
struct ClipTiming<'a>{model:&'a str,key:&'a str,started:std::time::Instant,samples:usize}
impl Drop for ClipTiming<'_>{fn drop(&mut self){
    println!("XRAY_NPC_CLIP_LOAD: model={}; key={}; path=skeletal; frames={}; ms={}; status={}",self.model,self.key,self.samples,self.started.elapsed().as_millis(),if self.samples>0{"ready"}else{"skipped"});
}}
#[cfg(test)]
mod loading_budget_tests{
    use super::*;
    #[test]fn names_allow_reordered_bones_but_reject_ambiguity(){
        assert_eq!(bone_name_order(["root","Head"],["head","ROOT"]),Some(vec![1,0]));
        assert!(bone_name_order(["root","root"],["root","head"]).is_none());
        assert!(bone_name_order(["root","head"],["ROOT","root"]).is_none());
        assert!(bone_name_order(["root"],["root","head"]).is_none());
    }
    #[test]fn skeletal_clip_reduces_samples_instead_of_discarding(){
        let stride=40*std::mem::size_of::<xray_game::skeleton::Joint>();
        assert_eq!(skeletal_samples(90,40,stride*18,true),6);
        assert_eq!(skeletal_samples(90,40,stride*2,true),2);
        assert_eq!(skeletal_samples(90,40,stride,true),0);
        assert_eq!(skeletal_samples(1,40,stride,true),1);
    }
    #[test]fn npc_fallback_samples_are_bounded_and_reserve_budget(){
        assert_eq!(npc_legacy_samples(90,1000,768*1024,300_000),12);
        assert_eq!(npc_legacy_samples(90,1000,36000,300_000),0);
        assert_eq!(npc_legacy_samples(90,1000,768*1024,2000),2);
        assert_eq!(npc_legacy_samples(90,1000,768*1024,999),0);
        assert_eq!(npc_legacy_samples(1,1000,768*1024,1000),1);
    }
    #[test]fn legacy_frames_respect_remaining_budget(){
        assert_eq!(legacy_sample_count(90,1000,12000),1);
        assert_eq!(legacy_sample_count(90,1000,11999),0);
        assert_eq!(legacy_sample_count(900,1,1000000),90);
        assert_eq!(legacy_sample_count(90,usize::MAX,usize::MAX),0);
        assert_eq!(legacy_sample_count(90,0,100),0);
    }
}
