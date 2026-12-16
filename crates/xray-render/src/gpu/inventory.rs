//! Experimental interaction with a bounded set of rendered world items.
use super::{GpuMesh,Vec3};
use xray_game::inventory::{Inventory,Id,Owner,nearby};
use xray_script::Story;

pub struct ItemMesh{pub id:Id,pub meshes:Vec<usize>,pub position:[f32;3]}
pub struct InventoryView{pub(super) inventory:Inventory,visuals:Vec<ItemMesh>,pub(super) story:Story,pub(super) campaign:xray_script::campaign::Runtime,last:Option<Id>}
impl InventoryView{
    pub fn new(inventory:Inventory,visuals:Vec<ItemMesh>)->Self{Self{inventory,visuals,story:Story::default(),campaign:Default::default(),last:None}}
    pub fn set_campaign(&mut self,campaign:xray_script::campaign::Runtime){self.campaign=campaign;}
    pub(super) fn campaign_tick(&mut self,dt:f32,feet:[f32;3]){
        if let Err(e)=self.campaign.sample_actor(&mut self.story,feet).and_then(|_|self.campaign.update(&mut self.story,dt)){
            eprintln!("XRAY_CAMPAIGN_PAUSED: {e}");self.campaign.machines.clear();
        }
        // Do not let state-machine events fill the bounded queue during normal play.
        for e in self.story.drain(){println!("XRAY_STORY: {e:?}");}
    }
    pub(super) fn owns_mesh(&self,index:usize)->bool{self.visuals.iter().any(|v|v.meshes.contains(&index))}
    pub(super) fn pick(&mut self,feet:[f32;3])->Result<(),String>{
        let id=self.visuals.iter().filter_map(|v|self.inventory.item(v.id)).filter(|i|i.owner==Owner::Ground&&nearby(i.position,feet))
            .min_by(|a,b|Vec3::from_array(a.position).distance_squared(Vec3::from_array(feet)).total_cmp(&Vec3::from_array(b.position).distance_squared(Vec3::from_array(feet))))
            .map(|i|i.id).ok_or("no rendered item within reach")?;
        self.inventory.pickup(id,feet)?;self.last=Some(id);self.events()
    }
    pub(super) fn drop_last(&mut self,feet:[f32;3])->Result<(),String>{
        let id=self.last.ok_or("no recently picked-up item")?;
        self.inventory.drop_item(id,feet)?;self.last=None;self.events()
    }
    fn events(&mut self)->Result<(),String>{
        let changes=self.inventory.drain();
        xray_script::inventory_events(&mut self.story,&changes)?;
        for e in self.story.drain(){println!("XRAY_STORY: {e:?}");}
        Ok(())
    }
    pub(super) fn refresh(&mut self,meshes:&mut [GpuMesh],queue:&wgpu::Queue){
        for v in &mut self.visuals{
            let Some(item)=self.inventory.item(v.id) else{continue;};
            let delta=Vec3::from_array(item.position)-Vec3::from_array(v.position);
            for &index in &v.meshes{
                let Some(m)=meshes.get_mut(index) else{continue;};
                m.hidden=item.owner!=Owner::Ground;
                if delta!=Vec3::ZERO{
                    for vertex in &mut m.base_vertices{vertex.position=(Vec3::from_array(vertex.position)+delta).to_array();}
                    m.center+=delta;
                    queue.write_buffer(&m.vertices,0,bytemuck::cast_slice(&m.base_vertices));
                }
            }
            v.position=item.position;
        }
    }
    pub(super) fn print(&self){
        println!("Inventory: {:.2}/{:.2} kg; {} credits",self.inventory.mass(Owner::Player) as f32/1000.,self.inventory.capacity() as f32/1000.,self.inventory.money());
        for i in self.inventory.items().filter(|i|i.owner==Owner::Player).take(100){
            println!("{}: {}",i.id,i.section);
        }
    }
    pub(super) fn title(&self,health:f32,stamina:f32)->String{
        let count=self.inventory.items().filter(|i|i.owner==Owner::Player).count();
        format!("XRay-Rust {} | Items {} | {:.1}/{:.1} kg | Health {:.0}% | Stamina {:.0}% | F pick / G drop / I bag",env!("CARGO_PKG_VERSION"),count,self.inventory.mass(Owner::Player) as f32/1000.,self.inventory.capacity() as f32/1000.,health*100.,stamina*100.)
    }
}


impl InventoryView{
    pub(super) fn drop_id(&mut self,id:Id,feet:[f32;3])->Result<(),String>{
        // Only rendered item slots can reappear in this preview.
        if !self.visuals.iter().any(|v|v.id==id){return Err("item has no allocated world visual".into());}
        self.inventory.drop_item(id,feet)?;if self.last==Some(id){self.last=None;}self.events()
    }
    pub(super) fn clear_last(&mut self){self.last=None;}
}

impl InventoryView{
    pub fn item_sections(&self)->Vec<String>{
        self.inventory.items().map(|i|i.section.clone()).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
    }
}
