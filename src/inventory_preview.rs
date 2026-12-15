use std::io::{self,Write};
use xray_rust::{game::inventory::{Inventory,Owner,HolderKind},script::{self,Story},upstream::native::Installation};

pub fn summary(i:&Inventory){
    println!("XRAY_INVENTORY: definitions={}; items={}; ground={}; player={}; holders={}; traders={}; weight_g={}; capacity_g={}; money={}",
        i.definitions().count(),i.items().count(),i.items().filter(|i|i.owner==Owner::Ground).count(),
        i.items().filter(|i|i.owner==Owner::Player).count(),i.holders().count(),i.holders().filter(|h|h.kind==HolderKind::Trader).count(),
        i.mass(Owner::Player),i.capacity(),i.money());
}
pub fn list(i:&Inventory,owner:Owner){
    for item in i.items().filter(|i|i.owner==owner).take(100){
        let Some(d)=i.definition(&item.section) else{continue;};
        println!("{}: {} | {} g | slots={:?} | cost={:?} | pos={:?}",item.id,d.name,d.grams,d.slots,d.price,item.position);
    }
}
pub fn run(install:&Installation,level:&str)->Result<(),String>{
    let report=install.load_inventory(level)?;
    println!("Unresolved items: {}; unreadable spawn records: {}",report.unresolved,report.skipped);
    let mut i=report.inventory;let mut s=Story::default();
    let mut observer=report.actor_position.unwrap_or([0.;3]);
    summary(&i);
    println!("Inventory diagnostic console; visit moves the preview observer only, not the in-game actor.");
    println!("Commands: bag, ground, holders, contents HOLDER, visit ID, pickup ID, drop ID, take ID HOLDER, store ID HOLDER, equip ID SLOT, unequip SLOT, buy ID TRADER, sell ID TRADER, status, exit");
    for _ in 0..2048{
        print!("inventory> ");io::stdout().flush().map_err(|e|e.to_string())?;
        let mut line=String::new();if io::stdin().read_line(&mut line).map_err(|e|e.to_string())?==0{break;}
        let a=line.split_whitespace().collect::<Vec<_>>();
        let Some(cmd)=a.first().copied() else{continue;};
        if cmd=="exit"{break;}
        let id=|n:usize|a.get(n).ok_or_else(||"missing id".to_owned())?.parse::<u32>().map_err(|_|"invalid id".to_owned());
        let result=(||->Result<(),String>{
            match cmd{
                "bag"=>{list(&i,Owner::Player);println!("Equipped: {:?}",i.equipped().collect::<Vec<_>>());},
                "ground"=>list(&i,Owner::Ground),
                "holders"=>for h in i.holders().take(100){println!("{}: {:?} {} at {:?}",h.id,h.kind,h.name,h.position);},
                "contents"=>{let h=i.holder(id(1)?).ok_or("unknown holder")?;list(&i,if h.kind==HolderKind::Container{Owner::Container(h.id)}else{Owner::Trader(h.id)});},
                "visit"=>{let n=id(1)?;observer=i.holder(n).map(|h|h.position).or_else(||i.item(n).filter(|v|v.owner==Owner::Ground).map(|v|v.position)).ok_or("unknown ground item or holder")?;println!("Preview observer: {observer:?}");},
                "pickup"=>i.pickup(id(1)?,observer)?,
                "drop"=>i.drop_item(id(1)?,observer)?,
                "take"=>i.take(id(1)?,id(2)?,observer)?,
                "store"=>i.store(id(1)?,id(2)?,observer)?,
                "equip"=>i.equip(id(1)?,u16::try_from(id(2)?).map_err(|_|"invalid slot")?)?,
                "unequip"=>{i.unequip(u16::try_from(id(1)?).map_err(|_|"invalid slot")?);},
                "buy"|"sell"=>println!("Price: {}",i.trade(id(1)?,id(2)?,cmd=="buy",observer)?),
                "status"=>{summary(&i);script::lua::execute_with_inventory("inventory",b"assert(xray.inventory_weight>=0 and xray.money>=0); assert(type(xray.item_count)=='function')",&mut s,&[],Some(&i))?;},
                _=>return Err("unknown command".into()),
            }Ok(())
        })();
        if let Err(e)=result{eprintln!("{e}");}
        let changes=i.drain();
        script::inventory_events(&mut s,&changes)?;
        for e in s.drain(){println!("XRAY_STORY: {e:?}");}
    }
    Ok(())
}
