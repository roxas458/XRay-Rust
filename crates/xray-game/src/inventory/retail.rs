//! Bounded subset of authored supplies and trade rules. Does not emulate
//! random selection, scripted conditions or item-specific gameplay effects.
use std::collections::BTreeMap;

/// Explicit normalized actor/merchant relationship supplied by the engine.
/// No conversion from reputation or assumption of neutrality.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct TradeRelation(u16);
impl TradeRelation{
    pub fn from_basis_points(v:u16)->Option<Self>{(v<=10_000).then_some(Self(v))}
    pub fn from_config(raw:&str)->Option<Self>{super::maintenance::condition_from_config(raw).and_then(Self::from_basis_points)}
    pub fn fraction(self)->f64{f64::from(self.0)/10_000.0}
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct Factors{hostile:f64,friendly:f64}
impl Factors{
    pub fn new(hostile:f64,friendly:f64)->Option<Self>{
        [hostile,friendly].iter().all(|v|v.is_finite()&&(0.0..=100.0).contains(v)).then_some(Self{hostile,friendly})
    }
    pub fn parse(value:&str)->Option<Self>{
        let mut p=value.split(';').next()?.trim().trim_matches('"').split(',');let a=p.next()?.trim().parse().ok()?;
        let b=match p.next(){Some(s)=>s.trim().parse().ok()?,None=>a};
        if p.next().is_some(){return None;}Self::new(a,b)
    }
    fn at(self,relation:Option<TradeRelation>)->Option<f64>{
        if self.hostile==self.friendly{return Some(self.hostile);}
        let t=relation?.fraction();
        Some(if t==0.{self.hostile}else if t==1.{self.friendly}else{self.hostile+(self.friendly-self.hostile)*t})
    }
}
#[derive(Clone,Debug)]
pub struct TradePolicy{
    /// Buy/sell are from the merchant's perspective.
    pub merchant_buy:Factors,pub merchant_sell:Factors,
    pub buy_overrides:BTreeMap<String,Option<Factors>>,pub sell_overrides:BTreeMap<String,Option<Factors>>,
}
impl TradePolicy{
    pub fn quote(&self,section:&str,base:u32,player_buy:bool)->Option<u64>{self.quote_without_relation(section,base,player_buy)}
    pub fn quote_without_relation(&self,section:&str,base:u32,player_buy:bool)->Option<u64>{
        self.quote_with_relation(section,base,player_buy,None)
    }
    pub fn quote_with_relation(&self,section:&str,base:u32,player_buy:bool,relation:Option<TradeRelation>)->Option<u64>{
        let (default,rules)=if player_buy{(self.merchant_sell,&self.sell_overrides)}else{(self.merchant_buy,&self.buy_overrides)};
        let factor=match rules.get(section){Some(Some(v))=>*v,Some(None)=>return None,None=>default};
        let price=(f64::from(base)*factor.at(relation)?).floor();
        if !(1.0..=1_000_000_000.0).contains(&price){return None;}Some(price as u64)
    }
}
/// Parse only unconditional simple counts from [spawn]. Unsupported rows are
/// reported, not silently turned into guaranteed supplies. Quoted escaped
/// newlines in XML supplies are normalized. Count caps bound initial roster.
pub fn supplies(text:&str)->(BTreeMap<String,u32>,usize){
    let text=text.replace("\\n","\n");
    if text.len()>128*1024{return (BTreeMap::new(),1);}
    let mut out=BTreeMap::<String,u32>::new();let mut active=false;let mut skipped=0;
    for raw in text.lines(){
        let line=raw.split(';').next().unwrap_or("").trim();
        if line.is_empty(){continue;}
        if line.starts_with('['){active=line.eq_ignore_ascii_case("[spawn]");continue;}
        if !active{continue;}
        let (key,value)=line.split_once('=').unwrap_or((line,""));
        let key=key.trim();let value=value.trim();
        let count=if value.is_empty(){Some(1)}else{value.parse::<u32>().ok().filter(|v|*v<=64)};
        if key.is_empty()||key.len()>128||!key.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'_')||count.is_none(){skipped+=1;continue;}
        let count=count.unwrap();
        if count==0{continue;}
        if out.len()>=256&&!out.contains_key(key){skipped+=1;continue;}
        let v=out.entry(key.to_owned()).or_default();*v=(*v+count).min(64);
    }(out,skipped)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn relationship_prices_use_only_explicit_endpoints(){
        let p=TradePolicy{merchant_buy:Factors::new(0.25,0.75).unwrap(),merchant_sell:Factors::new(2.,1.).unwrap(),buy_overrides:Default::default(),sell_overrides:Default::default()};
        assert_eq!(p.quote_with_relation("part",100,false,TradeRelation::from_basis_points(0)),Some(25));
        assert_eq!(p.quote_with_relation("part",100,false,TradeRelation::from_basis_points(10_000)),Some(75));
        assert_eq!(p.quote_with_relation("part",100,true,TradeRelation::from_basis_points(5000)),Some(150));
        assert_eq!(p.quote_with_relation("part",100,true,None),None);
        assert!(TradeRelation::from_basis_points(10_001).is_none());
    }
    #[test]fn zero_count_does_not_create_supply(){let (s,n)=supplies("[spawn]\nfood=0\nwater=2\nfood=0");assert_eq!(s,BTreeMap::from([("water".into(),2)]));assert_eq!(n,0);}
    #[test]fn repeated_existing_key_at_capacity(){let mut text=String::from("[spawn]\n");for i in 0..256{text.push_str(&format!("item_{i}=1\n"));}text.push_str("item_0=2\nextra=1\n");let(s,n)=supplies(&text);assert_eq!(s.len(),256);assert_eq!(s.get("item_0"),Some(&3));assert_eq!(n,1);}
    #[test]fn simple_authored_supplies(){let (s,n)=supplies("[spawn]\\nfood = 3\\nwater\\noptional = 1, prob=0.5\\n[other]\\nignore=1");assert_eq!(s,BTreeMap::from([("food".into(),3),("water".into(),1)]));assert_eq!(n,1);}
    #[test]fn unequal_relation_factors_are_not_averaged(){
        let p=TradePolicy{merchant_buy:Factors::parse("0.4,0.6").unwrap(),merchant_sell:Factors::parse("1.2,1.8").unwrap(),buy_overrides:Default::default(),sell_overrides:Default::default()};
        assert_eq!(p.quote_without_relation("item",100,false),None);
        assert_eq!(p.quote_without_relation("item",100,true),None);
    }
    #[test]fn merchant_direction_and_disabled(){let p=TradePolicy{merchant_buy:Factors::parse("0.5,0.5").unwrap(),merchant_sell:Factors::parse("1.5,1.5").unwrap(),buy_overrides:BTreeMap::from([("blocked".into(),None)]),sell_overrides:BTreeMap::new()};assert_eq!(p.quote_without_relation("food",100,true),Some(150));assert_eq!(p.quote_without_relation("food",100,false),Some(50));assert_eq!(p.quote_without_relation("blocked",100,false),None);assert!(Factors::parse("NaN").is_none());}
}
