//! Hex grid maths: axial coordinates (`q`, `r`) for distances and neighbours,
//! "odd-r" offset coordinates (`col`, `row`) for a rectangular map. Pointy-top
//! hexes. Integer only, so it is identical on every platform.

use serde::{Deserialize, Serialize};

/// A hex in axial coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Hex {
    pub q: i32,
    pub r: i32,
}

/// The six directions, in a fixed order (east, then counter-clockwise).
const DIRECTIONS: [(i32, i32); 6] = [(1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1)];

impl Hex {
    pub const fn new(q: i32, r: i32) -> Self {
        Self { q, r }
    }

    /// The six neighbours, always in the same order.
    pub fn neighbours(self) -> [Hex; 6] {
        DIRECTIONS.map(|(dq, dr)| Hex::new(self.q + dq, self.r + dr))
    }

    /// Steps between two hexes.
    pub fn distance(self, other: Hex) -> u32 {
        let dq = self.q - other.q;
        let dr = self.r - other.r;
        let ds = -dq - dr;
        dq.unsigned_abs()
            .max(dr.unsigned_abs())
            .max(ds.unsigned_abs())
    }

    /// The hexes exactly `radius` steps away, in a fixed order (just `self`
    /// for radius 0).
    pub fn ring(self, radius: u32) -> Vec<Hex> {
        if radius == 0 {
            return vec![self];
        }
        let r = radius as i32;
        let (dq, dr) = DIRECTIONS[4];
        let mut h = Hex::new(self.q + dq * r, self.r + dr * r);
        let mut out = Vec::with_capacity(6 * radius as usize);
        for (dq, dr) in DIRECTIONS {
            for _ in 0..radius {
                out.push(h);
                h = Hex::new(h.q + dq, h.r + dr);
            }
        }
        out
    }

    /// From offset ("odd-r": odd rows shifted half a hex right).
    pub fn from_offset(col: i32, row: i32) -> Self {
        Hex::new(col - (row - (row & 1)) / 2, row)
    }

    /// To offset ("odd-r"): `(col, row)`.
    pub fn to_offset(self) -> (i32, i32) {
        (self.q + (self.r - (self.r & 1)) / 2, self.r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_round_trips() {
        for row in -5..5 {
            for col in -5..5 {
                assert_eq!(Hex::from_offset(col, row).to_offset(), (col, row));
            }
        }
    }

    #[test]
    fn neighbours_are_one_step_away_and_distinct() {
        let h = Hex::new(3, -2);
        let n = h.neighbours();
        for (i, a) in n.iter().enumerate() {
            assert_eq!(h.distance(*a), 1);
            for b in &n[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn a_ring_holds_every_hex_at_that_distance_once() {
        let c = Hex::new(2, 1);
        for radius in 0..5 {
            let ring = c.ring(radius);
            assert_eq!(
                ring.len(),
                if radius == 0 { 1 } else { 6 * radius as usize }
            );
            for (i, h) in ring.iter().enumerate() {
                assert_eq!(c.distance(*h), radius);
                assert!(!ring[i + 1..].contains(h));
            }
        }
    }

    #[test]
    fn distance_is_symmetric_and_counts_steps() {
        let a = Hex::new(0, 0);
        let b = Hex::new(3, -1);
        assert_eq!(a.distance(b), 3);
        assert_eq!(b.distance(a), 3);
        assert_eq!(a.distance(Hex::new(-2, -2)), 4);
    }
}
