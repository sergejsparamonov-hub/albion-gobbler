//! Prices tab ("Pricing snapshot"): a market tree like the one in the game, with item icons. Pick an item and see in
//! which city it is cheapest to buy and where it sells highest. Prices you saw in the game's market table are
//! used first (read from the game traffic); other cities use the crowd-sourced Albion Data Project quotes,
//! which are loaded only when you pick an item or ask for them.

use super::dashboard::{hero, section_title, stat_tile, Icon, GOLD, MINT, SKY};
use super::*;
use crate::db::MarketScan;
use crate::items::{self, Item};
use crate::prices::{self, Quote};
use egui::{pos2, vec2, Align2, FontId, Sense};
use std::sync::atomic::AtomicBool;

type Answer = Arc<Mutex<Option<(String, Result<Vec<Quote>, String>)>>>;

/// Prices seen in the game older than this are not trusted any more (seconds).
const GAME_FRESH: i64 = 86_400;
const ROW_H: f32 = 36.0;

/// Everything the Prices tab remembers between frames.
#[derive(Default)]
pub(super) struct Market {
    /// Main group of the market tree (index into `items::MAINS`), None = everything.
    main: Option<usize>,
    /// Sub group inside the main group, None = the whole main group.
    sub: Option<String>,
    /// 0 = any tier, else 1..=8.
    tier: u8,
    /// Enchantment 0..=4.
    ench: u8,
    /// Index into `QUALITIES` (quality = index + 1).
    quality: u8,
    text: String,
    item: Option<&'static str>,
    list: Vec<&'static Item>,
    list_key: String,
    /// Item, quality and fetch time of the online prices shown, with the prices.
    shown: Option<(String, u8, i64, Vec<Quote>)>,
    error: Option<String>,
    answer: Answer,
    busy: Arc<AtomicBool>,
    /// The item of the last run was loaded.
    loaded: bool,
}

// Texts of this tab: [English, Russian, Latvian].
const TX: [[&str; 3]; 38] = [
    ["Pricing snapshot", "Снимок цен", "Cenu momentuzņēmums"],
    ["Pick an item in the market tree. Prices you saw in the game's market table are used first; the other cities use reports of other players (Albion Data Project), which can be out of date.", "Выберите предмет в дереве рынка. Сначала берутся цены, которые вы видели в рынке игры; для остальных городов - данные других игроков (Albion Data Project), они могут устареть.", "Izvēlieties priekšmetu tirgus kokā. Vispirms tiek izmantotas cenas, ko redzējāt spēles tirgū; pārējām pilsētām - citu spēlētāju dati (Albion Data Project), tie var būt novecojuši."],
    ["Market", "Рынок", "Tirgus"],
    ["Tier", "Тир", "Līmenis"],
    ["Enchant", "Зачарование", "Uzlabojums"],
    ["Quality", "Качество", "Kvalitāte"],
    ["Search by name...", "Поиск по названию...", "Meklēt pēc nosaukuma..."],
    ["Pick an item from the list", "Выберите предмет из списка", "Izvēlieties priekšmetu no saraksta"],
    ["found", "найдено", "atrasts"],
    ["Refresh online prices", "Обновить цены из интернета", "Atjaunot cenas no interneta"],
    ["Loading prices...", "Загрузка цен...", "Ielādē cenas..."],
    ["Buy cheapest", "Купить дешевле всего", "Lētākā pirkšana"],
    ["Sell highest", "Продать дороже всего", "Dārgākā pārdošana"],
    ["Profit per item", "Прибыль с предмета", "Peļņa par vienību"],
    ["Instant sale to a buy order", "Мгновенная продажа по заявке на покупку", "Tūlītēja pārdošana pirkuma pieteikumam"],
    ["City", "Город", "Pilsēta"],
    ["Sell offers (lowest)", "Продают (минимум)", "Pārdod (zemākā)"],
    ["Buy orders (highest)", "Покупают (максимум)", "Pērk (augstākā)"],
    ["Updated", "Обновлено", "Atjaunots"],
    ["No prices known for this item: nobody has reported it recently. Open the market in a city in the game and the prices appear here.", "Цен на этот предмет нет: давно никто не присылал данные. Откройте рынок в городе в игре, и цены появятся здесь.", "Šim priekšmetam cenu nav: neviens nesen nav sūtījis datus. Atveriet tirgu pilsētā spēlē, un cenas parādīsies šeit."],
    ["buy here", "покупать здесь", "pirkt šeit"],
    ["sell here", "продавать здесь", "pārdot šeit"],
    ["Any tier", "Любой тир", "Jebkurš līmenis"],
    ["min", "мин", "min"],
    ["h", "ч", "st"],
    ["d", "д", "d"],
    ["after tax", "после налога", "pēc nodokļa"],
    ["ago", "назад", "atpakaļ"],
    ["Prices of", "Цены на", "Cenas:"],
    ["Price data is too old to trust (more than a day).", "Данные старше суток, доверять им не стоит.", "Dati ir vecāki par dienu, tiem nevajag uzticēties."],
    ["All items", "Все предметы", "Visi priekšmeti"],
    ["All", "Все", "Visi"],
    ["Seen in the game", "Видели в игре", "Redzēts spēlē"],
    ["Online", "Интернет", "Internets"],
    ["Open the market of a city in the game to refresh its price here.", "Откройте рынок города в игре, чтобы обновить его цену здесь.", "Atveriet pilsētas tirgu spēlē, lai atjaunotu tās cenu šeit."],
    ["Source", "Источник", "Avots"],
    ["No items match.", "Ничего не найдено.", "Nekas netika atrasts."],
    ["Items", "Предметы", "Priekšmeti"],
];
const T_TITLE: usize = 0;
const T_INTRO: usize = 1;
const T_TREE: usize = 2;
const T_TIER: usize = 3;
const T_ENCHANT: usize = 4;
const T_QUALITY: usize = 5;
const T_SEARCH: usize = 6;
const T_PICK: usize = 7;
const T_REFRESH: usize = 9;
const T_LOADING: usize = 10;
const T_BUY: usize = 11;
const T_SELL: usize = 12;
const T_PROFIT: usize = 13;
const T_INSTANT: usize = 14;
const T_CITY: usize = 15;
const T_OFFERS: usize = 16;
const T_ORDERS: usize = 17;
const T_UPDATED: usize = 18;
const T_NONE: usize = 19;
const T_BUY_HERE: usize = 20;
const T_SELL_HERE: usize = 21;
const T_ANY_TIER: usize = 22;
const T_MIN: usize = 23;
const T_HOUR: usize = 24;
const T_DAY: usize = 25;
const T_AFTER_TAX: usize = 26;
const T_AGO: usize = 27;
const T_PRICES_OF: usize = 28;
const T_STALE: usize = 29;
const T_ALL_ITEMS: usize = 30;
const T_ALL: usize = 31;
const T_GAME: usize = 32;
const T_ONLINE: usize = 33;
const T_HINT: usize = 34;
const T_SOURCE: usize = 35;
const T_NO_MATCH: usize = 36;
const T_ITEMS: usize = 37;

const QUALITIES: [[&str; 3]; 5] = [
    ["Normal", "Обычное", "Parasta"],
    ["Good", "Хорошее", "Laba"],
    ["Outstanding", "Выдающееся", "Izcila"],
    ["Excellent", "Превосходное", "Teicama"],
    ["Masterpiece", "Шедевр", "Šedevrs"],
];

fn lang_ix(lang: Lang) -> usize {
    match lang {
        Lang::En => 0,
        Lang::Ru => 1,
        Lang::Lv => 2,
    }
}

fn tx(lang: Lang, i: usize) -> &'static str {
    TX[i][lang_ix(lang)]
}

fn item_name(lang: Lang, it: &Item) -> String {
    it.name(lang).to_string()
}

fn item_label(lang: Lang, it: &Item) -> String {
    format!("{} {}", it.tier(), it.name(lang)).trim().to_string()
}

/// "5 min", "3 h", "2 d" and whether the data is more than a day old.
fn age_text(lang: Lang, secs: Option<i64>) -> (String, bool) {
    match secs {
        None => ("-".into(), false),
        Some(s) if s < 3600 => (format!("{} {} {}", (s / 60).max(1), tx(lang, T_MIN), tx(lang, T_AGO)), false),
        Some(s) if s < 86400 => (format!("{} {} {}", s / 3600, tx(lang, T_HOUR), tx(lang, T_AGO)), false),
        Some(s) => (format!("{} {} {}", s / 86400, tx(lang, T_DAY), tx(lang, T_AGO)), true),
    }
}

/// Puts what the game's market table showed (fresh scans) over the online quotes, city by city and side by side.
fn merge_game(mut quotes: Vec<Quote>, scans: &[MarketScan], now: i64) -> Vec<Quote> {
    for s in scans {
        let q = match quotes.iter().position(|q| q.city == s.city) {
            Some(i) => &mut quotes[i],
            None => {
                quotes.push(Quote { city: s.city.clone(), sell_min: 0, sell_age: None, buy_max: 0, buy_age: None, game: false });
                quotes.last_mut().unwrap()
            }
        };
        if s.sell_min > 0 && now - s.sell_ts < GAME_FRESH {
            q.sell_min = s.sell_min;
            q.sell_age = Some((now - s.sell_ts).max(0));
            q.game = true;
        }
        if s.buy_max > 0 && now - s.buy_ts < GAME_FRESH {
            q.buy_max = s.buy_max;
            q.buy_age = Some((now - s.buy_ts).max(0));
            q.game = true;
        }
    }
    quotes.retain(|q| q.sell_min > 0 || q.buy_max > 0);
    quotes
}

/// A price with a bar behind it that is as long as the price compared with the largest one.
fn price_cell(ui: &mut egui::Ui, p: &Palette, value: i64, max: i64, color: Color32, best: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(170.0, 22.0), Sense::hover());
    let pt = ui.painter();
    pt.rect_filled(rect, CornerRadius::same(5), p.card_border.gamma_multiply(0.35));
    if value <= 0 {
        pt.text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, "-", FontId::proportional(13.0), p.weak);
        return;
    }
    let mut fill = rect;
    fill.set_width((rect.width() * value as f32 / max.max(1) as f32).max(6.0));
    pt.rect_filled(fill, CornerRadius::same(5), color.gamma_multiply(if best { 0.75 } else { 0.35 }));
    if best {
        pt.rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.5, color), egui::StrokeKind::Inside);
    }
    pt.text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, n(value), FontId::proportional(if best { 14.5 } else { 13.0 }), p.text);
}

/// Draws the icon of an item into `rect`, or a quiet placeholder while it loads.
fn paint_icon(icons: &mut super::icons::IconCache, ctx: &egui::Context, ui: &egui::Ui, p: &Palette, rect: egui::Rect, unique: &str) {
    let pt = ui.painter();
    pt.rect_filled(rect, CornerRadius::same(6), p.card_border.gamma_multiply(0.4));
    if let Some(tex) = icons.get(ctx, unique) {
        pt.image(tex.id(), rect, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
}

impl Market {
    /// Rebuilds the item list when a filter changed.
    fn refresh_list(&mut self, lang: Lang) {
        let key = format!("{:?}|{:?}|{}|{}|{}|{}", self.main, self.sub, self.tier, self.ench, self.text.trim().to_lowercase(), lang_ix(lang));
        if key == self.list_key {
            return;
        }
        self.list_key = key;
        let words: Vec<String> = self.text.to_lowercase().split_whitespace().map(String::from).collect();
        let mut found: Vec<&'static Item> = items::all()
            .filter(|it| {
                let u = it.unique;
                // internal/test items have no real name (the name falls back to the unique id)
                if it.name(Lang::En) == u {
                    return false;
                }
                let Some((main, sub)) = items::market_path(u) else { return false };
                if self.main.is_some_and(|m| m != main) || self.sub.as_ref().is_some_and(|s| *s != sub) {
                    return false;
                }
                let tier = items::tier_of(u);
                if self.tier != 0 && !tier.starts_with(&format!("T{}.", self.tier)) {
                    return false;
                }
                // items without a tier (unique things) have no enchantment either
                if !tier.is_empty() && !tier.ends_with(&format!(".{}", self.ench)) {
                    return false;
                }
                let hay = format!("{} {} {}", it.name(lang), it.name(Lang::En), u).to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .collect();
        found.sort_by(|a, b| (items::tier_of(a.unique), a.name(lang)).cmp(&(items::tier_of(b.unique), b.name(lang))));
        self.list = found;
    }
}

impl App {
    /// Takes over the answer of a finished price request.
    fn market_poll(&mut self) {
        let done = self.market.answer.lock().ok().and_then(|mut a| a.take());
        if let Some((item, res)) = done {
            match res {
                Ok(q) => {
                    self.market.error = None;
                    self.market.shown = Some((item, self.market.quality, Local::now().timestamp(), q));
                }
                Err(e) => {
                    log::error(format!("Price lookup failed: {e}"));
                    self.market.error = Some(e);
                }
            }
        }
    }

    fn market_fetch(&mut self, ctx: &egui::Context, unique: &str) {
        if self.market.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        self.market.error = None;
        let region = self.capture.server.lock().ok().and_then(|s| s.clone()).map(|(r, _)| r);
        let host = prices::host(region.as_deref());
        let (answer, busy, ctx) = (self.market.answer.clone(), self.market.busy.clone(), ctx.clone());
        let (item, quality) = (unique.to_string(), self.market.quality + 1);
        std::thread::spawn(move || {
            let res = prices::fetch_item(host, &item, quality, Local::now().timestamp());
            if let Ok(mut a) = answer.lock() {
                *a = Some((item, res));
            }
            busy.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    /// The market tree on the left: main groups with their sub groups.
    fn market_tree_panel(&mut self, ui: &mut egui::Ui, p: &Palette, lang: Lang) {
        section_title(ui, Icon::Compass, SKY, tx(lang, T_TREE));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("mk_tree").max_height(560.0).auto_shrink([false, false]).show(ui, |ui| {
            if ui.selectable_label(self.market.main.is_none(), RichText::new(tx(lang, T_ALL_ITEMS)).strong()).clicked() {
                self.market.main = None;
                self.market.sub = None;
            }
            for (m, subs) in items::market_tree().iter().enumerate() {
                if subs.is_empty() {
                    continue;
                }
                let open_now = self.market.main == Some(m);
                egui::CollapsingHeader::new(RichText::new(items::MAINS[m][lang_ix(lang)]).strong().color(if open_now { p.accent } else { p.text }))
                    .id_salt(("mk_main", m))
                    .default_open(open_now)
                    .show(ui, |ui| {
                        if ui.selectable_label(open_now && self.market.sub.is_none(), tx(lang, T_ALL)).clicked() {
                            self.market.main = Some(m);
                            self.market.sub = None;
                        }
                        for s in subs {
                            let on = open_now && self.market.sub.as_deref() == Some(s.as_str());
                            if ui.selectable_label(on, items::sub_name(s, lang)).clicked() {
                                self.market.main = Some(m);
                                self.market.sub = Some(s.clone());
                            }
                        }
                    });
            }
        });
    }

    pub(super) fn prices_tab(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        self.icons.set_dir(&self.data_dir);
        if !self.market.loaded {
            self.market.loaded = true;
            let saved = self.tr().db().get_kv("prices_item");
            if let Some(u) = saved.and_then(|u| items::index_of(&u).and_then(items::lookup)) {
                self.market.item = Some(u.unique);
            }
        }
        self.market_poll();
        self.market.refresh_list(lang);
        let ctx = ui.ctx().clone();
        let mut pick: Option<&'static str> = None;
        let mut refresh = false;

        hero(ui, &p, Icon::Coin, GOLD, tx(lang, T_TITLE), tx(lang, T_INTRO));

        ui.horizontal_top(|ui| {
            // ---- left: market tree
            ui.vertical(|ui| {
                ui.set_width(230.0);
                card(ui, &p, |ui| self.market_tree_panel(ui, &p, lang));
            });
            // ---- right: filters, list, details
            ui.vertical(|ui| {
                card(ui, &p, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.market.text).hint_text(tx(lang, T_SEARCH)).desired_width(180.0));
                        ui.label(RichText::new(tx(lang, T_TIER)).small().color(p.weak));
                        egui::ComboBox::from_id_salt("mk_tier").width(100.0).selected_text(if self.market.tier == 0 { tx(lang, T_ANY_TIER).to_string() } else { format!("T{}", self.market.tier) }).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.market.tier, 0, tx(lang, T_ANY_TIER));
                            for tier in 1..=8u8 {
                                ui.selectable_value(&mut self.market.tier, tier, format!("T{tier}"));
                            }
                        });
                        ui.label(RichText::new(tx(lang, T_ENCHANT)).small().color(p.weak));
                        egui::ComboBox::from_id_salt("mk_ench").width(56.0).selected_text(format!(".{}", self.market.ench)).show_ui(ui, |ui| {
                            for e in 0..=4u8 {
                                ui.selectable_value(&mut self.market.ench, e, format!(".{e}"));
                            }
                        });
                        ui.label(RichText::new(tx(lang, T_QUALITY)).small().color(p.weak));
                        let before = self.market.quality;
                        egui::ComboBox::from_id_salt("mk_quality").width(120.0).selected_text(QUALITIES[self.market.quality as usize][lang_ix(lang)]).show_ui(ui, |ui| {
                            for (i, names) in QUALITIES.iter().enumerate() {
                                ui.selectable_value(&mut self.market.quality, i as u8, names[lang_ix(lang)]);
                            }
                        });
                        refresh |= before != self.market.quality;
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("{}: {}", tx(lang, T_ITEMS), self.market.list.len())).small().color(p.weak));
                    if self.market.list.is_empty() {
                        ui.label(RichText::new(tx(lang, T_NO_MATCH)).color(p.weak));
                    }
                    let total = self.market.list.len();
                    egui::ScrollArea::vertical().id_salt("mk_list").max_height(250.0).auto_shrink([false, true]).show_rows(ui, ROW_H, total, |ui, range| {
                        for i in range {
                            let it = self.market.list[i];
                            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H - 2.0), Sense::click());
                            let selected = self.market.item == Some(it.unique);
                            if selected {
                                ui.painter().rect_filled(rect, CornerRadius::same(8), p.accent.gamma_multiply(0.28));
                            } else if resp.hovered() {
                                ui.painter().rect_filled(rect, CornerRadius::same(8), p.card_border.gamma_multiply(0.5));
                            }
                            let icon = egui::Rect::from_min_size(rect.min + vec2(4.0, 2.0), vec2(ROW_H - 6.0, ROW_H - 6.0));
                            paint_icon(&mut self.icons, &ctx, ui, &p, icon, it.unique);
                            ui.painter().text(pos2(icon.right() + 10.0, rect.center().y), Align2::LEFT_CENTER, item_name(lang, it), FontId::proportional(14.0), p.text);
                            ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, it.tier(), FontId::proportional(12.0), p.weak);
                            if resp.clicked() {
                                pick = Some(it.unique);
                            }
                        }
                    });
                });
            });
        });
        ui.add_space(10.0);

        if let Some(u) = pick {
            self.market.item = Some(u);
            self.tr().db().set_kv("prices_item", u);
            refresh = true;
        }
        if refresh && let Some(u) = self.market.item {
            self.market_fetch(&ctx, u);
        }
        self.market_details(ui, &ctx, p, lang);
    }

    /// Prices of the chosen item: tiles and the table of cities.
    fn market_details(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: Palette, lang: Lang) {
        let Some(item) = self.market.item else {
            ui.label(RichText::new(tx(lang, T_PICK)).color(p.weak));
            return;
        };
        let busy = self.market.busy.load(Ordering::SeqCst);
        let now = Local::now().timestamp();
        let tax = self.tr().premium.map(|p| if p { 4 } else { 8 }).unwrap_or(8);
        let online: Vec<Quote> = self.market.shown.clone().filter(|s| s.0 == item && s.1 == self.market.quality).map(|s| s.3).unwrap_or_default();
        let scans = self.tr().db().market_scans(item, self.market.quality as i64 + 1);
        let quotes = merge_game(online, &scans, now);
        let name = items::index_of(item).and_then(items::lookup).map(|i| item_label(lang, i)).unwrap_or_else(|| item.to_string());

        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
            paint_icon(&mut self.icons, ctx, ui, &p, rect, item);
            ui.vertical(|ui| {
                ui.label(RichText::new(format!("{}: {}", tx(lang, T_PRICES_OF), name)).strong().size(17.0));
                ui.horizontal(|ui| {
                    if busy {
                        ui.spinner();
                        ui.label(RichText::new(tx(lang, T_LOADING)).small().color(p.weak));
                    } else if ui.button(tx(lang, T_REFRESH)).clicked() {
                        self.market_fetch(ctx, item);
                    }
                });
            });
        });
        if let Some(e) = &self.market.error {
            ui.label(RichText::new(e).color(p.bad));
        }
        ui.add_space(6.0);

        if quotes.is_empty() {
            if !busy {
                card(ui, &p, |ui| {
                    ui.label(RichText::new(tx(lang, T_NONE)).color(p.weak));
                });
            }
            return;
        }

        // lowest offer = where to buy, highest offer = where to sell, highest buy order = instant sale
        let offers: Vec<&Quote> = quotes.iter().filter(|q| q.sell_min > 0).collect();
        let buy = offers.iter().min_by_key(|q| q.sell_min).copied();
        let sell = offers.iter().max_by_key(|q| q.sell_min).copied();
        let instant = quotes.iter().filter(|q| q.buy_max > 0).max_by_key(|q| q.buy_max);
        let oldest = |q: &Quote| age_text(lang, q.sell_age).0;
        ui.columns(3, |c| {
            if let (Some(b), Some(s)) = (buy, sell) {
                let profit = s.sell_min * (100 - tax) / 100 - b.sell_min;
                stat_tile(&mut c[0], &p, Icon::Down, SKY, tx(lang, T_BUY), n(b.sell_min), format!("{}  ({})", b.city, oldest(b)), b.sell_min as f32 / s.sell_min.max(1) as f32);
                stat_tile(&mut c[1], &p, Icon::Up, GOLD, tx(lang, T_SELL), n(s.sell_min), format!("{}  ({})", s.city, oldest(s)), 1.0);
                let col = if profit >= 0 { MINT } else { p.bad };
                stat_tile(&mut c[2], &p, Icon::Trend, col, tx(lang, T_PROFIT), signed(profit), format!("{} {} %", tx(lang, T_AFTER_TAX), tax), (profit.max(0) as f32 / s.sell_min.max(1) as f32).clamp(0.0, 1.0));
            }
        });
        if let Some(q) = instant {
            ui.label(RichText::new(format!("{}: {}  -  {}", tx(lang, T_INSTANT), n(q.buy_max), q.city)).small().color(p.weak));
            ui.add_space(4.0);
        }

        // ---- table of cities, cheapest offer first
        let max_offer = quotes.iter().map(|q| q.sell_min).max().unwrap_or(0);
        let max_order = quotes.iter().map(|q| q.buy_max).max().unwrap_or(0);
        let mut rows: Vec<&Quote> = quotes.iter().collect();
        rows.sort_by_key(|q| if q.sell_min > 0 { q.sell_min } else { i64::MAX });
        let mut any_stale = false;
        card(ui, &p, |ui| {
            egui::Grid::new("mk_cities").striped(true).num_columns(5).spacing([18.0, 8.0]).show(ui, |ui| {
                for h in [T_CITY, T_OFFERS, T_ORDERS, T_UPDATED, T_SOURCE] {
                    ui.label(RichText::new(tx(lang, h)).small().color(p.weak));
                }
                ui.end_row();
                for q in &rows {
                    let spread = buy.map(|b| b.sell_min) != sell.map(|s| s.sell_min);
                    let is_buy = buy.is_some_and(|b| b.city == q.city) && spread;
                    let is_sell = sell.is_some_and(|s| s.city == q.city) && spread;
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&q.city).strong());
                        if is_buy {
                            ui.label(RichText::new(tx(lang, T_BUY_HERE)).small().strong().color(SKY));
                        } else if is_sell {
                            ui.label(RichText::new(tx(lang, T_SELL_HERE)).small().strong().color(GOLD));
                        }
                    });
                    price_cell(ui, &p, q.sell_min, max_offer, if is_buy { SKY } else if is_sell { GOLD } else { p.accent }, is_buy || is_sell);
                    price_cell(ui, &p, q.buy_max, max_order, MINT, instant.is_some_and(|i| i.city == q.city));
                    let (text, stale) = age_text(lang, q.sell_age.or(q.buy_age));
                    any_stale |= stale;
                    ui.label(RichText::new(text).small().color(if stale { p.bad } else { p.weak }));
                    if q.game {
                        ui.label(RichText::new(format!("\u{25CF} {}", tx(lang, T_GAME))).small().strong().color(MINT));
                    } else {
                        ui.label(RichText::new(tx(lang, T_ONLINE)).small().color(p.weak));
                    }
                    ui.end_row();
                }
            });
        });
        ui.add_space(4.0);
        ui.label(RichText::new(tx(lang, T_HINT)).small().color(p.weak));
        if any_stale {
            ui.label(RichText::new(tx(lang, T_STALE)).small().color(p.bad));
        }
        ui.add_space(10.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote(city: &str, sell: i64, buy: i64) -> Quote {
        Quote { city: city.into(), sell_min: sell, sell_age: Some(99_999), buy_max: buy, buy_age: Some(99_999), game: false }
    }

    #[test]
    fn game_prices_win_when_fresh() {
        let now = 1_800_000_000;
        let online = vec![quote("Lymhurst", 60_000, 50_000), quote("Martlock", 55_000, 0)];
        let scans = vec![
            MarketScan { city: "Lymhurst".into(), sell_min: 48_000, sell_ts: now - 300, buy_max: 0, buy_ts: 0 },
            MarketScan { city: "Caerleon".into(), sell_min: 70_000, sell_ts: now - 100, buy_max: 0, buy_ts: 0 },
            MarketScan { city: "Martlock".into(), sell_min: 10_000, sell_ts: now - 2 * 86_400, buy_max: 0, buy_ts: 0 },
        ];
        let m = merge_game(online, &scans, now);
        let ly = m.iter().find(|q| q.city == "Lymhurst").unwrap();
        assert_eq!((ly.sell_min, ly.sell_age, ly.game, ly.buy_max), (48_000, Some(300), true, 50_000));
        assert!(m.iter().any(|q| q.city == "Caerleon" && q.sell_min == 70_000 && q.game));
        // a stale scan is ignored
        let ma = m.iter().find(|q| q.city == "Martlock").unwrap();
        assert_eq!((ma.sell_min, ma.game), (55_000, false));
    }
}
