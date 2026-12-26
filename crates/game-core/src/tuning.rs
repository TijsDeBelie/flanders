//! Other prices than the game's, for one run of the balancing tool (docs/BALANCE.md): `PRICES="unit:3=6:4,8:4;building:3=2:20"` gives a knight and a watchtower
//! the goods 6 (4 of them), 8 (4) and 2 (20). Read once, when the tables are first used.
use crate::catalog::Amount;

pub const ENV: &str = "PRICES";

pub(crate) fn price(unit: bool, index: usize) -> Option<&'static [Amount]> {
    let all = std::env::var(ENV).ok()?; let name = format!("{}:{index}", if unit { "unit" } else { "building" });
    let goods = all.split(';').find_map(|item| item.split_once('=').filter(|(who, _)| *who == name).map(|(_, goods)| goods.to_string()))?;
    let cost: Vec<Amount> = goods.split(',').filter_map(|g| { let (r, n) = g.split_once(':')?; Some((r.parse().ok()?, n.parse().ok()?)) }).collect();
    Some(Box::leak(cost.into_boxed_slice()))
}

pub fn line(unit: bool, index: usize, goods: &[Amount]) -> String {
    format!("{}:{index}={}", if unit { "unit" } else { "building" }, goods.iter().map(|(r, n)| format!("{r}:{n}")).collect::<Vec<_>>().join(","))
}
