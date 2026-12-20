#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod voice;
mod loot;
use eframe::egui::{self, Color32, RichText, Vec2};
use rusqlite::{params, Connection};
use serde::Deserialize;
use std::{path::PathBuf, sync::mpsc::{self, Receiver}, thread};

const ITEMS_URL: &str = "https://cdn.stalcraft.wiki/exbo_item_parser/listing.json";

#[derive(Clone, Debug)] struct Item { id:String, name:String, category:String, where_to:String, note:String }
#[derive(Clone, Debug)] struct Marker { id:i64, name:String, info:String }
#[derive(Clone, Debug)] struct Price { id:i64, item:String, price:String, note:String }
#[derive(Deserialize)] struct ApiItem { id:Option<serde_json::Value>, name:Option<serde_json::Value>, category:Option<serde_json::Value> }
#[derive(Deserialize)] struct AuctionResponse { total:Option<u64>, prices:Option<Vec<AuctionSale>> }
#[derive(Deserialize)] struct AuctionSale { amount:Option<u64>, price:Option<f64>, time:Option<String> }
#[derive(Clone)] struct AuctionData { item:String, id:String, total:u64, sales:Vec<(u64,f64,String)> }

fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let p = base.join("STALZONE HELPER"); let _ = std::fs::create_dir_all(&p); p
}
fn db() -> Connection {
    let c=Connection::open(data_dir().join("assistant.db")).expect("Не удалось открыть локальную базу");
    c.execute_batch("PRAGMA journal_mode=WAL;
      CREATE TABLE IF NOT EXISTS items(id TEXT PRIMARY KEY,name TEXT NOT NULL,category TEXT NOT NULL,where_to TEXT NOT NULL DEFAULT '',note TEXT NOT NULL DEFAULT '');
      CREATE TABLE IF NOT EXISTS markers(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT NOT NULL,info TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS prices(id INTEGER PRIMARY KEY AUTOINCREMENT,item TEXT NOT NULL,price TEXT NOT NULL,note TEXT NOT NULL DEFAULT '');").unwrap(); c
}
fn load_items(c:&Connection)->Vec<Item>{ let mut s=c.prepare("SELECT id,name,category,where_to,note FROM items ORDER BY name").unwrap(); s.query_map([],|r|Ok(Item{id:r.get(0)?,name:r.get(1)?,category:r.get(2)?,where_to:r.get(3)?,note:r.get(4)?})).unwrap().filter_map(Result::ok).collect() }
fn load_markers(c:&Connection)->Vec<Marker>{ let mut s=c.prepare("SELECT id,name,info FROM markers ORDER BY id DESC").unwrap(); s.query_map([],|r|Ok(Marker{id:r.get(0)?,name:r.get(1)?,info:r.get(2)?})).unwrap().filter_map(Result::ok).collect() }
fn load_prices(c:&Connection)->Vec<Price>{ let mut s=c.prepare("SELECT id,item,price,note FROM prices ORDER BY id DESC").unwrap(); s.query_map([],|r|Ok(Price{id:r.get(0)?,item:r.get(1)?,price:r.get(2)?,note:r.get(3)?})).unwrap().filter_map(Result::ok).collect() }
fn val(v:Option<serde_json::Value>)->String { match v {Some(serde_json::Value::String(s))=>s,Some(serde_json::Value::Object(o))=>o.get("ru").or_else(||o.get("en")).and_then(|x|x.as_str()).unwrap_or("Без названия").to_string(),Some(x)=>x.to_string(),None=>String::new()} }

#[derive(PartialEq,Clone,Copy)] enum Page { Home, Items, Map, Auction, Calculator, Stal, Settings }
struct App {
    conn:Connection, page:Page, items:Vec<Item>, markers:Vec<Marker>, prices:Vec<Price>, query:String, category:String, selected_item:String,
    marker_name:String, marker_info:String, price_item:String, price_value:String, price_note:String,
    amount:String, members:String, share:String, calc_result:String, status:String, rx:Option<Receiver<Result<Vec<Item>,String>>>, auction_rx:Option<Receiver<Result<AuctionData,String>>>, auction_busy:bool, auction_query:String, auction_data:Option<AuctionData>, busy:bool, voice:Option<voice::Listener>, voice_armed:bool, voice_history:Vec<String>,
}
impl App {
 fn new()->Self { let conn=db(); let items=load_items(&conn); let markers=load_markers(&conn); let prices=load_prices(&conn); Self{conn,page:Page::Home,items,markers,prices,query:String::new(),category:"Все категории".into(),selected_item:String::new(),marker_name:String::new(),marker_info:String::new(),price_item:String::new(),price_value:String::new(),price_note:String::new(),amount:"1000000".into(),members:"4".into(),share:String::new(),calc_result:String::new(),status:"Готов к работе · локальная база активна".into(),rx:None,auction_rx:None,auction_busy:false,auction_query:String::new(),auction_data:None,busy:false,voice:None,voice_armed:false,voice_history:Vec::new()} }
 fn toggle_voice(&mut self){ if self.voice.is_some(){ if let Some(mut listener)=self.voice.take(){let _=listener.child.kill();} self.voice_armed=false; self.status="СТАЛ выключен.".into(); return; } match voice::start_listener(){Ok(listener)=>{self.voice=Some(listener);self.voice_armed=false;self.status="Запускаю СТАЛ и подключаю микрофон…".into();},Err(e)=>self.status=format!("Не удалось запустить СТАЛ: {e}")} }
 fn handle_voice_command(&mut self, command:&str){ self.voice_history.push(format!("Ты: {}",command)); if let Some((amount,members))=voice::parse_split_command(command){self.voice_armed=false;self.page=Page::Calculator;self.amount=format!("{}",amount);self.members=members.to_string();self.calculate();let reply=match loot::split_cents((amount*100.0).round() as i64,members){Ok(shares)=>format!("Есть, сталкер! Добычу поделили. {}. И никаких споров у костра!",if shares.iter().all(|x|*x==shares[0]){format!("Каждому по {} рублей",loot::format_cents(shares[0]))}else{format!("Первому участнику {}, остальным доли с учётом копеек",loot::format_cents(shares[0]))}),Err(_)=>"Сталкер, проверь сумму и число участников.".into()};self.status=format!("СТАЛ: {reply}");self.voice_history.push(format!("СТАЛ: {}",reply));voice::speak(&reply);}else if command.to_lowercase().contains("добыч"){self.voice_armed=true;self.status="СТАЛ: назови сумму и количество участников. Например: миллион рублей на троих.".into();self.voice_history.push("СТАЛ: Назови сумму и количество участников.".into());voice::speak("Хорошо. Назови сумму и количество участников. Например: миллион рублей на троих.");}else{self.voice_armed=false;self.status="СТАЛ не понял команду. Скажи: «раздели миллион рублей на троих».".into();self.voice_history.push("СТАЛ: Не расслышал команду.".into());voice::speak("Не расслышал, сталкер. Помехи в эфире! Скажи, например: раздели миллион рублей на троих.");} }
 fn poll_voice(&mut self){ let messages:Vec<String>=self.voice.as_ref().map(|v|v.rx.try_iter().collect()).unwrap_or_default(); for msg in messages { if msg=="READY"{self.status="СТАЛ слушает. Скажи «СТАЛ», затем команду.".into();voice::speak("Приём, сталкер! СТАЛ на связи. Давай, выкладывай, что там у тебя.");} else if let Some(err)=msg.strip_prefix("ERROR:"){self.status=format!("Голосовой модуль недоступен: {err}. Проверь русский пакет распознавания речи Windows.");self.voice=None;self.voice_armed=false;} else if let Some(text)=msg.strip_prefix("VOICE:"){let spoken=text.to_lowercase();if let Some((_,after))=spoken.split_once("стал"){let after=after.trim();if after.is_empty(){self.voice_armed=true;self.status="СТАЛ слушает команду…".into();voice::speak("На связи! Слушаю тебя, не томи, зона сама себя не зачистит.");}else{self.handle_voice_command(after);}}else if self.voice_armed{self.handle_voice_command(&spoken);}} } if let Some(v)=self.voice.as_mut(){if matches!(v.child.try_wait(),Ok(Some(_))){self.voice=None;self.voice_armed=false;if !self.status.starts_with("Голосовой модуль недоступен"){self.status="Голосовой помощник остановился. Проверь настройки распознавания речи Windows.".into();}}} }
 fn refresh(&mut self){ if self.busy{return} let(tx,rx)=mpsc::channel(); self.rx=Some(rx);self.busy=true;self.status="Загружаю каталог предметов…".into();thread::spawn(move||{let result=(||{let client=reqwest::blocking::Client::builder().user_agent("STALZONE-HELPER/2.0").timeout(std::time::Duration::from_secs(40)).build().map_err(|e|e.to_string())?;let v:serde_json::Value=client.get(ITEMS_URL).send().map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().map_err(|e|e.to_string())?;let arr=if v.is_array(){v.as_array().unwrap().clone()}else{["items","data","results","listing"].iter().find_map(|k|v.get(*k).and_then(|x|x.as_array()).cloned()).ok_or("Источник вернул неизвестный формат")?};let out=arr.into_iter().filter_map(|x|serde_json::from_value::<ApiItem>(x).ok()).map(|x|Item{id:val(x.id),name:val(x.name),category:val(x.category),where_to:String::new(),note:"Справочная запись; места поиска можно добавить отдельно.".into()}).filter(|x|!x.name.is_empty()).collect();Ok(out)})();let _=tx.send(result);}); }

 fn search_auction(&mut self){
  let q=self.auction_query.trim().to_lowercase();
  if q.is_empty(){self.status="Введи название предмета.".into();return}
  if self.auction_busy{return}
  let found=self.items.iter().find(|i|i.name.to_lowercase()==q).or_else(||self.items.iter().find(|i|i.name.to_lowercase().contains(&q)));
  let Some(item)=found.cloned() else {self.status="Предмет не найден. Сначала обнови базу предметов или уточни название.".into();return};
  let(tx,rx)=mpsc::channel();self.auction_rx=Some(rx);self.auction_busy=true;self.status=format!("Ищу историю аукциона: {}…",item.name);
  thread::spawn(move||{let result=(||{
   let url=format!("https://stalcraft.wiki/next-api/auction-history?region=ru&id={}",item.id);
   let client=reqwest::blocking::Client::builder().user_agent("Mozilla/5.0 STALZONE-HELPER/2.0").timeout(std::time::Duration::from_secs(25)).build().map_err(|e|e.to_string())?;
   let referer=format!("https://stalcraft.wiki/items/{}/{}",item.category,item.id);
   let response=client.get(url).header(reqwest::header::REFERER,referer).send().map_err(|e|e.to_string())?.error_for_status().map_err(|e|format!("Источник аукциона недоступен: {e}"))?;
   let data:AuctionResponse=response.json().map_err(|e|format!("Не удалось прочитать ответ аукциона: {e}"))?;
   let sales:Vec<(u64,f64,String)>=data.prices.unwrap_or_default().into_iter().filter_map(|x|Some((x.amount.unwrap_or(1),x.price?,x.time.unwrap_or_default()))).collect();
   Ok(AuctionData{item:item.name,id:item.id,total:data.total.unwrap_or(sales.len() as u64),sales})
  })();let _=tx.send(result);});
 }
 fn poll_auction(&mut self){
  if let Some(rx)=self.auction_rx.take(){match rx.try_recv(){
   Ok(result)=>{self.auction_busy=false;match result{Ok(data)=>{self.status=format!("История загружена: {} записей.",data.sales.len());self.auction_data=Some(data);},Err(e)=>self.status=format!("Ошибка поиска аукциона: {e}")}},
   Err(mpsc::TryRecvError::Empty)=>self.auction_rx=Some(rx),
   Err(mpsc::TryRecvError::Disconnected)=>{self.auction_busy=false;self.status="Поиск аукциона прерван.".into();}
  }}
 }
 fn add_marker(&mut self){let n=self.marker_name.trim();if n.is_empty(){self.status="Укажи название отметки.".into();return}let _=self.conn.execute("INSERT INTO markers(name,info) VALUES(?1,?2)",params![n,self.marker_info.trim()]);self.marker_name.clear();self.marker_info.clear();self.markers=load_markers(&self.conn);self.status="Отметка сохранена на этом компьютере.".into();}
 fn add_price(&mut self){if self.price_item.trim().is_empty()||self.price_value.trim().is_empty(){self.status="Заполни предмет и цену.".into();return}let _=self.conn.execute("INSERT INTO prices(item,price,note) VALUES(?1,?2,?3)",params![self.price_item.trim(),self.price_value.trim(),self.price_note.trim()]);self.price_item.clear();self.price_value.clear();self.price_note.clear();self.prices=load_prices(&self.conn);self.status="Запись цены добавлена вручную.".into();}
 fn calculate(&mut self){let m=self.members.trim().parse::<u32>();match m{Ok(m)=>match loot::split_rubles(&self.amount,m){Ok(shares)=>{let total: i64=shares.iter().sum();let first=shares.first().copied().unwrap_or(0);self.share=if shares.iter().all(|x|*x==first){format!("Каждому: {} ₽",loot::format_cents(first))}else{format!("Распределение с учётом копеек:\n{}",shares.iter().enumerate().map(|(i,x)|format!("Участник {}: {} ₽",i+1,loot::format_cents(*x))).collect::<Vec<_>>().join("\n"))};self.status=format!("Сумма распределена точно: {} ₽",loot::format_cents(total));},Err(e)=>self.share=e},Err(_)=>self.share="Укажи количество участников от 1 до 1000".into()}}
 fn poll(&mut self){if let Some(rx)=self.rx.take(){match rx.try_recv(){Ok(r)=>{match r{Ok(items)=>{if let Ok(tx)=self.conn.transaction(){let _=tx.execute("DELETE FROM items",[]);for i in &items{let _=tx.execute("INSERT OR REPLACE INTO items(id,name,category,where_to,note) VALUES(?1,?2,?3,?4,?5)",params![i.id,i.name,i.category,i.where_to,i.note]);}let _=tx.commit();}self.items=load_items(&self.conn);self.status=format!("Каталог обновлён: {} предметов.",self.items.len());},Err(e)=>self.status=format!("Не удалось обновить каталог: {e}")}self.busy=false;},Err(mpsc::TryRecvError::Empty)=>{self.rx=Some(rx);},Err(mpsc::TryRecvError::Disconnected)=>{self.busy=false;self.status="Загрузка прервана.".into();}}}}
}

fn draw_nav_icon(p:&egui::Painter,c:egui::Pos2,page:Page,color:Color32,scale:f32){
 let st=egui::Stroke::new(2.0*scale,color);
 let ln=|a:egui::Pos2,b:egui::Pos2|{p.line_segment([a,b],st);};
 match page{
  Page::Home=>{ln(c+Vec2::new(-11.0,1.0)*scale,c+Vec2::new(0.0,-10.0)*scale);ln(c+Vec2::new(0.0,-10.0)*scale,c+Vec2::new(11.0,1.0)*scale);p.rect_stroke(egui::Rect::from_center_size(c+Vec2::new(0.0,5.0)*scale,Vec2::new(17.0,14.0)*scale),egui::CornerRadius::same(2),st,egui::StrokeKind::Inside);},
  Page::Items=>{p.rect_stroke(egui::Rect::from_center_size(c,Vec2::splat(22.0)*scale),egui::CornerRadius::same(3),st,egui::StrokeKind::Inside);for x in [-6.0,0.0,6.0]{ln(c+Vec2::new(x,-10.0)*scale,c+Vec2::new(x,10.0)*scale);}},
  Page::Map=>{p.circle_stroke(c,10.0*scale,st);p.circle_stroke(c,4.0*scale,st);ln(c+Vec2::new(0.0,-15.0)*scale,c+Vec2::new(0.0,-5.0)*scale);ln(c+Vec2::new(0.0,5.0)*scale,c+Vec2::new(0.0,15.0)*scale);ln(c+Vec2::new(-15.0,0.0)*scale,c+Vec2::new(-5.0,0.0)*scale);ln(c+Vec2::new(5.0,0.0)*scale,c+Vec2::new(15.0,0.0)*scale);},
  Page::Auction=>{p.circle_stroke(c,11.0*scale,st);p.circle_stroke(c,5.0*scale,st);ln(c+Vec2::new(-7.0,-14.0)*scale,c+Vec2::new(7.0,-14.0)*scale);ln(c+Vec2::new(-7.0,14.0)*scale,c+Vec2::new(7.0,14.0)*scale);},
  Page::Calculator=>{p.rect_stroke(egui::Rect::from_center_size(c,Vec2::splat(22.0)*scale),egui::CornerRadius::same(3),st,egui::StrokeKind::Inside);for x in [-6.0,0.0,6.0]{for y in [2.0,8.0]{p.circle_filled(c+Vec2::new(x,y)*scale,1.6*scale,color);}}ln(c+Vec2::new(-6.0,-6.0)*scale,c+Vec2::new(6.0,-6.0)*scale);},
  Page::Stal=>{p.circle_stroke(c,11.0*scale,st);p.circle_filled(c+Vec2::new(-4.0,0.0)*scale,2.2*scale,color);p.circle_filled(c+Vec2::new(4.0,0.0)*scale,2.2*scale,color);ln(c+Vec2::new(-5.0,6.0)*scale,c+Vec2::new(5.0,6.0)*scale);ln(c+Vec2::new(-15.0,-2.0)*scale,c+Vec2::new(-11.0,-2.0)*scale);ln(c+Vec2::new(11.0,-2.0)*scale,c+Vec2::new(15.0,-2.0)*scale);},
  Page::Settings=>{p.circle_stroke(c,8.0*scale,st);p.circle_filled(c,3.0*scale,color);for i in 0..8{let a=i as f32*std::f32::consts::TAU/8.0;let v=Vec2::new(a.cos(),a.sin());ln(c+v*10.0*scale,c+v*14.0*scale);}}
 }
}
fn panel(ui:&mut egui::Ui,add:impl FnOnce(&mut egui::Ui)){egui::Frame::group(ui.style()).fill(Color32::from_rgb(19,13,17)).stroke(egui::Stroke::new(1.0,Color32::from_rgb(91,35,42))).corner_radius(16).inner_margin(18.0).show(ui,|u|{u.spacing_mut().item_spacing=Vec2::new(10.0,9.0);add(u)});}
impl eframe::App for App {
 fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){self.poll();self.poll_auction();self.poll_voice();ctx.request_repaint_after(std::time::Duration::from_millis(16));let bg=Color32::from_rgb(8,9,13);let accent=Color32::from_rgb(255,52,63);let purple=Color32::from_rgb(181,184,200);let mut style=(*ctx.style()).clone();style.visuals.dark_mode=true;style.visuals.window_fill=bg;style.visuals.panel_fill=Color32::from_rgb(11,12,16);style.visuals.window_stroke=egui::Stroke::new(1.0,Color32::from_rgb(78,39,46));style.visuals.widgets.noninteractive.bg_fill=Color32::from_rgb(18,15,18);style.visuals.widgets.noninteractive.fg_stroke=egui::Stroke::new(1.0,Color32::from_rgb(224,215,218));style.visuals.extreme_bg_color=Color32::from_rgb(7,8,11);style.visuals.faint_bg_color=Color32::from_rgb(26,17,21);style.visuals.selection.bg_fill=Color32::from_rgb(93,28,39);style.visuals.selection.stroke=egui::Stroke::new(1.0,accent);style.visuals.widgets.inactive.bg_fill=Color32::from_rgb(29,20,24);style.visuals.widgets.inactive.fg_stroke=egui::Stroke::new(1.0,Color32::from_rgb(215,204,208));style.visuals.widgets.hovered.bg_fill=Color32::from_rgb(64,25,33);style.visuals.widgets.hovered.fg_stroke=egui::Stroke::new(1.0,Color32::WHITE);style.visuals.widgets.active.bg_fill=Color32::from_rgb(104,30,43);style.visuals.widgets.active.fg_stroke=egui::Stroke::new(1.0,Color32::WHITE);style.spacing.item_spacing=Vec2::new(12.0,11.0);style.spacing.button_padding=Vec2::new(15.0,10.0);style.spacing.interact_size=Vec2::new(40.0,34.0);style.visuals.widgets.hovered.bg_stroke=egui::Stroke::new(1.0,Color32::from_rgb(117,91,157));style.visuals.widgets.active.bg_stroke=egui::Stroke::new(1.0,accent);ctx.set_style(style);
 // Animated atmospheric background: drifting neon motes and soft orbital arcs.
 let t=ctx.input(|i|i.time) as f32;
 egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::from_rgb(8,9,13))).show(ctx,|ui|{
  let r=ui.max_rect();let p=ui.painter();
  for i in 0..34{
   let seed=i as f32;
   let x=(seed*83.7+t*(5.0+(seed%4.0)*2.0)).rem_euclid(r.width()+80.0)-40.0+r.left();
   let y=(seed*47.3+(t*(8.0+(seed%3.0)*3.0))).rem_euclid(r.height()+60.0)-30.0+r.top();
   let pulse=(0.35+0.65*((t*1.4+seed).sin()*0.5+0.5)).clamp(0.0,1.0);
   let color=if i%3==0{Color32::from_rgba_unmultiplied(255,86,105,(pulse*80.0) as u8)}else{Color32::from_rgba_unmultiplied(255,48,65,(pulse*65.0) as u8)};
   p.circle_filled(egui::pos2(x,y),1.2+(i%3) as f32*0.55,color);
  }
  let glow=(t*0.35).sin()*0.5+0.5;
  p.circle_stroke(egui::pos2(r.right()-45.0,r.top()+90.0),95.0+glow*12.0,egui::Stroke::new(1.0,Color32::from_rgba_unmultiplied(255,86,105,22)));
  p.circle_stroke(egui::pos2(r.left()+45.0,r.bottom()-70.0),125.0+glow*15.0,egui::Stroke::new(1.0,Color32::from_rgba_unmultiplied(255,48,65,18)));
 });
 egui::SidePanel::left("nav").exact_width(226.0).resizable(false)
  .frame(egui::Frame::NONE.fill(Color32::from_rgb(10,10,13)).inner_margin(egui::Margin::same(14)))
  .show(ctx,|ui|{
   ui.add_space(12.0);
   ui.horizontal(|ui|{
    let (logo,_)=ui.allocate_exact_size(Vec2::splat(42.0),egui::Sense::hover());
    ui.painter().circle_filled(logo.center(),20.0,Color32::from_rgb(42,14,20));
    ui.painter().circle_stroke(logo.center(),19.0,egui::Stroke::new(1.5,accent));
    ui.painter().text(logo.center(),egui::Align2::CENTER_CENTER,"☢",egui::FontId::proportional(25.0),accent);
    ui.vertical(|ui|{
     ui.label(RichText::new("STALZONE").size(15.0).strong().color(Color32::from_rgb(245,239,240)));
     ui.label(RichText::new("H E L P E R   /   R U").size(8.5).strong().color(Color32::from_rgb(143,132,138)));
    });
   });
   ui.add_space(8.0);
   ui.separator();
   ui.add_space(16.0);
   ui.label(RichText::new("ОСНОВНОЕ").size(9.0).strong().color(Color32::from_rgb(112,105,112)));
   ui.add_space(8.0);
   for (page,label) in [
    (Page::Home,"Обзор"),
    (Page::Items,"База предметов"),
    (Page::Map,"Карта Зоны"),
    (Page::Auction,"Аукцион"),
    (Page::Calculator,"Делёж добычи"),
    (Page::Stal,"Голосовой STAL"),
   ]{
    let active=self.page==page;
    let (rect,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),45.0),egui::Sense::click());
    let hovered=response.hovered();
    let fill=if active{Color32::from_rgb(54,18,25)}else if hovered{Color32::from_rgb(25,19,23)}else{Color32::TRANSPARENT};
    ui.painter().rect_filled(rect,egui::CornerRadius::same(8),fill);
    if active{
     ui.painter().rect_filled(egui::Rect::from_min_size(rect.min,Vec2::new(3.0,rect.height())),egui::CornerRadius::same(2),accent);
     ui.painter().rect_stroke(rect,egui::CornerRadius::same(8),egui::Stroke::new(1.0,Color32::from_rgb(105,39,49)),egui::StrokeKind::Inside);
    }
    let center=rect.left_center()+Vec2::new(24.0,0.0);
    draw_nav_icon(ui.painter(),center,page,if active{accent}else{Color32::from_rgb(157,146,153)},0.78);
    ui.painter().text(rect.left_center()+Vec2::new(48.0,0.0),egui::Align2::LEFT_CENTER,label,egui::FontId::proportional(12.5),if active{Color32::from_rgb(255,244,245)}else{Color32::from_rgb(177,168,173)});
    if response.clicked(){self.page=page;}
    ui.add_space(5.0);
   }
   ui.add_space(8.0);
   ui.separator();
   ui.add_space(8.0);
   let active=self.page==Page::Settings;
   let (rect,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),42.0),egui::Sense::click());
   ui.painter().rect_filled(rect,egui::CornerRadius::same(8),if active{Color32::from_rgb(54,18,25)}else if response.hovered(){Color32::from_rgb(25,19,23)}else{Color32::TRANSPARENT});
   draw_nav_icon(ui.painter(),rect.left_center()+Vec2::new(24.0,0.0),Page::Settings,if active{accent}else{Color32::from_rgb(157,146,153)},0.78);
   ui.painter().text(rect.left_center()+Vec2::new(48.0,0.0),egui::Align2::LEFT_CENTER,"Настройки",egui::FontId::proportional(12.5),Color32::from_rgb(177,168,173));
   if response.clicked(){self.page=Page::Settings;}
   ui.with_layout(egui::Layout::bottom_up(egui::Align::Min),|ui|{
    ui.horizontal(|ui|{
     let (dot,_)=ui.allocate_exact_size(Vec2::splat(8.0),egui::Sense::hover());
     ui.painter().circle_filled(dot.center(),3.5,Color32::from_rgb(53,214,145));
     ui.label(RichText::new("ЛОКАЛЬНЫЙ РЕЖИМ").size(9.0).strong().color(Color32::from_rgb(153,145,151)));
    });
    ui.label(RichText::new("STALZONE HELPER  ·  0.1.0").size(8.0).color(Color32::from_rgb(94,87,94)));
   });
  });
 egui::TopBottomPanel::top("topbar").frame(egui::Frame::none().fill(Color32::from_rgb(12,11,15)).inner_margin(egui::Margin::symmetric(22,12))).show(ctx,|ui|{
  ui.horizontal(|ui|{
   ui.label(RichText::new("STALZONE HELPER").size(13.0).strong().color(Color32::from_rgb(222,228,244)));
   ui.label(RichText::new("/").color(Color32::from_rgb(92,100,121)));
   ui.label(RichText::new(match self.page{Page::Home=>"Главная",Page::Items=>"База предметов",Page::Map=>"Карта",Page::Auction=>"Аукцион",Page::Calculator=>"Калькулятор",Page::Stal=>"СТАЛ",Page::Settings=>"Настройки"}).size(13.0).color(accent));
   ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
    ui.label(RichText::new("● ЛОКАЛЬНО").size(11.0).strong().color(Color32::from_rgb(51,220,153)));
    ui.add_space(12.0);
    ui.label(RichText::new("☢ ANOMALY").size(11.0).strong().color(purple));
   });
  });
 });
 egui::TopBottomPanel::bottom("status").frame(egui::Frame::NONE.fill(Color32::from_rgb(12,11,15)).inner_margin(egui::Margin::symmetric(18,9))).show(ctx,|ui|{ui.horizontal(|ui|{ui.colored_label(Color32::from_rgb(53,226,160),"●");ui.label(RichText::new(&self.status).size(11.5).color(Color32::from_rgb(204,199,218)));ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.label(RichText::new("✦ ANOMALY ZONE  ·  RU").size(10.5).strong().color(purple));});});});
 egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(26,22))).show(ctx,|ui|{match self.page{
 Page::Home=>{
  ui.horizontal(|u|{
   u.vertical(|v|{
    v.label(RichText::new("STALZONE  /  PERSONAL TERMINAL").size(10.0).strong().color(purple));
    v.add_space(3.0);
    v.heading(RichText::new("ТВОЯ ЗОНА.\nТВОИ ПРАВИЛА.").size(30.0).strong().color(Color32::from_rgb(242,236,255)));
    v.label(RichText::new("Персональный помощник сталкера").size(13.0).color(Color32::from_rgb(157,171,190)));
   });
   u.with_layout(egui::Layout::right_to_left(egui::Align::Min),|v|{
    v.label(RichText::new("●  ЛОКАЛЬНО").size(11.0).strong().color(Color32::from_rgb(53,226,160)));
    v.label(RichText::new("ANOMALY  •  v2.1").size(10.0).color(purple));
   });
  });
  ui.add_space(12.0);
  let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),265.0),egui::Sense::hover());
  let painter=ui.painter_at(rect);
  painter.rect_filled(rect,egui::CornerRadius::same(20),Color32::from_rgb(20,13,17));
  painter.rect_stroke(rect,egui::CornerRadius::same(20),egui::Stroke::new(1.0,Color32::from_rgb(112,42,50)),egui::StrokeKind::Inside);
  // Тонкая сетка и неоновые линии создают ощущение терминала Зоны.
  for n in 0..9{
   let x=rect.left()+rect.width()*0.43+n as f32*rect.width()*0.065;
   painter.line_segment([egui::pos2(x,rect.top()+18.0),egui::pos2(x,rect.bottom()-18.0)],egui::Stroke::new(0.6,Color32::from_rgba_unmultiplied(130,100,170,15)));
  }
  let glow=(t*0.8).sin()*0.5+0.5;
  let avatar=egui::pos2(rect.left()+rect.width()*0.73,rect.top()+112.0);
  for n in 0..4{
   let radius=47.0+n as f32*17.0+glow*5.0;
   painter.circle_stroke(avatar,radius,egui::Stroke::new(1.0,Color32::from_rgba_unmultiplied(255,86,105,(42.0-n as f32*7.0) as u8)));
  }
  // Портрет СТАЛ: капюшон, маска и светящиеся глаза — прямо на главном экране.
  let hood=vec![egui::pos2(avatar.x-48.0,avatar.y+47.0),egui::pos2(avatar.x-45.0,avatar.y-19.0),egui::pos2(avatar.x-28.0,avatar.y-49.0),egui::pos2(avatar.x+2.0,avatar.y-60.0),egui::pos2(avatar.x+34.0,avatar.y-43.0),egui::pos2(avatar.x+49.0,avatar.y+7.0),egui::pos2(avatar.x+44.0,avatar.y+48.0)];
  painter.add(egui::Shape::convex_polygon(hood,Color32::from_rgb(10,12,21),egui::Stroke::new(2.0,Color32::from_rgb(156,54,62))));
  let face=vec![egui::pos2(avatar.x-29.0,avatar.y-20.0),egui::pos2(avatar.x-17.0,avatar.y-39.0),egui::pos2(avatar.x+17.0,avatar.y-37.0),egui::pos2(avatar.x+31.0,avatar.y-14.0),egui::pos2(avatar.x+27.0,avatar.y+27.0),egui::pos2(avatar.x,avatar.y+39.0),egui::pos2(avatar.x-27.0,avatar.y+25.0)];
  painter.add(egui::Shape::convex_polygon(face,Color32::from_rgb(36,37,52),egui::Stroke::new(1.0,Color32::from_rgb(105,58,65))));
  for side in [-1.0,1.0]{
   let eye=egui::pos2(avatar.x+side*14.0,avatar.y-12.0);
   painter.circle_filled(eye,11.0,Color32::from_rgba_unmultiplied(172,73,255,(55.0+65.0*glow) as u8));
   painter.circle_filled(eye,5.5,Color32::from_rgb(204,137,255));
   painter.circle_filled(eye,2.0,Color32::WHITE);
  }
  painter.rect_filled(egui::Rect::from_center_size(egui::pos2(avatar.x,avatar.y+19.0),Vec2::new(43.0,25.0)),egui::CornerRadius::same(7),Color32::from_rgb(17,24,34));
  for side in [-13.0,13.0]{let f=egui::pos2(avatar.x+side,avatar.y+19.0);painter.circle_filled(f,7.0,Color32::from_rgb(63,77,92));painter.circle_stroke(f,7.0,egui::Stroke::new(1.0,Color32::from_rgb(120,146,164)));}
  painter.line_segment([egui::pos2(avatar.x-8.0,avatar.y+34.0),egui::pos2(avatar.x+8.0,avatar.y+34.0)],egui::Stroke::new(2.0,accent));
  painter.text(egui::pos2(avatar.x,rect.top()+190.0),egui::Align2::CENTER_CENTER,"СТАЛ",egui::FontId::proportional(17.0),Color32::WHITE);
  painter.text(egui::pos2(avatar.x,rect.top()+212.0),egui::Align2::CENTER_CENTER,if self.voice.is_some(){"● НА СВЯЗИ"}else{"○ ОЖИДАЕТ КОМАНДУ"},egui::FontId::proportional(9.5),if self.voice.is_some(){Color32::from_rgb(53,226,160)}else{Color32::from_rgb(171,151,195)});
  painter.text(egui::pos2(rect.left()+25.0,rect.top()+100.0),egui::Align2::LEFT_CENTER,"ТВОЙ НАПАРНИК В ЗОНЕ",egui::FontId::proportional(11.0),accent);
  painter.text(egui::pos2(rect.left()+25.0,rect.top()+132.0),egui::Align2::LEFT_CENTER,"Голосовые команды",egui::FontId::proportional(19.0),Color32::WHITE);
  painter.text(egui::pos2(rect.left()+25.0,rect.top()+158.0),egui::Align2::LEFT_CENTER,"Расчёт добычи • помощь • быстрые действия",egui::FontId::proportional(10.5),Color32::from_rgb(175,168,190));
  painter.line_segment([egui::pos2(rect.left()+25.0,rect.top()+185.0),egui::pos2(rect.left()+rect.width()*0.43,rect.top()+185.0)],egui::Stroke::new(1.0,Color32::from_rgb(89,65,119)));
  ui.add_space(12.0);
  ui.columns(4,|c|{
   panel(&mut c[0],|u|{u.label(RichText::new("БАЗА").size(10.0).strong().color(accent));u.heading(self.items.len().to_string());u.label(RichText::new("предметов").size(10.0).color(Color32::GRAY));if u.button("Открыть →").clicked(){self.page=Page::Items;}});
   panel(&mut c[1],|u|{u.label(RichText::new("ОТМЕТКИ").size(10.0).strong().color(Color32::from_rgb(67,214,160)));u.heading(self.markers.len().to_string());u.label(RichText::new("на карте").size(10.0).color(Color32::GRAY));if u.button("К карте →").clicked(){self.page=Page::Map;}});
   panel(&mut c[2],|u|{u.label(RichText::new("АУКЦИОН").size(10.0).strong().color(Color32::from_rgb(181,184,200)));u.heading(if self.auction_data.is_some(){"ГОТОВ"}else{"RU"});u.label(RichText::new("история цен").size(10.0).color(Color32::GRAY));if u.button("Проверить →").clicked(){self.page=Page::Auction;}});
   panel(&mut c[3],|u|{u.label(RichText::new("РАСЧЁТ").size(10.0).strong().color(Color32::from_rgb(255,82,91)));u.heading("₽");u.label(RichText::new("делёж добычи").size(10.0).color(Color32::GRAY));if u.button("Посчитать →").clicked(){self.page=Page::Calculator;}});
  });
  ui.add_space(12.0);
  ui.columns(2,|c|{
   panel(&mut c[0],|u|{
    u.horizontal(|u|{u.label(RichText::new("СТАЛ").size(12.0).strong().color(purple));u.with_layout(egui::Layout::right_to_left(egui::Align::Center),|u|{u.label(RichText::new(if self.voice.is_some(){"● АКТИВЕН"}else{"○ ОФЛАЙН"}).size(9.0).strong().color(if self.voice.is_some(){Color32::from_rgb(53,226,160)}else{Color32::GRAY}));});});
    u.label("«СТАЛ, раздели миллион рублей на троих»");
    if u.button(if self.voice.is_some(){"■ Выключить голос"}else{"🎙 Позвать СТАЛ"}).clicked(){self.toggle_voice();}
    if u.small_button("Открыть профиль помощника →").clicked(){self.page=Page::Stal;}
   });
   panel(&mut c[1],|u|{
    u.label(RichText::new("БЫСТРЫЕ ДЕЙСТВИЯ").size(12.0).strong().color(accent));
    u.horizontal_wrapped(|u|{if u.button("⟳ Обновить базу").clicked(){self.refresh();}if u.button("Открыть карту").clicked(){self.page=Page::Map;}});
    u.label(RichText::new("Каталог загружается из публичного источника игровой справочник. Цены не выдумываются.").size(10.5).color(Color32::from_rgb(169,165,183)));
   });
  });
 },
 Page::Items=>{ui.heading(RichText::new("БАЗА ПРЕДМЕТОВ").color(Color32::from_rgb(235,228,255)).size(24.0));ui.label("Поиск по названию, категории и ID · данные хранятся локально");ui.add_space(10.0);ui.horizontal(|u|{u.add_sized([300.0,30.0],egui::TextEdit::singleline(&mut self.query).hint_text("Поиск предмета…"));let mut cats:Vec<String>=self.items.iter().map(|x|x.category.clone()).collect();cats.sort();cats.dedup();egui::ComboBox::from_id_salt("cat").selected_text(&self.category).show_ui(u,|u|{u.selectable_value(&mut self.category,"Все категории".into(),"Все категории");for c in cats{u.selectable_value(&mut self.category,c.clone(),c);}});if u.add_enabled(!self.busy,egui::Button::new(if self.busy{"Загрузка…"}else{"⟳ Обновить базу"})).clicked(){self.refresh();}});ui.add_space(8.0);
ui.collapsing(RichText::new("☢ ПАМЯТКА НОВИЧКА · ОТКРОЙ ПЕРЕД ПЕРВЫМ ВЫХОДОМ").color(Color32::from_rgb(255,176,91)).strong(),|u|{
 panel(u,|p|{
  p.heading(RichText::new("Первые шаги в Зоне").color(Color32::from_rgb(242,236,255)));
  p.label("1. Освой безопасный маршрут. Перед выходом проверь экипировку, боеприпасы, лечение и свободное место в инвентаре.");
  p.label("2. Не неси всё ценное сразу. Сначала изучи маршрут до ближайшего безопасного места и регулярно возвращай добычу.");
  p.label("3. Сравнивай характеристики, а не только ранг предмета. Учитывай тип защиты, сопротивления, мобильность и собственный стиль игры.");
  p.label("4. Перед покупкой проверь несколько предложений и историю цены. Цена одного лота не всегда отражает обычную стоимость.");
  p.label("5. Для группы заранее договоритесь о правилах дележа добычи. Калькулятор STALZONE HELPER распределит сумму с точностью до копейки.");
  p.separator();
  p.heading(RichText::new("Как пользоваться каталогом").color(Color32::from_rgb(242,236,255)));
  p.label("Ищи по названию или ID. Фильтруй по категории. Если каталог пустой, нажми «Обновить базу» при подключённом интернете. После загрузки записи сохраняются в локальной базе приложения.");
  p.label(RichText::new("Подсказки общие: конкретные характеристики и доступность предметов зависят от текущего игрового обновления. Проверяй их по актуальным данным игры.").small().color(Color32::from_rgb(181,184,200)));
 });
});
ui.add_space(8.0);
let mut picked: Option<String> = None;
egui::ScrollArea::vertical().max_height(330.0).show(ui, |u| {
    egui::Grid::new("items_grid")
        .striped(true)
        .num_columns(4)
        .show(u, |u| {
            for h in ["ПРЕДМЕТ", "КАТЕГОРИЯ", "ГДЕ ИСКАТЬ", "ID / ЗАМЕТКА"] {
                u.label(RichText::new(h).color(accent).strong());
            }
            u.end_row();
            for item in &self.items {
                let query = self.query.to_lowercase();
                if !query.is_empty()
                    && !format!("{} {} {}", item.name, item.category, item.id)
                        .to_lowercase()
                        .contains(&query)
                {
                    continue;
                }
                if self.category != "Все категории" && item.category != self.category {
                    continue;
                }
                if u.selectable_label(self.selected_item == item.id, &item.name).clicked() {
                    picked = Some(item.id.clone());
                }
                u.label(&item.category);
                u.label(if item.where_to.is_empty() { "—" } else { &item.where_to });
                u.label(format!("{} · {}", item.id, item.note));
                u.end_row();
            }
        });
});
if self.items.is_empty() {
    ui.add_space(20.0);
    ui.label(RichText::new("Каталог пока пуст. Нажми «Обновить базу».").color(Color32::LIGHT_GRAY));
}
if let Some(id)=picked{self.selected_item=id;}
if !self.selected_item.is_empty(){
 if let Some(item)=self.items.iter().find(|x|x.id==self.selected_item).cloned(){
  ui.add_space(10.0);
  panel(ui,|u|{
   u.horizontal(|u|{
    u.vertical(|v|{
     v.label(RichText::new("КАРТОЧКА ПРЕДМЕТА").size(10.0).strong().color(accent));
     v.heading(RichText::new(&item.name).color(Color32::from_rgb(242,236,255)));
     v.label(format!("Категория: {}",item.category));
     v.label(format!("ID: {}",item.id));
    });
    u.with_layout(egui::Layout::right_to_left(egui::Align::Min),|v|{
     if v.button("Снять выбор").clicked(){self.selected_item.clear();}
    });
   });
   u.separator();
   u.label(RichText::new("ГДЕ ИСКАТЬ").strong().color(accent));
   u.label(if item.where_to.is_empty(){"В источнике нет подтверждённой информации о месте получения.".to_string()}else{item.where_to.clone()});
   u.label(RichText::new("ПРИМЕЧАНИЕ").strong().color(accent));
   u.label(&item.note);
   u.label(RichText::new("Подробные характеристики появятся после подключения детальных JSON-записей официального каталога.").small().color(Color32::from_rgb(181,184,200)));
  });
 }
}
},
 Page::Map=>{ui.heading(RichText::new("КАРТА ЗОНЫ").color(Color32::from_rgb(235,228,255)).size(24.0));ui.label("Карта STALZONE будет открываться прямо здесь — без перехода в браузер.");ui.add_space(10.0);panel(ui,|u|{u.label(RichText::new("ВНУТРЕННЯЯ КАРТА").color(accent).strong());u.label("Подключение подтверждённых игровых карт находится в разработке. Здесь появятся слои Южной и Северной зон, поиск локаций и маркеры.");});ui.add_space(12.0);panel(ui,|u|{u.label(RichText::new("ДОБАВИТЬ ОТМЕТКУ").color(accent).strong());u.horizontal(|u|{u.add_sized([200.0,28.0],egui::TextEdit::singleline(&mut self.marker_name).hint_text("Название"));u.add_sized([300.0,28.0],egui::TextEdit::singleline(&mut self.marker_info).hint_text("Описание / что искать"));if u.button("＋ Сохранить").clicked(){self.add_marker();}});});ui.add_space(10.0);ui.label(RichText::new("МОИ ОТМЕТКИ").color(accent).strong());let mut del=None;egui::ScrollArea::vertical().show(ui,|u|{for m in &self.markers{u.horizontal(|u|{u.label(RichText::new(&m.name).strong());u.label(&m.info);if u.small_button("Удалить").clicked(){del=Some(m.id);}});u.separator();}});if let Some(id)=del{let _=self.conn.execute("DELETE FROM markers WHERE id=?1",[id]);self.markers=load_markers(&self.conn);}},

 Page::Auction=>{ui.heading(RichText::new("МОНИТОРИНГ АУКЦИОНА").color(Color32::from_rgb(235,228,255)).size(24.0));ui.label("Поиск по русскому названию предмета · история последних покупок на аукционе.");ui.add_space(10.0);panel(ui,|u|{u.label(RichText::new("НАЙТИ ПРЕДМЕТ").color(accent).strong());u.horizontal(|u|{u.add_sized([360.0,30.0],egui::TextEdit::singleline(&mut self.auction_query).hint_text("Например: Кристалл Изнанки"));if u.add_enabled(!self.auction_busy,egui::Button::new(if self.auction_busy{"Ищу…"}else{"⌕ Найти цену"})).clicked(){self.search_auction();}if u.button("⟳ Обновить каталог").clicked(){self.refresh();}});u.label("Источник: ИГРОВОЙ СПРАВОЧНИК · регион RU · история покупок.");});ui.add_space(12.0);if let Some(data)=&self.auction_data{ui.heading(RichText::new(&data.item).color(accent));ui.label(format!("ID: {} · записей в истории: {} · всего: {}",data.id,data.sales.len(),data.total));if !data.sales.is_empty(){let mut vals:Vec<f64>=data.sales.iter().map(|x|x.1).collect();vals.sort_by(|a,b|a.total_cmp(b));let min=vals.first().copied().unwrap_or(0.0);let max=vals.last().copied().unwrap_or(0.0);let median=vals[vals.len()/2];ui.columns(3,|c|{panel(&mut c[0],|u|{u.label("МИНИМУМ");u.heading(format!("{:.0} ₽",min));});panel(&mut c[1],|u|{u.label("МЕДИАНА");u.heading(format!("{:.0} ₽",median));});panel(&mut c[2],|u|{u.label("МАКСИМУМ");u.heading(format!("{:.0} ₽",max));});});ui.add_space(10.0);ui.label(RichText::new("ПОСЛЕДНИЕ ПОКУПКИ").color(accent).strong());egui::ScrollArea::vertical().max_height(380.0).show(ui,|u|{egui::Grid::new("auction_sales").striped(true).show(u,|u|{for h in ["ДАТА","КОЛИЧЕСТВО","ЦЕНА"]{u.label(RichText::new(h).color(accent).strong());}u.end_row();for (amount,price,time) in &data.sales{u.label(time);u.label(amount.to_string());u.label(format!("{:.0} ₽",price));u.end_row();}});});}else{ui.label("История покупок для этого предмета пока не найдена.");}}else{ui.label("Введи название предмета и нажми «Найти цену». Сначала загрузи каталог предметов в разделе «Предметы».");}},
 Page::Calculator=>{ui.heading(RichText::new("КАЛЬКУЛЯТОР ДОБЫЧИ").color(Color32::from_rgb(235,228,255)).size(24.0));ui.label("Раздели общую сумму поровну между участниками.");ui.add_space(12.0);panel(ui,|u|{u.horizontal(|u|{u.label("Общая сумма:");u.add_sized([180.0,28.0],egui::TextEdit::singleline(&mut self.amount));u.label("Участников:");u.add_sized([90.0,28.0],egui::TextEdit::singleline(&mut self.members));if u.button("Рассчитать").clicked(){self.calculate();}});if !self.share.is_empty(){u.add_space(10.0);u.heading(RichText::new(&self.share).color(accent));}u.separator();u.label(RichText::new("СТАЛ · ГОЛОСОВОЙ РЕЖИМ").color(accent).strong());if u.button(if self.voice.is_some(){"■ Остановить СТАЛ"}else{"🎙 Запустить голосовой ввод"}).clicked(){self.toggle_voice();}u.label("После запуска скажи: «СТАЛ», затем: «раздели пятьсот тысяч на четыре человека».");});},
 Page::Stal=>{
  let time=ctx.input(|i|i.time) as f32; let pulse=(time*2.0).sin()*0.5+0.5; let active=self.voice.is_some();
  ui.horizontal(|u|{u.vertical(|v|{v.label(RichText::new("STALZONE / VOICE INTERFACE").size(10.0).strong().color(Color32::from_rgb(255,86,105)));v.heading(RichText::new("СТАЛ").size(31.0).strong().color(Color32::from_rgb(241,235,255)));v.label(RichText::new("Голосовой напарник сталкера").color(Color32::from_rgb(164,171,192)));});u.with_layout(egui::Layout::right_to_left(egui::Align::Center),|v|{v.label(RichText::new(if active{"● МИКРОФОН АКТИВЕН"}else{"○ ОЖИДАЕТ ЗАПУСКА"}).size(10.0).strong().color(if active{Color32::from_rgb(53,226,160)}else{Color32::from_rgb(255,185,104)}));});});
  ui.add_space(12.0);
  ui.columns(2,|cols|{
   panel(&mut cols[0],|u|{
    let (r,_)=u.allocate_exact_size(Vec2::new(u.available_width(),275.0),egui::Sense::hover());let p=u.painter_at(r);p.rect_filled(r,egui::CornerRadius::same(18),Color32::from_rgb(20,16,31));p.rect_stroke(r,egui::CornerRadius::same(18),egui::Stroke::new(1.0,Color32::from_rgb(89,61,122)),egui::StrokeKind::Inside);let c=egui::pos2(r.center().x,r.top()+112.0);
    for n in 0..5{p.circle_stroke(c,47.0+n as f32*14.0+pulse*5.0,egui::Stroke::new(1.0,Color32::from_rgba_unmultiplied(171,93,255,(65.0-n as f32*9.0) as u8)));}
    let hood=vec![egui::pos2(c.x-48.0,c.y+48.0),egui::pos2(c.x-44.0,c.y-18.0),egui::pos2(c.x-26.0,c.y-49.0),egui::pos2(c.x+3.0,c.y-60.0),egui::pos2(c.x+35.0,c.y-39.0),egui::pos2(c.x+49.0,c.y+9.0),egui::pos2(c.x+43.0,c.y+48.0)];p.add(egui::Shape::convex_polygon(hood,Color32::from_rgb(8,10,18),egui::Stroke::new(2.0,Color32::from_rgb(128,78,180))));
    let face=vec![egui::pos2(c.x-29.0,c.y-22.0),egui::pos2(c.x-17.0,c.y-39.0),egui::pos2(c.x+17.0,c.y-39.0),egui::pos2(c.x+30.0,c.y-15.0),egui::pos2(c.x+26.0,c.y+24.0),egui::pos2(c.x,c.y+38.0),egui::pos2(c.x-27.0,c.y+23.0)];p.add(egui::Shape::convex_polygon(face,Color32::from_rgb(39,39,55),egui::Stroke::new(1.5,Color32::from_rgb(91,83,115))));
    for side in [-1.0,1.0]{let e=egui::pos2(c.x+side*14.0,c.y-12.0);p.circle_filled(e,12.0,Color32::from_rgba_unmultiplied(167,72,255,(60.0+75.0*pulse) as u8));p.circle_filled(e,5.5,Color32::from_rgb(218,160,255));p.circle_filled(e,2.0,Color32::WHITE);}
    p.rect_filled(egui::Rect::from_center_size(egui::pos2(c.x,c.y+21.0),Vec2::new(45.0,26.0)),egui::CornerRadius::same(7),Color32::from_rgb(16,23,34));for side in [-13.0,13.0]{let q=egui::pos2(c.x+side,c.y+21.0);p.circle_filled(q,7.0,Color32::from_rgb(72,88,103));p.circle_stroke(q,7.0,egui::Stroke::new(1.0,Color32::from_rgb(133,155,172)));}p.line_segment([egui::pos2(c.x-8.0,c.y+37.0),egui::pos2(c.x+8.0,c.y+37.0)],egui::Stroke::new(2.0,Color32::from_rgb(255,48,65)));
    p.text(egui::pos2(c.x,r.top()+202.0),egui::Align2::CENTER_CENTER,"STAL",egui::FontId::proportional(21.0),Color32::WHITE);p.text(egui::pos2(c.x,r.top()+228.0),egui::Align2::CENTER_CENTER,if active{"НА СВЯЗИ"}else{"НЕ ПОДКЛЮЧЁН"},egui::FontId::proportional(10.0),if active{Color32::from_rgb(53,226,160)}else{Color32::from_rgb(255,185,104)});
   });
   panel(&mut cols[1],|u|{
    u.label(RichText::new("УПРАВЛЕНИЕ ГОЛОСОМ").size(12.0).strong().color(Color32::from_rgb(255,48,65)));u.label(if active{"СТАЛ запущен. Скажи «СТАЛ» и дождись ответа."}else{"Голосовой модуль выключен. Нажми кнопку для проверки микрофона и русского распознавателя."});u.add_space(10.0);
    if u.add_sized([u.available_width(),46.0],egui::Button::new(RichText::new(if active{"■  ОТКЛЮЧИТЬ СТАЛ"}else{"ЗАПУСТИТЬ СТАЛ"}).size(14.0).strong()).fill(if active{Color32::from_rgb(112,48,76)}else{Color32::from_rgb(101,58,158)})).clicked(){self.toggle_voice();}
    u.add_space(12.0);u.label(RichText::new("ПОСЛЕДНИЙ ОТВЕТ СИСТЕМЫ").size(10.0).strong().color(Color32::from_rgb(255,86,105)));
    egui::Frame::group(u.style()).fill(Color32::from_rgb(17,19,30)).stroke(egui::Stroke::new(1.0,Color32::from_rgb(65,55,83))).corner_radius(10).inner_margin(10.0).show(u,|v|{v.label(RichText::new(&self.status).size(11.5).color(if self.status.contains("недоступен")||self.status.contains("Не удалось"){Color32::from_rgb(255,151,137)}else{Color32::from_rgb(211,211,228)}));});
    u.add_space(9.0);u.label(RichText::new("ПРИМЕР КОМАНДЫ").size(10.0).strong().color(Color32::from_rgb(181,184,200)));u.label(RichText::new("«СТАЛ, раздели миллион рублей на троих»").italics());
   });
  });
  ui.add_space(12.0);panel(ui,|u|{u.horizontal(|u|{u.label(RichText::new("ЖУРНАЛ ЭФИРА").strong().color(Color32::from_rgb(255,48,65)));u.with_layout(egui::Layout::right_to_left(egui::Align::Center),|u|{if u.small_button("Очистить").clicked(){self.voice_history.clear();}});});if self.voice_history.is_empty(){u.label("Пока тихо в эфире. Запусти STAL и произнеси команду.");}else{egui::ScrollArea::vertical().max_height(150.0).show(u,|u|{for line in self.voice_history.iter().rev(){u.label(RichText::new(line).size(11.5).color(Color32::from_rgb(211,211,228)));}});}});
  ui.add_space(12.0);ui.columns(2,|cols|{
   panel(&mut cols[0],|u|{u.label(RichText::new("ЧТО УМЕЕТ СТАЛ").strong().color(Color32::from_rgb(255,48,65)));u.label("01  Распознаёт голосовую команду");u.label("02  Делит добычу и считает доли");u.label("03  Произносит результат вслух");});
   panel(&mut cols[1],|u|{u.label(RichText::new("ВАЖНО: РУССКОЕ РАСПОЗНАВАНИЕ").strong().color(Color32::from_rgb(181,184,200)));u.label("Нужен установленный в Windows движок распознавания ru-RU.");u.label("Параметры → Время и язык → Язык и регион → Русский → Языковые компоненты.");u.label("Если компонента распознавания нет, стандартный движок Windows не поддерживает русский на этом ПК. СТАЛ покажет точную причину.");});
  });
 },
 Page::Settings=>{ui.heading("Настройки");panel(ui,|u|{u.label(RichText::new("STALZONE HELPER — Reborn").color(accent).strong());u.label("Версия 2.0.0 · Rust · SQLite");u.label(format!("Папка данных: {}",data_dir().display()));u.label("Регион: RU — Россия");u.label("Все пользовательские отметки, цены и загруженный каталог хранятся в локальной SQLite-базе.");});}
 }});
 }
}
fn u_price(ui:&mut egui::Ui,p:&Price){ui.horizontal(|u|{u.label(RichText::new(&p.item).strong());u.label(RichText::new(&p.price).color(Color32::from_rgb(230,177,76)));u.label(&p.note);});ui.separator();}
fn main()->eframe::Result<()> {let options=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1280.0,820.0]).with_min_inner_size([980.0,650.0]).with_title("STALZONE HELPER — Reborn"),..Default::default()};eframe::run_native("STALZONE HELPER — Reborn",options,Box::new(|_|Ok(Box::new(App::new()))))}
