//! The layout of a base, camp or location: plain blocks the player puts where they saw buildings, by eye or
//! from their screenshots. They belong to the spot and stay on this PC.
use super::*;

/// One building, a set of buildings, a large outpost (web/trip/blocks.js draws them).
pub const BLOCKS: &[&str] = &["building", "group", "outpost"];
const MOST: usize = 60;
/// Metres: how far from the spot, how wide or long, how high.
const FAR: f64 = 1_000.0;
const SIDE: (f64, f64) = (3.0, 600.0);
const TALL: (f64, f64) = (2.0, 200.0);

/// What it is; metres east and north of the spot; width, length and height; degrees turned, clockwise.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block(String, f64, f64, f64, f64, f64, f64);

impl Block {
    fn read(v: &Value) -> Option<Self> {
        let num = |i: usize, lo: f64, hi: f64| v[i].as_f64().filter(|n| n.is_finite()).map(|n| (n.clamp(lo, hi) * 10.0).round() / 10.0);
        let kind = v[0].as_str().filter(|k| BLOCKS.contains(k))?;
        let turn = v[6].as_f64().filter(|n| n.is_finite())?.rem_euclid(360.0).round() % 360.0;
        Some(Self(kind.to_owned(), num(1, -FAR, FAR)?, num(2, -FAR, FAR)?, num(3, SIDE.0, SIDE.1)?, num(4, SIDE.0, SIDE.1)?, num(5, TALL.0, TALL.1)?, turn))
    }
}

impl Nav {
    /// Saves the layout of a spot on the ground; an empty list takes it away.
    pub fn set_blocks(&mut self, id: u64, blocks: &Value) -> Result<String, String> {
        let list = blocks.as_array().ok_or("No layout.")?;
        if list.len() > MOST {
            return Err(format!("A layout holds up to {MOST} blocks."));
        }
        let new: Vec<Block> = list.iter().map(Block::read).collect::<Option<_>>().ok_or("That isn't a layout.")?;
        let b = self.saved.bookmarks.iter_mut().find(|b| b.id == id).ok_or("No such bookmark.")?;
        if is_space(b.body_key()) {
            return Err("Layouts are for spots on a planet or moon.".into());
        }
        b.blocks = new;
        let said = if b.blocks.is_empty() { format!("{} has no layout now.", b.name) } else { format!("Layout of {} saved.", b.name) };
        self.store();
        Ok(said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_is_kept_within_bounds_and_not_shared() {
        let mut n = Nav::load(None);
        n.fix(Pos { x: 295_000.0, y: 0.0, z: 0.0 }, "Daymar", "Daymar", true, 1_000);
        let id = n.save("Camp", "camp", "").unwrap().id;
        n.set_blocks(id, &json!([["building", 12.34, -5, 20, 14, 6, -90], ["outpost", 5000, 0, 9999, 1, 1, 360]])).unwrap();
        let b = n.saved.bookmarks[0].clone();
        assert_eq!(b.blocks[0], Block("building".into(), 12.3, -5.0, 20.0, 14.0, 6.0, 270.0));
        assert_eq!(b.blocks[1], Block("outpost".into(), 1000.0, 0.0, 600.0, 3.0, 2.0, 0.0));
        assert!(n.set_blocks(id, &json!([["castle", 0, 0, 5, 5, 5, 0]])).is_err() && n.set_blocks(id, &json!([["group", null, 0, 5, 5, 5, 0]])).is_err());
        assert_eq!(n.saved.bookmarks[0].blocks.len(), 2);
        assert_eq!(serde_json::from_value::<Bookmark>(json!(b)).unwrap().blocks, b.blocks);
        n.set_blocks(id, &json!([])).unwrap();
        assert!(json!(n.saved.bookmarks[0]).get("blocks").is_none());
    }
}
