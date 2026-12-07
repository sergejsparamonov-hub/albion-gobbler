//! Market compare (part of the Trade tab): pick an item, see in which city it is cheapest to buy and where it
//! sells highest. Prices are the crowd-sourced Albion Data Project quotes, loaded only when you ask for them.

use super::dashboard::{draw_icon, stat_tile, Icon, GOLD, MINT, SKY};
use super::*;
use crate::items::{self, Item};
use crate::prices::{self, Quote};
use egui::{vec2, Align2, FontId, Sense};
use std::sync::atomic::AtomicBool;

/// Longest list shown in the item drop-down (the search narrows it down).
const MAX_LIST: usize = 400;

type Answer = Arc<Mutex<Option<(String, Result<Vec<Quote>, String>)>>>;

/// Everything the market compare remembers between frames.
#[derive(Default)]
pub(super) struct Market {
    cat: usize,
    /// 0 = any tier, else 1..=8.
    tier: u8,
    /// Enchantment 0..=4.
    ench: u8,
    /// Index into `QUALITIES` (quality = index + 1).
    quality: u8,
    text: String,
    item: Option<&'static str>,
    list: Vec<&'static Item>,
    list_total: usize,
    list_key: String,
    /// Item, quality and fetch time of the prices shown, with the prices.
    shown: Option<(String, u8, i64, Vec<Quote>)>,
    error: Option<String>,
    answer: Answer,
    busy: Arc<AtomicBool>,
}

// Texts of this block: [English, Russian, Latvian].
const TX: [[&str; 3]; 30] = [
    ["Market compare", "Сравнение цен рынка", "Tirgus cenu salīdzinājums"],
    ["Pick an item to see where it is cheapest to buy and where it sells highest. Prices are reported by other players (Albion Data Project) and can be out of date.", "Выберите предмет: где его дешевле купить и где дороже продать. Цены присылают другие игроки (Albion Data Project), они могут устареть.", "Izvēlieties priekšmetu: kur to lētāk nopirkt un kur dārgāk pārdot. Cenas sūta citi spēlētāji (Albion Data Project), tās var būt novecojušas."],
    ["Category", "Категория", "Kategorija"],
    ["Tier", "Тир", "Līmenis"],
    ["Enchant", "Зачарование", "Uzlabojums"],
    ["Quality", "Качество", "Kvalitāte"],
    ["Search by name...", "Поиск по названию...", "Meklēt pēc nosaukuma..."],
    ["Pick an item", "Выберите предмет", "Izvēlieties priekšmetu"],
    ["found", "найдено", "atrasts"],
    ["Check prices", "Проверить цены", "Pārbaudīt cenas"],
    ["Loading prices...", "Загрузка цен...", "Ielādē cenas..."],
    ["Buy cheapest", "Купить дешевле всего", "Lētākā pirkšana"],
    ["Sell highest", "Продать дороже всего", "Dārgākā pārdošana"],
    ["Profit per item", "Прибыль с предмета", "Peļņa par vienību"],
    ["Instant sale to a buy order", "Мгновенная продажа по заявке на покупку", "Tūlītēja pārdošana pirkuma pieteikumam"],
    ["City", "Город", "Pilsēta"],
    ["Sell offers (lowest)", "Продают (минимум)", "Pārdod (zemākā)"],
    ["Buy orders (highest)", "Покупают (максимум)", "Pērk (augstākā)"],
    ["Updated", "Обновлено", "Atjaunots"],
    ["No prices known for this item: nobody has reported it recently.", "Цен на этот предмет нет: давно никто не присылал данные.", "Šim priekšmetam cenu nav: neviens nesen nav sūtījis datus."],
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
];
const T_TITLE: usize = 0;
const T_INTRO: usize = 1;
const T_CATEGORY: usize = 2;
const T_TIER: usize = 3;
const T_ENCHANT: usize = 4;
const T_QUALITY: usize = 5;
const T_SEARCH: usize = 6;
const T_PICK: usize = 7;
const T_FOUND: usize = 8;
const T_CHECK: usize = 9;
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

const CATEGORY_NAMES: [[&str; 3]; items::CATEGORIES] = [
    ["All items", "Все предметы", "Visi priekšmeti"],
    ["Mounts", "Ездовые животные", "Jājamdzīvnieki"],
    ["Weapons and off-hands", "Оружие и левая рука", "Ieroči"],
    ["Armor", "Броня", "Bruņas"],
    ["Helmets", "Шлемы", "Ķiveres"],
    ["Shoes", "Обувь", "Apavi"],
    ["Capes and bags", "Плащи и сумки", "Apmetņi un somas"],
    ["Resources", "Ресурсы", "Resursi"],
    ["Food, potions, fish", "Еда, зелья, рыба", "Ēdiens, dzērieni, zivis"],
    ["Artefacts, runes, souls", "Артефакты, руны, души", "Artefakti, rūnas, dvēseles"],
    ["Journals", "Журналы", "Žurnāli"],
    ["Other", "Прочее", "Citi"],
];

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

impl Market {
    /// Rebuilds the drop-down list when a filter changed.
    fn refresh_list(&mut self, lang: Lang) {
        let key = format!("{}|{}|{}|{}|{}", self.cat, self.tier, self.ench, self.text.trim().to_lowercase(), lang_ix(lang));
        if key == self.list_key {
            return;
        }
        self.list_key = key;
        let words: Vec<String> = self.text.to_lowercase().split_whitespace().map(String::from).collect();
        let mut found: Vec<&'static Item> = items::all()
            .filter(|it| {
                let u = it.unique;
                let Some(cat) = items::category(u) else { return false };
                if self.cat != 0 && cat != self.cat {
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
        self.list_total = found.len();
        found.truncate(MAX_LIST);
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
                    log::error(format!("Market compare failed: {e}"));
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

    pub(super) fn market_section(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        self.market_poll();
        self.market.refresh_list(lang);
        let busy = self.market.busy.load(Ordering::SeqCst);
        let ctx = ui.ctx().clone();
        let mut pick: Option<&'static str> = None;
        let mut refresh = false;

        // ---- banner with the filters
        egui::Frame::new()
            .fill(p.accent.gamma_multiply(0.14))
            .stroke(Stroke::new(1.5, p.accent))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    draw_icon(ui, Icon::Coin, 56.0, GOLD);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(tx(lang, T_TITLE)).size(22.0).strong());
                        ui.label(RichText::new(tx(lang, T_INTRO)).small().color(p.weak));
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tx(lang, T_CATEGORY)).small().color(p.weak));
                    egui::ComboBox::from_id_salt("mk_cat").width(190.0).selected_text(CATEGORY_NAMES[self.market.cat][lang_ix(lang)]).show_ui(ui, |ui| {
                        for (i, names) in CATEGORY_NAMES.iter().enumerate() {
                            ui.selectable_value(&mut self.market.cat, i, names[lang_ix(lang)]);
                        }
                    });
                    ui.label(RichText::new(tx(lang, T_TIER)).small().color(p.weak));
                    egui::ComboBox::from_id_salt("mk_tier").width(110.0).selected_text(if self.market.tier == 0 { tx(lang, T_ANY_TIER).to_string() } else { format!("T{}", self.market.tier) }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.market.tier, 0, tx(lang, T_ANY_TIER));
                        for tier in 1..=8u8 {
                            ui.selectable_value(&mut self.market.tier, tier, format!("T{tier}"));
                        }
                    });
                    ui.label(RichText::new(tx(lang, T_ENCHANT)).small().color(p.weak));
                    egui::ComboBox::from_id_salt("mk_ench").width(60.0).selected_text(format!(".{}", self.market.ench)).show_ui(ui, |ui| {
                        for e in 0..=4u8 {
                            ui.selectable_value(&mut self.market.ench, e, format!(".{e}"));
                        }
                    });
                    ui.label(RichText::new(tx(lang, T_QUALITY)).small().color(p.weak));
                    let before = self.market.quality;
                    egui::ComboBox::from_id_salt("mk_quality").width(130.0).selected_text(QUALITIES[self.market.quality as usize][lang_ix(lang)]).show_ui(ui, |ui| {
                        for (i, names) in QUALITIES.iter().enumerate() {
                            ui.selectable_value(&mut self.market.quality, i as u8, names[lang_ix(lang)]);
                        }
                    });
                    refresh |= before != self.market.quality;
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.market.text).hint_text(tx(lang, T_SEARCH)).desired_width(190.0));
                    let current = self.market.item.and_then(items::index_of).and_then(items::lookup).map(|i| item_label(lang, i));
                    let shown = current.unwrap_or_else(|| format!("{} ({} {})", tx(lang, T_PICK), self.market.list_total, tx(lang, T_FOUND)));
                    egui::ComboBox::from_id_salt("mk_item").width(330.0).selected_text(shown).show_ui(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            for it in &self.market.list {
                                if ui.selectable_label(self.market.item == Some(it.unique), item_label(lang, it)).clicked() {
                                    pick = Some(it.unique);
                                }
                            }
                        });
                    });
                    if busy {
                        ui.spinner();
                        ui.label(RichText::new(tx(lang, T_LOADING)).small().color(p.weak));
                    } else if ui.add_enabled(self.market.item.is_some(), egui::Button::new(tx(lang, T_CHECK))).clicked() {
                        refresh = true;
                    }
                });
            });
        ui.add_space(10.0);

        if let Some(u) = pick {
            self.market.item = Some(u);
            refresh = true;
        }
        if refresh && let Some(u) = self.market.item {
            self.market_fetch(&ctx, u);
        }

        let Some(item) = self.market.item else {
            ui.label(RichText::new(tx(lang, T_PICK)).color(p.weak));
            ui.add_space(8.0);
            return;
        };
        if let Some(e) = &self.market.error {
            ui.label(RichText::new(e).color(p.bad));
            ui.add_space(8.0);
        }
        // prices shown belong to the chosen item; otherwise they are still loading
        let Some((shown_item, _, _, quotes)) = self.market.shown.clone().filter(|s| s.0 == item) else { return };
        let name = items::index_of(&shown_item).and_then(items::lookup).map(|i| item_label(lang, i)).unwrap_or(shown_item);
        let tax = self.settings.trade_tax;

        // lowest offer = where to buy, highest offer = where to sell, highest buy order = instant sale
        let offers: Vec<&Quote> = quotes.iter().filter(|q| q.sell_min > 0).collect();
        let buy = offers.iter().min_by_key(|q| q.sell_min).copied();
        let sell = offers.iter().max_by_key(|q| q.sell_min).copied();
        let instant = quotes.iter().filter(|q| q.buy_max > 0).max_by_key(|q| q.buy_max);

        ui.horizontal(|ui| {
            draw_icon(ui, Icon::Star, 26.0, GOLD);
            ui.label(RichText::new(format!("{}: {}", tx(lang, T_PRICES_OF), name)).strong().size(16.0));
        });
        ui.add_space(6.0);

        if quotes.is_empty() {
            card(ui, &p, |ui| {
                ui.label(RichText::new(tx(lang, T_NONE)).color(p.weak));
            });
            return;
        }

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
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}: {}  -  {}", tx(lang, T_INSTANT), n(q.buy_max), q.city)).small().color(p.weak));
            });
            ui.add_space(4.0);
        }

        // ---- table of cities, cheapest offer first
        let max_offer = quotes.iter().map(|q| q.sell_min).max().unwrap_or(0);
        let max_order = quotes.iter().map(|q| q.buy_max).max().unwrap_or(0);
        let mut rows: Vec<&Quote> = quotes.iter().collect();
        rows.sort_by_key(|q| if q.sell_min > 0 { q.sell_min } else { i64::MAX });
        let mut any_stale = false;
        card(ui, &p, |ui| {
            egui::Grid::new("mk_cities").striped(true).num_columns(4).spacing([18.0, 8.0]).show(ui, |ui| {
                for h in [T_CITY, T_OFFERS, T_ORDERS, T_UPDATED] {
                    ui.label(RichText::new(tx(lang, h)).small().color(p.weak));
                }
                ui.end_row();
                for q in &rows {
                    let is_buy = buy.is_some_and(|b| b.city == q.city) && buy.map(|b| b.sell_min) != sell.map(|s| s.sell_min);
                    let is_sell = sell.is_some_and(|s| s.city == q.city) && buy.map(|b| b.sell_min) != sell.map(|s| s.sell_min);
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
                    ui.end_row();
                }
            });
        });
        if any_stale {
            ui.label(RichText::new(tx(lang, T_STALE)).small().color(p.bad));
        }
        ui.add_space(10.0);
    }
}
