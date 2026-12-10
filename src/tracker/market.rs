//! The game's own market table: when you open the market of a city the game sends the sell offers and buy orders
//! as JSON texts. Gobbler keeps the lowest offer and the highest order per city, item and quality, so the Prices
//! tab can show what is really on the market table right now. Read only, nothing is sent anywhere.
//! The messages are found by their content (not by an operation code), because codes change between patches.

use super::*;

/// Cities whose market is tracked (same names as the Data Project uses).
pub const CITIES: [&str; 8] = ["Caerleon", "Bridgewatch", "Fort Sterling", "Lymhurst", "Martlock", "Thetford", "Brecilien", "Black Market"];

/// One item and quality found in a market message: lowest sell offer and highest buy order (silver).
#[derive(Debug, PartialEq)]
pub struct Found {
    pub item: String,
    pub quality: i64,
    pub sell: Option<i64>,
    pub buy: Option<i64>,
}

/// Market city of a game zone id ("1002" is Lymhurst Market): the zone name has to start with a city name.
pub fn city_of_zone(zone: &str) -> Option<&'static str> {
    let label = crate::routes::zone_label(zone);
    CITIES.iter().copied().find(|c| label.starts_with(c))
}

/// Reads market order texts. Orders of `own` (your own character) are skipped: they are not market prices.
pub fn parse_orders(texts: &[String], own: &str) -> Vec<Found> {
    let mut by: HashMap<(String, i64), Found> = HashMap::new();
    for t in texts {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(t) else { continue };
        let (Some(id), Some(price)) = (v["ItemTypeId"].as_str(), v["UnitPriceSilver"].as_i64()) else { continue };
        let price = price / 10_000;
        if price <= 0 {
            continue;
        }
        let mine = |k: &str| !own.is_empty() && v[k].as_str().is_some_and(|n| n.eq_ignore_ascii_case(own));
        if mine("SellerName") || mine("BuyerName") {
            continue;
        }
        let ench = v["EnchantmentLevel"].as_i64().unwrap_or(0);
        let item = if id.contains('@') || ench <= 0 { id.to_string() } else { format!("{id}@{ench}") };
        let quality = v["QualityLevel"].as_i64().unwrap_or(1).clamp(1, 5);
        let f = by.entry((item.clone(), quality)).or_insert(Found { item, quality, sell: None, buy: None });
        match v["AuctionType"].as_str() {
            Some("offer") => f.sell = Some(f.sell.map_or(price, |s| s.min(price))),
            Some("request") => f.buy = Some(f.buy.map_or(price, |b| b.max(price))),
            _ => {}
        }
    }
    by.into_values().filter(|f| f.sell.is_some() || f.buy.is_some()).collect()
}

impl Tracker {
    /// Looks at an answer of the game: if it is a list of market orders, the prices are stored for the city
    /// the character stands in.
    pub(super) fn try_market_scan(&mut self, now: i64, params: &Params) {
        let Some(texts) = params.values().filter_map(|v| v.as_strs()).find(|l| l.first().is_some_and(|s| s.starts_with('{') && s.contains("UnitPriceSilver"))) else { return };
        if !self.market_logged {
            self.market_logged = true;
            log::info(format!("Market message ({} orders), first: {}", texts.len(), texts[0].chars().take(500).collect::<String>()));
        }
        let zone = self.zone.clone().unwrap_or_default();
        let Some(city) = city_of_zone(&zone) else {
            log::info(format!("Market orders seen in zone {zone}, which is not a market city: ignored"));
            return;
        };
        let own = self.character.clone().unwrap_or_default();
        let found = parse_orders(texts, if own == UNKNOWN { "" } else { &own });
        for f in &found {
            self.db.save_market_scan(city, &f.item, f.quality, now, f.sell, f.buy);
        }
        if let Some(f) = found.first() {
            log::info(format!("Market scan: {city} {} (quality {}), {} item(s): lowest offer {:?}, highest order {:?}", f.item, f.quality, found.len(), f.sell, f.buy));
        }
        self.db.purge_market_scans(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(item: &str, ty: &str, price: i64, q: i64, seller: &str) -> String {
        format!(r#"{{"Id":1,"UnitPriceSilver":{},"Amount":1,"Tier":4,"AuctionType":"{ty}","ItemTypeId":"{item}","QualityLevel":{q},"EnchantmentLevel":0,"SellerName":"{seller}"}}"#, price * 10_000)
    }

    #[test]
    fn lowest_offer_and_highest_order() {
        let t = vec![order("T4_MOUNT_HORSE", "offer", 50_000, 1, "A"), order("T4_MOUNT_HORSE", "offer", 48_000, 1, "B"), order("T4_MOUNT_HORSE", "request", 40_000, 1, "C"), order("T4_MOUNT_HORSE", "request", 42_000, 1, "D"), order("T4_MOUNT_HORSE", "offer", 70_000, 3, "E")];
        let mut f = parse_orders(&t, "");
        f.sort_by_key(|x| x.quality);
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].sell, f[0].buy), (Some(48_000), Some(42_000)));
        assert_eq!((f[1].quality, f[1].sell, f[1].buy), (3, Some(70_000), None));
    }

    #[test]
    fn own_orders_are_skipped() {
        let t = vec![order("T4_WOOD", "offer", 100, 1, "Me"), order("T4_WOOD", "offer", 150, 1, "Other")];
        assert_eq!(parse_orders(&t, "me")[0].sell, Some(150));
    }

    #[test]
    fn market_zone_names_give_the_city() {
        assert_eq!(city_of_zone("1002"), Some("Lymhurst"));
        assert_eq!(city_of_zone("3008"), Some("Martlock"));
        assert_eq!(city_of_zone("4002"), Some("Fort Sterling"));
        assert_eq!(city_of_zone("0004"), None);
    }
}
