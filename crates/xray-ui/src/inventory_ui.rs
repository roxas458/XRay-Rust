//! Independent gameplay UI; mounted item icons and map data are optional resources.
use crate::{hud, panels::{Action, Model, Panels, Partner, Row, Screen}, Language};
use egui::{Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Vec2};

const PANEL: Color32 = Color32::from_rgb(25, 32, 39);
const ACCENT: Color32 = Color32::from_rgb(98, 210, 192);
const TEXT: Color32 = Color32::from_rgb(225, 233, 239);
const PAGE: usize = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pending {
    item: u32,
    holder: u32,
    incoming: bool,
    quote: u64,
}
fn can_exchange(m: &Model, partner: &Partner, row: &Row, incoming: bool) -> bool {
    let (weight, capacity) = if incoming { (m.weight, m.capacity) } else { (partner.weight, partner.capacity) };
    if !weight.is_finite()||!capacity.is_finite()||weight<0.||capacity<0.||weight + row.grams as f32 / 1000. > capacity + 0.0001 { return false; }
    !partner.trader || if incoming { row.buy.is_some_and(|p| p <= m.money) }
        else { row.sell.is_some_and(|p| p <= partner.money) }
}
fn stage(m: &Model, partner: &Partner, id: u32, incoming: bool, p: &mut Panels, actions: &mut Vec<Action>) {
    let rows = if incoming { &partner.rows } else { &m.rows };
    let Some(row) = rows.iter().find(|r| r.id == id) else { return; };
    if !can_exchange(m, partner, row, incoming) {
        p.status = p.settings.language.text("Transfer unavailable: capacity, funds or trade rules.", "Обмен недоступен: вес, средства или правила торговли.").into();
        return;
    }
    if partner.trader {
        if let Some(quote) = if incoming { row.buy } else { row.sell } {
            p.script_pending=None;
            p.trade_pending = Some(Pending{item:id, holder:partner.id, incoming, quote});
        }
    } else {
        actions.push(Action::Exchange{item:id, holder:partner.id, incoming});
    }
}
fn page<'a, 'r>(ui: &mut egui::Ui, rows: &'a [&'r Row], current: &mut usize) -> &'a [&'r Row] {
    let pages = rows.len().div_ceil(PAGE).max(1);
    *current = (*current).min(pages - 1);
    ui.horizontal(|ui| {
        if ui.add_enabled(*current > 0, egui::Button::new("◀")).clicked() { *current -= 1; }
        ui.label(format!("{}/{}", *current + 1, pages));
        if ui.add_enabled(*current + 1 < pages, egui::Button::new("▶")).clicked() { *current += 1; }
    });
    let start = *current * PAGE;
    &rows[start..(start + PAGE).min(rows.len())]
}
fn meter(ui: &mut egui::Ui, label: &str, value: f32, color: Color32) {

    let v=hud::fraction(value);
    let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.),28.),Sense::hover());
    let painter=ui.painter_at(rect);
    painter.text(rect.left_top(),Align2::LEFT_TOP,label,FontId::proportional(11.),TEXT);
    painter.text(rect.right_top(),Align2::RIGHT_TOP,format!("{:.0}%",v*100.),FontId::proportional(11.),TEXT);
    let bar=Rect::from_min_max(rect.left_bottom()-Vec2::new(0.,8.),rect.right_bottom());
    painter.rect_filled(bar,2.,Color32::from_rgb(55,66,74));
    if v>0.{painter.rect_filled(Rect::from_min_size(bar.min,Vec2::new(bar.width()*v,bar.height())),2.,color);}

}
/// Keep equipment and different quotes/weights separate. The grouping only
/// changes presentation; actions still target one authoritative item ID.
pub(crate) fn group_rows<'a>(rows:&[&'a Row],enabled:bool,selected:Option<u32>,m:&Model)
    ->(Vec<&'a Row>,std::collections::BTreeMap<u32,usize>){
    if !enabled{return (rows.to_vec(),std::collections::BTreeMap::new());}
    let equipped=m.equipped.iter().map(|&(_,id)|id).collect::<std::collections::BTreeSet<_>>();
    let groups=crate::grid::display_groups(rows.iter().map(|r|{
        let key=(r.slots.is_empty()&&r.equipment_state.is_none()&&r.installed_upgrades.is_empty()&&!equipped.contains(&r.id)).then_some(
            (r.section.as_str(),r.grams,r.can_drop,r.buy,r.sell,r.remaining_uses));
        (r.id,key)
    }));
    let index=rows.iter().map(|r|(r.id,*r)).collect::<std::collections::BTreeMap<_,_>>();
    let mut result=Vec::with_capacity(groups.len());
    let mut counts=std::collections::BTreeMap::new();
    for group in groups{
        if let Some(id)=crate::grid::representative(&group,selected){
            if let Some(&row)=index.get(&id){result.push(row);counts.insert(id,group.len());}
        }
    }
    (result,counts)
}
/// Pack item tiles in a bounded viewport. Interactions use item identity, not
/// the displayed index, so filtering, paging and multi-cell items remain safe.
fn item_grid<'a>(ui:&mut egui::Ui, rows:&[&'a Row], selected:Option<u32>,
    skin:Option<&crate::retail_gui::Skin>, side:&str, m:&Model, counts:&std::collections::BTreeMap<u32,usize>) -> Vec<(&'a Row,egui::Response)> {
    if rows.is_empty(){return Vec::new();}
    let width=ui.available_width().max(1.);
    let columns=crate::grid::columns_for_width(width);
    let pitch=width/columns as f32;
    let row_height=pitch.min(120.);
    let items=rows.iter().map(|r|{
        let (w,h)=skin.map_or((1,1),|s|s.item_size(&r.section));
        (r.id,w.clamp(1,3),h.clamp(1,3))
    }).collect::<Vec<_>>();
    let cells=crate::grid::pack(&items,columns);
    let height=cells.iter().map(|c|c.y+c.h).max().unwrap_or(1) as f32*row_height;
    let (area,_)=ui.allocate_exact_size(Vec2::new(width,height),Sense::hover());
    let index=rows.iter().map(|row|(row.id,*row)).collect::<std::collections::BTreeMap<_,_>>();
    let clip=area.intersect(ui.clip_rect());
    let start=((clip.top()-area.top())/row_height).floor().max(0.) as usize;
    let end=((clip.bottom()-area.top())/row_height).ceil().max(0.) as usize;
    let mut hits=Vec::new();
    for cell in crate::grid::visible_cells(&cells,start,end){
        let Some(&row)=index.get(&cell.id)else{continue;};
        let rect=Rect::from_min_size(area.min+Vec2::new(cell.x as f32*pitch,cell.y as f32*row_height),
            Vec2::new(cell.w as f32*pitch,cell.h as f32*row_height)).shrink((pitch*0.025).min(3.));
        let response=ui.interact(rect,ui.make_persistent_id((side,row.id)),Sense::click_and_drag());
        let painter=ui.painter_at(rect);
        let is_selected=selected==Some(row.id);
        let equipped=m.equipped.iter().any(|&(_,id)|id==row.id);
        painter.rect_filled(rect,4.,if is_selected{Color32::from_rgb(39,77,78)}else{Color32::from_rgb(34,43,51)});
        painter.rect_stroke(rect,4.,Stroke::new(if is_selected{2.}else{1.},if is_selected{ACCENT}else{Color32::from_rgb(67,83,91)}));
        let caption_height=(rect.height()*0.32).clamp(1.,34.);
        let image_rect=Rect::from_min_max(rect.min+Vec2::splat(5.),egui::pos2(rect.right()-5.,rect.bottom()-caption_height));
        let painted=(image_rect.width()>0.&&image_rect.height()>0.)&&skin.is_some_and(|s|s.paint_item(ui,&row.section,image_rect));
        if !painted&&(image_rect.width()>0.&&image_rect.height()>0.){
            let initial=row.name.chars().next().unwrap_or('?').to_uppercase().collect::<String>();
            painter.text(image_rect.center(),Align2::CENTER_CENTER,initial,FontId::proportional((pitch*0.25).clamp(11.,26.)),ACCENT);
        }
        let name=row.name.chars().take(38).collect::<String>();
        painter.text(rect.left_bottom()+Vec2::new(5.,-16.),Align2::LEFT_BOTTOM,name,FontId::proportional(11.),TEXT);
        let weight=if side=="trader"{row.buy.map(|q|format!("{q} RU")).unwrap_or_else(||format!("{:.2} kg",row.grams as f32/1000.))}else{format!("{:.2} kg",row.grams as f32/1000.)};
        painter.text(rect.left_bottom()+Vec2::new(5.,-3.),Align2::LEFT_BOTTOM,weight,FontId::proportional(10.),Color32::LIGHT_GRAY);
        if let Some(state)=row.equipment_state{
            let width=(rect.width()-12.).max(0.);
            let bar=Rect::from_min_size(rect.left_top()+Vec2::new(6.,4.),Vec2::new(width,4.));
            if width>0.{
                painter.rect_filled(bar,1.,Color32::from_rgb(55,66,74));
                if state.condition>0{painter.rect_filled(Rect::from_min_size(bar.min,Vec2::new(width*state.fraction(),4.)),1.,if state.condition<3000{Color32::from_rgb(208,116,100)}else{ACCENT});}
            }
        }
        if equipped{painter.circle_filled(rect.right_top()+Vec2::new(-8.,12.),3.,ACCENT);}
        let count=counts.get(&row.id).copied().unwrap_or(1);
        if count>1{
            let badge=rect.right_top()+Vec2::new(-6.,6.);
            painter.text(badge,Align2::RIGHT_TOP,format!("×{count}"),FontId::proportional(14.),ACCENT);
        }
        let response=response.on_hover_text(format!("{} ×{count} · {:.2} kg",row.name,row.grams as f32/1000.));
        hits.push((row,response));
    }
    hits
}
fn detail(ui: &mut egui::Ui, row: &Row, lang: Language) {
    ui.label(RichText::new(&row.name).strong().size(19.).color(TEXT));
    if !row.description.is_empty() { ui.label(&row.description); }
    if let Some(state)=row.equipment_state{
        ui.label(format!("{}: {:.1}%",lang.text("Condition","Состояние"),state.fraction()*100.));
    }
    if let Some(uses)=row.remaining_uses{ui.label(format!("{}: {uses}",lang.text("Remaining uses","Осталось применений")));}
    if row.upgrade_nodes>0{ui.label(format!("{}: {}/{}",lang.text("Installed modifications","Установленные модернизации"),row.installed_upgrades.len(),row.upgrade_nodes));}
    if !row.installed_upgrades.is_empty(){ui.label(row.installed_upgrades.join(", "));}
    let stats = row.profile.stats;
    if let Some(v) = stats.power { ui.label(format!("{}: {v:.2}", lang.text("Game power", "Игровая мощность"))); }
    if let Some(v) = stats.spread { ui.label(format!("{}: {v:.2}", lang.text("Game spread", "Игровой разброс"))); }
    if let Some(v) = stats.capacity { ui.label(format!("{}: {v}", lang.text("Game capacity", "Игровая ёмкость"))); }
    if let Some(e) = row.profile.effect {
        ui.label(format!("{} {:+.0}% · {} {:+.0}% · {} {:+.0}%",
            lang.text("Health", "Здоровье"), e.health*100., lang.text("Stamina", "Выносливость"), e.stamina*100., lang.text("Radiation", "Радиация"), e.radiation*100.));
    }
}
pub(crate) fn inventory(ctx: &egui::Context, p: &mut Panels, m: &Model, skin:Option<&crate::retail_gui::Skin>) -> Vec<Action> {
    let lang = p.settings.language;
    let tr = |en,ru| lang.text(en,ru);
    let mut actions = Vec::new();
    if p.partner.is_some_and(|id| !m.partners.iter().any(|o| o.id == id)) {
        p.partner = None; p.partner_selected = None; p.trade_pending = None; p.script_pending=None; p.drag = None; p.drag_slot=None;
    }
    if p.selected.is_some_and(|id| !m.rows.iter().any(|r| r.id == id)) { p.selected = None; }
    if p.script_pending.as_ref().is_some_and(|v|Some(v.quote.input.request.item)!=p.selected||Some(v.quote.input.request.provider)!=p.partner){p.script_pending=None;}
    let old_partner = p.partner;
    let mut bag_rect = None;
    let mut other_rect = None;
    let mut reorder_targets = Vec::<(u32, Rect)>::new();
    let mut slot_targets = Vec::<(u16, Rect)>::new();

    egui::CentralPanel::default().frame(egui::Frame::none().fill(PANEL).inner_margin(16.)).show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.heading(tr("Equipment & supplies", "Снаряжение и запасы"));
            if ui.button(tr("Return  [I / Esc]", "Вернуться  [I / Esc]")).clicked() { p.screen = Screen::Game; }
            ui.label(format!("{:.2}/{:.2} kg  ·  {} RU", m.weight, m.capacity, m.money));
        });
        ui.separator();
        egui::ComboBox::from_id_source("session_partner").selected_text(
            p.partner.and_then(|id| m.partners.iter().find(|o| o.id == id)).map(|o| o.name.as_str()).unwrap_or(tr("Personal inventory", "Личный инвентарь"))
        ).show_ui(ui, |ui| {
            ui.selectable_value(&mut p.partner, None, tr("Personal inventory", "Личный инвентарь"));
            for o in &m.partners { ui.selectable_value(&mut p.partner, Some(o.id), &o.name); }
        });
        if old_partner != p.partner {
            p.partner_selected = None; p.trade_pending = None; p.script_pending=None; p.drag = None; p.drag_slot=None; p.partner_page = 0; p.partner_query.clear();
            return; // Prices and rows must be rebuilt for the newly selected holder.
        }
        let partner = p.partner.and_then(|id| m.partners.iter().find(|o| o.id == id));
        if ui.add(egui::TextEdit::singleline(&mut p.inventory_query).hint_text(tr("Find in all carried items", "Поиск по всем вещам")).char_limit(96)).changed() {
            p.bag_page = 0; p.drag = None; p.drag_slot=None; p.trade_pending = None;
        }
        if ui.checkbox(&mut p.group_items,tr("Group identical items","Группировать одинаковые предметы")).changed(){
            p.bag_page=0;p.partner_page=0;p.drag=None;p.drag_slot=None;p.trade_pending=None;
        }
        if !p.status.is_empty() { ui.label(RichText::new(&p.status).color(ACCENT)); }
        let query = p.inventory_query.to_lowercase();
        let visible = |r: &&Row| query.is_empty() || r.name.to_lowercase().contains(&query) || r.section.to_lowercase().contains(&query);
        // Keep order of all visible identities; hidden items retain their order.
        let visible_ids=m.rows.iter().map(|r|r.id).collect::<std::collections::BTreeSet<_>>();
        if query.is_empty()&&m.total_rows<=2048 { p.order.retain(|id| visible_ids.contains(id)); }
        let existing = p.order.iter().copied().collect::<std::collections::BTreeSet<_>>();
        for r in &m.rows { if !existing.contains(&r.id) { p.order.push(r.id); } }
        if p.order.len() > xray_game::inventory::MAX_ITEMS { p.order.clear(); }
        let indices = p.order.iter().enumerate().map(|(i,id)|(*id,i)).collect::<std::collections::BTreeMap<_,_>>();
        let mut bag = m.rows.iter().filter(visible).collect::<Vec<_>>();
        bag.sort_by_key(|r| indices.get(&r.id).copied().unwrap_or(usize::MAX));
        let bag_count=bag.len();
        let (bag,bag_counts)=group_rows(&bag,p.group_items,p.selected,m);
        egui::ScrollArea::vertical().id_source("interface_scroll").show(ui, |ui| {
            ui.columns(2, |cols| {
                let left = &mut cols[0];
                left.label(RichText::new(tr("Carried items", "Вещи игрока")).strong().color(ACCENT));
                if m.total_rows > bag_count { left.label(tr("Refine search to see additional items.", "Уточните поиск, чтобы увидеть остальные вещи.")); }
                let response = left.group(|ui| {
                    ui.set_min_height(70.);
                    let visible=page(ui,&bag,&mut p.bag_page);
                    for (row,response) in item_grid(ui,visible,p.selected,skin,"bag",m,&bag_counts) {
                        reorder_targets.push((row.id,response.rect.intersect(ui.clip_rect())));
                        if response.clicked() || response.drag_started() { p.selected=Some(row.id); p.trade_pending=None; p.script_pending=None; }
                        if response.drag_started() { p.drag=Some(row.id);p.drag_slot=None; }
                        if response.double_clicked() && row.profile.effect.is_some() && partner.is_none() { actions.push(Action::Use(row.id)); }
                    }
                    if bag.is_empty() { ui.label(tr("No matching items", "Нет подходящих вещей")); }
                }).response;
                bag_rect=Some(response.rect.intersect(left.clip_rect()));
                if let Some(row)=m.rows.iter().find(|r| p.selected==Some(r.id)) {
                    left.separator();detail(left,row,lang);
                    left.horizontal_wrapped(|ui| {
                        if ui.add_enabled(row.profile.effect.is_some(),egui::Button::new(tr("Use","Использовать"))).clicked() { actions.push(Action::Use(row.id)); }
                        if ui.add_enabled(row.can_drop,egui::Button::new(tr("Drop","Выбросить"))).clicked() { actions.push(Action::Drop(row.id)); }
                        if let Some(o)=partner {
                            let caption=if o.trader { format!("{} · {} RU",tr("Sell","Продать"),row.sell.map_or("—".into(),|v| v.to_string())) } else { tr("Store","Переложить").into() };
                            if ui.add_enabled(can_exchange(m,o,row,false),egui::Button::new(caption)).clicked(){stage(m,o,row.id,false,p,&mut actions);}
                        }
                    });
                    if let Some(o)=partner.filter(|o|o.trader){
                        left.horizontal_wrapped(|ui|{
                            if let Some(quote)=row.repair.filter(|q|q.trader==o.id){
                                let label=tr("Repair","Ремонт");
                                let enabled=quote.price<=m.money&&o.money.checked_add(quote.price).is_some_and(|v|v<=1_000_000_000);
                                if ui.add_enabled(enabled,egui::Button::new(format!("{label} · {} RU",quote.price))).clicked(){
                                    actions.push(Action::Service(quote));p.trade_pending=None;
                                }
                            }
                        });
                        use xray_game::inventory::service::ServiceAction;
                        if !row.script_requests.is_empty(){
                            left.collapsing(tr("Configured services","Настроенные услуги"),|ui|{
                                for request in &row.script_requests{
                                    let caption=match &request.action{
                                        ServiceAction::Repair=>tr("Request repair quote","Запросить цену ремонта").to_owned(),
                                        ServiceAction::Upgrade(node)=>format!("{}: {node}",tr("Request modification","Запросить модернизацию")),
                                    };
                                    if ui.button(caption).clicked(){
                                        p.script_pending=None;p.trade_pending=None;
                                        actions.push(Action::RequestScriptService(request.clone()));
                                    }
                                }
                            });
                        }
                        if let Some(pending)=p.script_pending.as_ref().filter(|q|q.quote.input.request.item==row.id&&q.quote.input.request.provider==o.id){
                            let price=pending.quote.terms.price;
                            let caption=match &pending.quote.input.request.action{
                                ServiceAction::Repair=>tr("Repair","Ремонт").to_owned(),
                                ServiceAction::Upgrade(node)=>node.clone(),
                            };
                            let can_pay=price<=m.money&&o.money.checked_add(price).is_some_and(|v|v<=1_000_000_000);
                            left.label(format!("{caption} · {price} RU"));
                            if let Some(mass)=pending.quote.input.effect.as_ref().and_then(|v|v.mass_grams){
                                left.label(format!("{}: {:.3} kg",tr("New mass","Новая масса"),f64::from(mass)/1000.));
                            }
                            if let Some(target)=pending.quote.terms.condition_target.or_else(||pending.quote.input.effect.as_ref().and_then(|v|v.condition_target)){
                                left.label(format!("{}: {:.1}%",tr("Target condition","Новое состояние"),f32::from(target)/100.));
                            }
                            left.horizontal(|ui|{
                                if ui.add_enabled(can_pay,egui::Button::new(tr("Confirm service","Подтвердить услугу"))).clicked(){actions.push(Action::ConfirmScriptService);}
                                if ui.button(tr("Cancel","Отмена")).clicked(){p.script_pending=None;}
                            });
                        }
                    }
                    left.horizontal_wrapped(|ui| {
                        ui.label(tr("Quick slots","Быстрые слоты"));
                        for slot in 0..hud::QUICK_SLOTS {
                            let active=p.quick.0[slot].as_deref()==Some(row.section.as_str());
                            if ui.selectable_label(active,format!("F{}",slot+1)).clicked(){if active{p.quick.clear(slot);}else{p.quick.assign(slot,&row.section);}}
                        }
                    });
                }
                let right=&mut cols[1];
                if let Some(o)=partner {
                    right.label(RichText::new(&o.name).strong().color(ACCENT));
                    right.label(format!("{:.2}/{:.2} kg  ·  {} RU",o.weight,o.capacity,o.money));
                    if right.add(egui::TextEdit::singleline(&mut p.partner_query).hint_text(tr("Find partner items","Поиск по вещам партнёра")).char_limit(96)).changed(){
                        p.partner_page=0;p.partner_selected=None;p.drag=None;p.drag_slot=None;p.trade_pending=None;
                    }
                    let query=p.partner_query.to_lowercase();
                    let list=o.rows.iter().filter(|r|query.is_empty()||r.name.to_lowercase().contains(&query)||r.section.to_lowercase().contains(&query)).collect::<Vec<_>>();
                    if o.total_rows>list.len(){right.label(tr("Refine search to see additional items.","Уточните поиск, чтобы увидеть остальные вещи."));}
                    let (list,partner_counts)=group_rows(&list,p.group_items,p.partner_selected,m);
                    let response=right.group(|ui| {
                        ui.set_min_height(70.);
                        let visible=page(ui,&list,&mut p.partner_page);
                        for (row,hit) in item_grid(ui,visible,p.partner_selected,skin,if o.trader{"trader"}else{"partner"},m,&partner_counts) {
                            if hit.clicked()||hit.drag_started(){p.partner_selected=Some(row.id);p.trade_pending=None;}
                            if hit.drag_started(){p.drag=Some(row.id);p.drag_slot=None;}
                        }
                        if list.is_empty(){ui.label(tr("Empty","Пусто"));}
                    }).response;
                    other_rect=Some(response.rect.intersect(right.clip_rect()));
                    if let Some(row)=o.rows.iter().find(|r|p.partner_selected==Some(r.id)){
                        detail(right,row,lang);
                        if right.add_enabled(can_exchange(m,o,row,true),egui::Button::new(if o.trader{tr("Buy","Купить")}else{tr("Take","Забрать")})).clicked(){stage(m,o,row.id,true,p,&mut actions);}
                    }
                    if let Some(pending)=p.trade_pending {
                        let row=if pending.incoming { o.rows.iter().find(|r|r.id==pending.item) } else { m.rows.iter().find(|r|r.id==pending.item) };
                        let valid=pending.holder==o.id && o.trader && row.is_some_and(|r|{
                            can_exchange(m,o,r,pending.incoming) && (if pending.incoming{r.buy}else{r.sell})==Some(pending.quote)
                        });
                        if valid {
                            right.separator();
                            right.label(format!("{} · {} RU",if pending.incoming{tr("Confirm purchase","Подтвердить покупку")}else{tr("Confirm sale","Подтвердить продажу")},pending.quote));
                            right.horizontal(|ui| {
                                if ui.button(tr("Confirm","Подтвердить")).clicked(){actions.push(Action::Trade{item:pending.item,holder:pending.holder,incoming:pending.incoming,price:pending.quote});p.trade_pending=None;}
                                if ui.button(tr("Cancel","Отмена")).clicked(){p.trade_pending=None;}
                            });
                        } else { p.trade_pending=None; }
                    }
                }
                right.separator();
                right.label(RichText::new(tr("Equipment","Экипировка")).strong().color(ACCENT));
                let slots=m.rows.iter().flat_map(|r|r.slots.iter().copied()).chain(m.equipped.iter().map(|v|v.0)).collect::<std::collections::BTreeSet<_>>();
                for slot in slots {
                    let equipped=m.equipped.iter().find(|v|v.0==slot).and_then(|v|m.rows.iter().find(|r|r.id==v.1));
                    let response=right.group(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("{} {slot}",tr("Slot","Слот")));
                            if let Some(row)=equipped{
                                let (rect,hit)=ui.allocate_exact_size(Vec2::splat(52.),Sense::click_and_drag());
                                if !skin.is_some_and(|s|s.paint_item(ui,&row.section,rect)){
                                    ui.painter_at(rect).text(rect.center(),Align2::CENTER_CENTER,row.name.chars().next().unwrap_or('?'),FontId::proportional(23.),ACCENT);
                                }
                                if hit.clicked()||hit.drag_started(){p.selected=Some(row.id);p.script_pending=None;}
                                if hit.drag_started(){p.drag=Some(row.id);p.drag_slot=Some(slot);p.trade_pending=None;}
                                ui.label(&row.name);
                            }else{ui.label(tr("Empty","Пусто"));}
                            if equipped.is_some() && ui.button(tr("Remove","Снять")).clicked(){actions.push(Action::Unequip(slot));}
                            if let Some(row)=m.rows.iter().find(|r|Some(r.id)==p.selected&&r.slots.contains(&slot)) {
                                if ui.add_enabled(!m.equipped.contains(&(slot,row.id)),egui::Button::new(tr("Equip","Экипировать"))).clicked(){actions.push(Action::Equip(row.id,slot));}
                            }
                        });
                    }).response;
                    slot_targets.push((slot,response.rect.intersect(right.clip_rect())));
                }
            });
        });
        // Resolve release exactly once, after all target rectangles are known.
        if ui.input(|input| input.pointer.button_released(egui::PointerButton::Primary)) {
            let origin_slot=p.drag_slot.take();
            if let (Some(id),Some(pos))=(p.drag.take(),ui.input(|input|input.pointer.interact_pos())) {
                if p.screen!=Screen::Inventory { return; }
                let over=|r:Rect| r.contains(pos)&&ui.clip_rect().contains(pos);
                if let Some((slot,_))=slot_targets.iter().find(|(_,r)|over(*r)) {
                    if m.equipped.contains(&(*slot,id)){} // Already equipped: no mutation.
                    else if m.rows.iter().any(|r|r.id==id&&r.slots.contains(slot)){actions.push(Action::Equip(id,*slot));}
                    else {p.status=tr("Item cannot occupy this slot","Предмет не подходит для слота").into();}
                } else if other_rect.is_some_and(over) {
                    if let Some(o)=partner {stage(m,o,id,false,p,&mut actions);}
                } else if bag_rect.is_some_and(over) {
                    if let Some(slot)=origin_slot{
                        if m.equipped.contains(&(slot,id)){actions.push(Action::Unequip(slot));}
                    } else if partner.is_some_and(|o|o.rows.iter().any(|r|r.id==id)) {
                        if let Some(o)=partner {stage(m,o,id,true,p,&mut actions);}
                    } else if let Some((target,_))=reorder_targets.iter().find(|(_,r)|over(*r)){
                        crate::grid::move_before(&mut p.order,id,*target);
                    }
                }
            }
        } else if p.drag.is_some() && !ui.input(|input|input.pointer.primary_down()) { p.drag=None;p.drag_slot=None; }
    });
    if p.screen!=Screen::Inventory { actions.clear(); p.drag=None;p.drag_slot=None; p.trade_pending=None;p.script_pending=None; }
    if let (Some(id),Some(pos))=(p.drag,ctx.pointer_hover_pos()){
        let row=m.rows.iter().chain(m.partners.iter().flat_map(|o|o.rows.iter())).find(|r|r.id==id);
        if let Some(row)=row{
            let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip,egui::Id::new("item_drag")));
            painter.text(pos+Vec2::new(14.,14.),Align2::LEFT_TOP,row.name.chars().take(40).collect::<String>(),FontId::proportional(14.),ACCENT);
        }
    }
    actions
}

pub(crate) fn hud(ctx:&egui::Context,m:&Model,quick:&hud::QuickSlots,lang:Language,skin:Option<&crate::retail_gui::Skin>){
    let tr=|en,ru|lang.text(en,ru);
    let screen=ctx.screen_rect();
    if screen.width()<160.||screen.height()<160.{return;}
    if skin.is_some_and(|s|s.hud(ctx,m,quick,lang)){
        let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground,egui::Id::new("retail_crosshair")));
        let center=screen.center();
        let scale=screen.height()/1080.;
        for axis in [Vec2::X,Vec2::Y,-Vec2::X,-Vec2::Y]{
            painter.line_segment([center+axis*(43.*scale),center+axis*(72.*scale)],Stroke::new(1.,Color32::from_white_alpha(150)));
        }
        return;
    }
    let width=(screen.width()*0.32).clamp(128.,245.);
    let map_size=(screen.width()*0.23).min(screen.height()*0.29).clamp(72.,164.);
    egui::Area::new(egui::Id::new("session_vitals")).anchor(Align2::LEFT_BOTTOM,[12.,-12.]).interactable(false).show(ctx,|ui|{
        egui::Frame::none().fill(PANEL).rounding(5.).inner_margin(8.).show(ui,|ui|{
            ui.set_width(width);
            meter(ui,tr("Health","Здоровье"),m.health,Color32::from_rgb(215,101,108));
            meter(ui,tr("Stamina","Выносливость"),m.stamina,ACCENT);
            meter(ui,tr("Radiation","Радиация"),m.radiation,Color32::from_rgb(230,176,77));
            ui.label(format!("{:.1}/{:.1} kg",m.weight,m.capacity));
        });
    });
    egui::Area::new(egui::Id::new("session_radar")).anchor(Align2::RIGHT_TOP,[-12.,12.]).interactable(false).show(ctx,|ui|{
        if skin.is_some_and(|s|s.radar(ui,m,map_size)){
            ui.label(format!("{} · {:02}:{:02}",hud::heading(m.yaw),(m.time/3600.) as u32%24,(m.time/60.) as u32%60));
            return;
        }
        let (r,_)=ui.allocate_exact_size(Vec2::splat(map_size),Sense::hover());
        let painter=ui.painter_at(r);let c=r.center();let radius=map_size*0.43;
        painter.circle_filled(c,map_size*0.49,PANEL);
        for f in [0.5,1.]{painter.circle_stroke(c,radius*f,Stroke::new(1.,Color32::from_gray(83)));}
        let heading=hud::heading(m.yaw);
        painter.text(r.center_top()+Vec2::new(0.,6.),Align2::CENTER_TOP,heading,FontId::proportional(11.),TEXT);
        for &pos in &m.markers {
            if let Some([x,y])=hud::marker_offset(m.position,pos,m.yaw,65.){
                painter.circle_filled(c+Vec2::new(x,y)*radius,3.,ACCENT);
            }
        }
        for target in m.tasks.iter().filter(|t|t.state==crate::pda::TaskState::Active).filter_map(|t|t.target).take(16){
            if let Some(([x,y],outside))=hud::edge_marker(m.position,target,m.yaw,65.){
                let pt=c+Vec2::new(x,y)*radius;
                let color=Color32::from_rgb(239,193,96);
                if outside{painter.circle_stroke(pt,4.,Stroke::new(2.,color));}else{painter.circle_filled(pt,4.,color);}
            }
        }
        painter.add(egui::Shape::convex_polygon(vec![c+Vec2::new(0.,-7.),c+Vec2::new(-5.,5.),c+Vec2::new(5.,5.)],TEXT,Stroke::NONE));
        painter.text(r.center_bottom()-Vec2::new(0.,4.),Align2::CENTER_BOTTOM,tr("Radar · no map","Радар · нет карты"),FontId::proportional(10.),TEXT);
        ui.label(format!("{:02}:{:02}",(m.time/3600.) as u32%24,(m.time/60.) as u32%60));
    });
    if screen.width()>=480.{
        egui::Area::new(egui::Id::new("session_shortcuts")).anchor(Align2::RIGHT_BOTTOM,[-12.,-12.]).interactable(false).show(ctx,|ui|{
            egui::Frame::none().fill(PANEL).inner_margin(8.).rounding(5.).show(ui,|ui|{
                for (slot,section) in quick.0.iter().enumerate(){
                    if let Some(section)=section {
                        let name=m.rows.iter().find(|r|&r.section==section).map(|r|r.name.as_str()).unwrap_or(section.as_str());
                        ui.horizontal(|ui|{
                            let (rect,_)=ui.allocate_exact_size(Vec2::splat(28.),Sense::hover());
                            if !skin.is_some_and(|s|s.paint_item(ui,section,rect)){ui.painter_at(rect).text(rect.center(),Align2::CENTER_CENTER,format!("F{}",slot+1),FontId::proportional(12.),ACCENT);}
                            ui.label(format!("F{}  {} ×{}",slot+1,name.chars().take(24).collect::<String>(),m.quick_counts[slot]));
                        });
                    }
                }
                ui.label(tr("I · Inventory   P · Journal","I · Инвентарь   P · Журнал"));
            });
        });
    }
    let painter=ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground,egui::Id::new("session_hud_overlay")));
    let center=screen.center();
    for (x,y) in [(Vec2::new(-7.,0.),Vec2::new(-2.,0.)),(Vec2::new(2.,0.),Vec2::new(7.,0.)),(Vec2::new(0.,-7.),Vec2::new(0.,-2.)),(Vec2::new(0.,2.),Vec2::new(0.,7.))]{painter.line_segment([center+x,center+y],Stroke::new(1.,TEXT));}
    if !m.hint.is_empty(){painter.text(center+Vec2::new(0.,30.),Align2::CENTER_CENTER,&m.hint,FontId::proportional(15.),TEXT);}
    for (i,n) in m.notices.iter().take(4).enumerate(){painter.text(screen.left_top()+Vec2::new(12.,12.+20.*i as f32),Align2::LEFT_TOP,n,FontId::proportional(14.),TEXT);}
}
