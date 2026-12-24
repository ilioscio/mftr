//! Building toward an item (18 §2.1): its recipe tree against an inventory, what's still to
//! pay, the purchases that get there, and the best part gold buys right now. The shop, the
//! HUD's quick-buy strip and the client's buy button all read these, so they never disagree.
//!
//! The world's buying rule (`items::price`) discounts an item by its *direct* parts only: a
//! Long Knife doesn't discount Duskfang, it discounts the Whetted Kris that Duskfang is made
//! of. [`purchases`] therefore buys such a part first, so no gold already spent is lost.

use crate::items::{self, INVENTORY, Shopper};

/// One item in a build tree, breadth first (the goal is node 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: u8,
    /// Its parent's index (`None` for the goal).
    pub parent: Option<usize>,
    pub depth: u8,
    /// In the inventory, and used by this node (each held item counts once).
    pub owned: bool,
    /// Under an owned item: no longer needed.
    pub covered: bool,
}

/// `goal`'s recipe tree against `inventory`. Held items are matched from the top down, so one
/// that fits in two places is used where it saves a step. The goal itself is never "owned".
pub fn tree(goal: u8, inventory: &[u8; INVENTORY]) -> Vec<Node> {
    let mut nodes = Vec::new();
    if items::item(goal).is_none() {
        return nodes;
    }
    let mut held = *inventory;
    nodes.push(Node { id: goal, parent: None, depth: 0, owned: false, covered: false });
    let mut i = 0;
    while i < nodes.len() {
        let n = nodes[i];
        for &part in items::item(n.id).map_or(&[][..], |it| it.recipe) {
            let covered = n.owned || n.covered;
            let slot = if covered { None } else { held.iter().position(|h| *h == part) };
            if let Some(s) = slot {
                held[s] = 0;
            }
            nodes.push(Node { id: part, parent: Some(i), depth: n.depth + 1, owned: slot.is_some(), covered });
        }
        i += 1;
    }
    nodes
}

/// Gold still to pay for `id` with this inventory: its cost less every part held, at any depth.
pub fn remaining(id: u8, inventory: &[u8; INVENTORY]) -> f32 {
    if items::sold_by_charge(id) {
        return items::item(id).map_or(0.0, |it| it.cost);
    }
    let cost = |id: u8| items::item(id).map_or(0.0, |it| it.cost);
    let paid: f32 = tree(id, inventory).iter().filter(|n| n.owned).map(|n| cost(n.id)).sum();
    (cost(id) - paid).max(0.0)
}

/// What to buy, in order, to turn this inventory into `id` for [`remaining`] gold: the parts
/// that hold something we own deeper down, then the item. Usually just the item.
pub fn purchases(id: u8, inventory: &[u8; INVENTORY]) -> Vec<u8> {
    fn go(i: usize, nodes: &[Node], out: &mut Vec<u8>) {
        for (c, n) in nodes.iter().enumerate().filter(|(_, n)| n.parent == Some(i)) {
            if !n.owned && holds(c, nodes) {
                go(c, nodes, out);
            }
        }
        out.push(nodes[i].id);
    }
    fn holds(i: usize, nodes: &[Node]) -> bool {
        nodes.iter().enumerate().any(|(c, n)| n.parent == Some(i) && (n.owned || holds(c, nodes)))
    }
    if items::sold_by_charge(id) {
        return vec![id];
    }
    let nodes = tree(id, inventory);
    let mut out = Vec::new();
    if !nodes.is_empty() {
        go(0, &nodes, &mut out);
    }
    out
}

/// Why `id` can't be bought into this inventory, gold aside (`None`: it can).
pub fn blocked(
    id: u8,
    inventory: &[u8; INVENTORY],
    charges: &[u8; INVENTORY],
    shopper: Shopper,
) -> Option<&'static str> {
    const FULL: &str = "Your inventory is full: sell something first";
    if let Some((most, refills)) = items::stackable(id).filter(|_| items::sold_by_charge(id)) {
        if items::placeable(id) && !shopper.wards {
            return Some("No wards on this map");
        }
        let held = inventory.iter().position(|i| *i == id);
        return match held {
            Some(_) if refills => Some("You already have one"),
            Some(s) if charges[s] < most => None,
            _ if inventory.contains(&0) => None,
            _ => Some(FULL),
        };
    }
    let mut inv = *inventory;
    for step in purchases(id, inventory) {
        let (_, used) = items::price(step, &inv)?;
        for s in used {
            inv[s] = 0;
        }
        if let Some(why) = items::refusal(step, &inv, shopper) {
            return Some(why);
        }
        let Some(slot) = inv.iter().position(|i| *i == 0) else { return Some(FULL) };
        inv[slot] = step;
    }
    None
}

/// The dearest step toward `goal` that `gold` pays for now, and its price: the goal itself when
/// it can be finished, else the part that puts the most gold to use.
pub fn next_part(
    goal: u8,
    inventory: &[u8; INVENTORY],
    charges: &[u8; INVENTORY],
    gold: f32,
    shopper: Shopper,
) -> Option<(u8, f32)> {
    let mut best: Option<(u8, f32)> = None;
    for n in tree(goal, inventory).iter().filter(|n| !n.owned && !n.covered) {
        let price = remaining(n.id, inventory);
        if price <= gold && best.is_none_or(|(_, p)| price > p) && blocked(n.id, inventory, charges, shopper).is_none()
        {
            best = Some((n.id, price));
            if n.parent.is_none() {
                return best;
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::*;

    const NONE: [u8; INVENTORY] = [0; INVENTORY];
    const ANY: Shopper = Shopper { wards: true, claim: true, quest: quest::DONE };

    fn inv(ids: &[u8]) -> [u8; INVENTORY] {
        let mut out = NONE;
        out[..ids.len()].copy_from_slice(ids);
        out
    }

    #[test]
    fn parts_count_at_any_depth_and_once() {
        assert_eq!(remaining(DUSKFANG, &NONE), 3000.0);
        // One Long Knife inside the Whetted Kris.
        assert_eq!(remaining(DUSKFANG, &inv(&[LONG_KNIFE])), 2650.0);
        assert_eq!(purchases(DUSKFANG, &inv(&[LONG_KNIFE])), vec![WHETTED_KRIS, DUSKFANG]);
        // The Kris covers its own parts: a spare Long Knife has no use.
        let t = tree(DUSKFANG, &inv(&[WHETTED_KRIS, LONG_KNIFE]));
        assert_eq!(t.iter().filter(|n| n.owned).count(), 1);
        assert_eq!(t.iter().filter(|n| n.covered).count(), 2);
        assert_eq!(remaining(DUSKFANG, &inv(&[WHETTED_KRIS, LONG_KNIFE])), 2000.0);
        assert_eq!(purchases(DUSKFANG, &inv(&[WHETTED_KRIS])), vec![DUSKFANG]);
        assert_eq!(purchases(DUSKFANG, &NONE), vec![DUSKFANG]);
    }

    /// From any one or two parts, for every item: the purchases cost what `remaining` says,
    /// by the world's own rule, and leave the item.
    #[test]
    fn the_purchases_cost_what_the_shop_says() {
        for it in CATALOG.iter().filter(|it| !sold_by_charge(it.id)) {
            let order = buy_order(it.id);
            for a in &order[..order.len() - 1] {
                for b in &order[..order.len() - 1] {
                    let start = inv(&[*a, *b]);
                    let want = remaining(it.id, &start);
                    let mut held = start;
                    let mut paid = 0.0;
                    for step in purchases(it.id, &start) {
                        let (cost, used) = price(step, &held).unwrap();
                        for s in used {
                            held[s] = 0;
                        }
                        paid += cost;
                        let slot = held.iter().position(|i| *i == 0).unwrap();
                        held[slot] = step;
                    }
                    assert_eq!(paid, want, "{} from {start:?}", it.name);
                    assert!(held.contains(&it.id));
                }
            }
        }
    }

    #[test]
    fn the_next_part_is_the_dearest_gold_buys() {
        let next = |have: &[u8], gold| next_part(DUSKFANG, &inv(have), &NONE, gold, ANY).map(|n| n.0);
        assert_eq!(next(&[], 100.0), None);
        assert_eq!(next(&[], 360.0), Some(LONG_KNIFE));
        assert_eq!(next(&[], 900.0), Some(HEAVY_PICK));
        assert_eq!(next(&[], 1000.0), Some(WHETTED_KRIS));
        assert_eq!(next(&[LONG_KNIFE, LONG_KNIFE], 320.0), Some(WHETTED_KRIS));
        assert_eq!(next(&[], 3000.0), Some(DUSKFANG));
        assert_eq!(next(&[WHETTED_KRIS, HEAVY_PICK, FOCUS_CHARM], 725.0), Some(DUSKFANG));
    }

    #[test]
    fn what_cant_be_bought_says_why() {
        let why = |id, have: &[u8], s| blocked(id, &inv(have), &NONE, s);
        assert_eq!(why(DUSKFANG, &[], ANY), None);
        assert!(why(DUSKFANG, &[DUSKFANG], ANY).is_some());
        assert!(why(BOOTS, &[SWIFT_BOOTS], ANY).is_some());
        assert_eq!(why(SWIFT_BOOTS, &[BOOTS], ANY), None);
        assert!(why(BARKLING, &[], Shopper { claim: false, ..ANY }).is_some());
        assert!(why(REFILLABLE_FLASK, &[REFILLABLE_FLASK], ANY).is_some());
        // Six slots full: only what uses one of them up.
        let full = [LONG_KNIFE, BOOTS, SPARK_SHARD, VITAL_CRYSTAL, QUICK_DAGGER, PADDED_VEST];
        assert!(why(HEAVY_PICK, &full, ANY).is_some());
        assert_eq!(why(WHETTED_KRIS, &full, ANY), None);
    }
}
