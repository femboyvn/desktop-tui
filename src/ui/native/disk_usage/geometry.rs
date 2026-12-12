use appcui::prelude::*;
use std::ops::Range;

#[derive(Debug)]
pub(super) struct Tile {
    pub bounds: Rect,
    pub rows: Range<usize>,
    pub bytes: u64,
}

impl Tile {
    // A directory full of empty files still needs navigable cells.
    fn weight(&self) -> u64 { if self.bytes == 0 { self.rows.len() as u64 } else { self.bytes } }
}

/// Rows arrive in descending size order. Keep layout bounded independently of
/// directory size by representing the tiny remainder with one "Others" tile.
pub(super) fn squarify(bounds: Rect, count: usize, total: u64, size: impl Fn(usize) -> u64) -> Vec<Tile> {
    let cells = bounds.width() as usize * bounds.height() as usize;
    let limit = cells.min(512);
    let mut tiles = Vec::new();
    let mut remaining = total;
    for row in 0..count.min(limit) {
        if total > 0 && remaining == 0 { break; }
        let bytes = size(row);
        if row+1 == limit || (bytes as u128 * cells as u128) < 4 * total as u128 {
            tiles.push(Tile { bounds, rows: row..count, bytes: remaining });
            break;
        }
        tiles.push(Tile { bounds, rows: row..row+1, bytes });
        remaining -= bytes;
    }
    // The combined tail may be bigger than its neighbors.
    tiles.sort_by_key(|tile| std::cmp::Reverse(tile.weight()));
    let mut weight = if total > 0 { total } else { count as u64 };
    let (mut x, mut y) = (bounds.left(), bounds.top());
    let (mut width, mut height) = (bounds.width() as usize, bounds.height() as usize);
    let mut rest = &mut tiles[..];
    while !rest.is_empty() {
        // Terminal cells are about twice as tall as wide. Grow a strip along
        // the shorter physical side until its worst aspect ratio would worsen.
        let vertical = width >= 2 * height;
        let (span, cross) = if vertical { (width, height) } else { (height, width) };
        let short = width.min(2 * height) as f64;
        let scale = (width * height * 2) as f64 / weight as f64;
        let largest = rest[0].weight() as f64;
        let worst = |sum: u64, smallest: u64| {
            let square = (sum as f64 / short).powi(2) * scale;
            (largest / square).max(square / smallest as f64)
        };
        let mut n = 1;
        let mut sum = rest[0].weight();
        let mut score = worst(sum, sum);
        while n < rest.len().min(cross) {
            let next = rest[n].weight();
            let new_score = worst(sum + next, next);
            if new_score > score && rest.len() - n <= (span - 1) * cross { break; }
            sum += next;
            n += 1;
            score = new_score;
        }
        // Round cumulative boundaries, reserving at least one cell per tile.
        let (strip, tail) = rest.split_at_mut(n);
        let thickness = proportion(span, sum, weight).clamp(1, span - tail.len().div_ceil(cross));
        let mut start = 0;
        let mut used = 0;
        for (i, tile) in strip.iter_mut().enumerate() {
            used += tile.weight();
            let end = proportion(cross, used, sum).clamp(start + 1, cross - (n - i - 1));
            tile.bounds = if vertical {
                Rect::with_size(x, y+start as i32, thickness as u16, (end-start) as u16)
            } else {
                Rect::with_size(x+start as i32, y, (end-start) as u16, thickness as u16)
            };
            start = end;
        }
        if vertical { x += thickness as i32; width -= thickness; }
        else { y += thickness as i32; height -= thickness; }
        weight -= sum;
        rest = tail;
    }
    tiles
}

fn proportion(length: usize, part: u64, total: u64) -> usize {
    ((length as u128 * part as u128 + total as u128 / 2) / total as u128) as usize
}

pub(super) fn neighbor(tiles: &[Tile], row: usize, key: KeyCode) -> Option<usize> {
    let from = tiles.iter().find(|tile| tile.rows.contains(&row))?.bounds;
    tiles.iter().filter_map(|tile| {
        let to = tile.bounds;
        let (gap, overlap, offset) = match key {
            KeyCode::Left | KeyCode::Right => (
                if key == KeyCode::Left { from.left()-to.right() } else { to.left()-from.right() },
                from.bottom().min(to.bottom()) - from.top().max(to.top()),
                from.center_y().abs_diff(to.center_y()),
            ),
            KeyCode::Up | KeyCode::Down => (
                if key == KeyCode::Up { from.top()-to.bottom() } else { to.top()-from.bottom() },
                from.right().min(to.right()) - from.left().max(to.left()),
                from.center_x().abs_diff(to.center_x()),
            ),
            _ => return None,
        };
        (gap > 0).then_some((overlap < 0, gap, offset, tile.rows.start))
    }).min().map(|(_, _, _, row)| row)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(bounds: Rect, sizes: &[u64]) -> Vec<Tile> {
        squarify(bounds, sizes.len(), sizes.iter().sum(), |row| sizes[row])
    }

    #[test]
    fn areas_follow_sizes_and_placement_accounts_for_tall_cells() {
        let bounds = Rect::with_size(3, 5, 120, 36);
        let tiles = layout(bounds, &[60, 25, 10, 5]);
        assert_eq!(tiles.len(), 4);
        for tile in &tiles {
            let area = tile.bounds.width() * tile.bounds.height();
            assert!((area as f64 / 4320.0 - tile.bytes as f64 / 100.0).abs() < 0.02);
        }
        assert_eq!(tiles[0].bounds, Rect::with_size(3, 5, 72, 36));
        let tall = layout(Rect::with_size(0, 0, 16, 12), &[1, 1]);
        assert_eq!(tall[0].bounds, Rect::with_size(0, 0, 16, 6));
        assert_eq!(neighbor(&tall, 0, KeyCode::Down), Some(1));
        assert_eq!(neighbor(&tall, 1, KeyCode::Up), Some(0));
        assert_eq!(neighbor(&tall, 1, KeyCode::Right), None);
        assert_eq!(neighbor(&tiles, 0, KeyCode::Right), Some(1));
    }

    #[test]
    fn no_overlap_or_gaps_even_at_tiny_sizes_or_extreme_ratios() {
        for width in 1..=26 {
            for height in 1..=15 {
                let bounds = Rect::with_size(2, 3, width, height);
                for sizes in [&[100, 71, 52, 30, 9, 4, 2, 1][..], &[u64::MAX-4, 3, 1, 0], &[0; 25], &[1; 53]] {
                    let mut filled = std::collections::HashSet::new();
                    let tiles = layout(bounds, sizes);
                    for tile in &tiles {
                        let rect = tile.bounds;
                        assert!(bounds.contains_rect(rect));
                        for y in rect.top()..=rect.bottom() {
                            for x in rect.left()..=rect.right() { assert!(filled.insert((x, y))); }
                        }
                    }
                    assert_eq!(filled.len(), width as usize * height as usize);
                    assert_eq!(tiles.iter().map(|tile| tile.bytes).sum::<u64>(), sizes.iter().sum::<u64>());
                    assert!(tiles.iter().any(|tile| tile.rows.contains(&0)));
                }
            }
        }
    }

    #[test]
    fn tiny_tail_is_aggregated_without_iterating_a_million_rows_in_a_callback() {
        let bounds = Rect::with_size(0, 0, 80, 20);
        let tiles = squarify(bounds, 1_000_000, 2_000_000, |row| match row {
            0 => 1_000_001, 1 => 1, _ => panic!("scanned the tiny tail"),
        });
        assert_eq!(tiles.len(), 2);
        let group = tiles.iter().find(|tile| tile.rows.len() > 1).unwrap();
        assert_eq!(group.rows, 1..1_000_000);
        assert_eq!(group.bytes, 999_999);
        assert_eq!(neighbor(&tiles, 999_999, KeyCode::Left), Some(0));
        assert!(layout(bounds, &[]).is_empty());
    }
}
