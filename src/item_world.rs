//! Load a bounded subset of authored ground-item models for the separate inventory preview.
use std::collections::BTreeMap;
use xray_rust::{game::inventory::Owner,render::{Scene,Vertex,gpu::inventory::{InventoryView,ItemMesh}},upstream::native::Installation};

pub fn attach(install:&Installation,level:&str,scene:&mut Scene,feet:[f32;3])->Result<InventoryView,String>{
    let budget=scene.remaining_bytes().min(16*1024*1024);
    let report=install.load_inventory(level)?;
    let inv=report.inventory;
    let mut items=inv.items().filter(|i|i.owner==Owner::Ground).collect::<Vec<_>>();
    let dist=|p:[f32;3]|p.iter().zip(feet).map(|(a,b)|(a-b).powi(2)).sum::<f32>();
    items.sort_by(|a,b|dist(a.position).total_cmp(&dist(b.position)));
    let mut cache=BTreeMap::new();let mut tex_bytes=0;let mut added=0usize;let mut visuals=Vec::new();
    for i in items.into_iter().filter(|i|dist(i.position)<=180.*180.).take(64){
        let Some(reference)=inv.definition(&i.section).and_then(|d|d.visual.as_deref()) else{continue;};
        let Ok(path)=install.resolve_model(reference) else{continue;};
        let Ok(parts)=install.object_meshes(&path) else{continue;};
        let Ok(mut meshes)=parts.iter().map(|p|crate::objects::mesh(install,p,None,&mut cache,&mut tex_bytes)).collect::<Result<Vec<_>,_>>() else{continue;};
        let cost:usize=meshes.iter().map(|m|m.vertices.len()*std::mem::size_of::<Vertex>()+m.indices.len()*4+m.material.texture.rgba.len()).sum();
        if added+cost>budget||scene.meshes.len()+meshes.len()>4096{continue;}
        // Translation-only visual preview; no dynamic item orientation or physics.
        for m in &mut meshes{for v in &mut m.vertices{for k in 0..3{v.position[k]+=i.position[k];}}}
        let first=scene.meshes.len();
        scene.meshes.extend(meshes);
        visuals.push(ItemMesh{id:i.id,meshes:(first..scene.meshes.len()).collect(),position:i.position});
        added+=cost;
    }
    scene.bounds()?;
    println!("XRAY_ITEM_WORLD: rendered_ground_items={}; unresolved={}; preview_mesh_bytes={added}",visuals.len(),report.unresolved);
    Ok(InventoryView::new(inv,visuals))
}
