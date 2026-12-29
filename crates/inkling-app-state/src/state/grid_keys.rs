//! Arrow keys on the card grid: they go by where cards sit, not by list order.

use super::InklingApp;

/// Where a card sits in the masonry: its column, top and bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CardPlace {
    pub lane: u16,
    pub start: f32,
    pub end: f32,
}

/// The move a key asks for on the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridMove {
    Up,
    Down,
    Left,
    Right,
    First,
    Last,
}

/// The card `step` reaches from the one at `from`, or `None` when nothing lies that way.
/// Up and Down stay in the column; Left and Right take the card beside this one's middle in
/// the nearest column that has cards.
fn move_from(places: &[CardPlace], from: usize, step: GridMove) -> Option<usize> {
    match step {
        GridMove::First => return (!places.is_empty()).then_some(0),
        GridMove::Last => return places.len().checked_sub(1),
        _ => {}
    }
    let here = *places.get(from)?;
    if matches!(step, GridMove::Up | GridMove::Down) {
        let down = step == GridMove::Down;
        return places
            .iter()
            .enumerate()
            .filter(|(_, card)| card.lane == here.lane)
            .filter(|(_, card)| {
                if down {
                    card.start > here.start
                } else {
                    card.start < here.start
                }
            })
            .min_by(|(_, a), (_, b)| {
                (a.start - here.start)
                    .abs()
                    .total_cmp(&(b.start - here.start).abs())
            })
            .map(|(index, _)| index);
    }
    let right = step == GridMove::Right;
    let lane = places
        .iter()
        .map(|card| card.lane)
        .filter(|&lane| {
            if right {
                lane > here.lane
            } else {
                lane < here.lane
            }
        })
        .min_by_key(|&lane| lane.abs_diff(here.lane))?;
    let middle = f32::midpoint(here.start, here.end);
    // 0 for the card beside this one's middle, else how far its nearest edge is from it.
    let gap = |card: &CardPlace| (card.start - middle).max(middle - card.end).max(0.0);
    places
        .iter()
        .enumerate()
        .filter(|(_, card)| card.lane == lane)
        .min_by(|(_, a), (_, b)| gap(a).total_cmp(&gap(b)))
        .map(|(index, _)| index)
}

impl InklingApp {
    /// Moves the keyboard from `from` (the card that has it, if any) to the card `step`
    /// reaches, and returns the card it is now on.
    pub fn move_card_focus(&mut self, from: Option<&str>, step: GridMove) -> Option<String> {
        let shown: Vec<String> = self
            .current_visible_cards()
            .into_iter()
            .map(|card| card.id.clone())
            .collect();
        if shown.is_empty() {
            self.library.focused_card_index = None;
            return None;
        }
        let at = from.and_then(|from| shown.iter().position(|id| id == from));
        let next = match at {
            None => 0,
            Some(at) => move_from(&self.grid_places.borrow(), at, step).unwrap_or(at),
        }
        .min(shown.len() - 1);
        self.library.focused_card_index = Some(next);
        shown.get(next).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::{CardPlace, GridMove, move_from};

    const fn at(lane: u16, start: f32, end: f32) -> CardPlace {
        CardPlace { lane, start, end }
    }

    #[test]
    fn arrows_go_by_column_and_height() {
        // Column 0 holds 0 and 2, column 1 holds a tall 1, column 2 holds 3 and 4.
        let places = [
            at(0, 0.0, 100.0),
            at(1, 0.0, 300.0),
            at(0, 110.0, 200.0),
            at(2, 0.0, 120.0),
            at(2, 130.0, 260.0),
        ];
        assert_eq!(move_from(&places, 0, GridMove::Down), Some(2));
        assert_eq!(move_from(&places, 2, GridMove::Up), Some(0));
        assert_eq!(move_from(&places, 0, GridMove::Up), None);
        assert_eq!(move_from(&places, 2, GridMove::Right), Some(1));
        // The middle of the tall card is beside the lower card of the next column.
        assert_eq!(move_from(&places, 1, GridMove::Right), Some(4));
        assert_eq!(move_from(&places, 1, GridMove::Left), Some(2));
        assert_eq!(move_from(&places, 4, GridMove::Right), None);
        assert_eq!(move_from(&places, 4, GridMove::First), Some(0));
        assert_eq!(move_from(&places, 0, GridMove::Last), Some(4));
    }
}
