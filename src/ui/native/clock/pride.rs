use appcui::prelude::*;

// The clock face has its own dark dial so the six stripes keep their contrast
// even when the desktop palette has a light or brightly colored surface.
const DIAL: Color = Color::RGB(15, 14, 28);
const STRIPES: [Color; 6] = [
    Color::RGB(255, 68, 84), Color::RGB(255, 145, 40), Color::RGB(255, 223, 61),
    Color::RGB(42, 213, 113), Color::RGB(66, 144, 255), Color::RGB(188, 107, 255),
];

// Bits run clockwise from the top bar, with the middle bar last.
const SEGMENTS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

struct Glyph { width: u32, height: u32, stroke: u32 }
impl Glyph {
    // Measure vertically in half cells, so a pixel is roughly square.
    fn lit(&self, symbol: u8, x: u32, y: u32) -> bool {
        let mid = self.height / 2;
        if symbol == b':' {
            return [mid / 2, mid + mid / 2].iter().any(|&center| {
                (center - self.stroke / 2..center + self.stroke.div_ceil(2)).contains(&y)
            });
        }
        let bars = SEGMENTS[usize::from(symbol - b'0')];
        let right = self.width - 1 - x;
        let bottom = self.height - 1 - y;
        // Bevel the outside corners without cutting a thin stroke in half.
        if x.min(right) + y.min(bottom) < self.stroke / 2 { return false; }
        let left_bar = if y < mid { 0x20 } else { 0x10 };
        let right_bar = if y < mid { 0x02 } else { 0x04 };
        (bars & 0x01 != 0 && y < self.stroke) ||
        (bars & 0x40 != 0 && (mid - self.stroke / 2..mid + self.stroke.div_ceil(2)).contains(&y)) ||
        (bars & 0x08 != 0 && bottom < self.stroke) ||
        (bars & left_bar != 0 && x < self.stroke) ||
        (bars & right_bar != 0 && right < self.stroke)
    }
}

pub(super) fn paint(surface: &mut Surface, size: Size, time: &str, suffix: &str) -> bool {
    let suffix_rows = u32::from(!suffix.is_empty());
    let available = size.height.saturating_sub(suffix_rows);
    if available < 6 { return false; }
    let separators = time.matches(':').count() as u32;
    let digits = time.len() as u32 - separators;
    let max_width = (size.width / digits).min(available).min(96);
    for width in (3..=max_width).rev() {
        let stroke = (width + 2) / 4;
        let gap = (width / 7).max(1);
        let total = digits * width + separators * stroke + (time.len() as u32 - 1) * gap;
        if total > size.width { continue; }
        let rows = (width + width / 4).clamp(6, available);
        let glyph = Glyph { width, height: 2 * rows, stroke };
        let mut left = (size.width - total) / 2;
        let top = (size.height - rows - suffix_rows) / 2;
        surface.clear(Character::new(' ', DIAL, DIAL, CharFlags::None));
        for symbol in time.bytes() {
            let columns = if symbol == b':' { stroke } else { width };
            for row in 0..rows {
                let ink = STRIPES[(row * 6 / rows) as usize];
                for x in 0..columns {
                    let block = match (glyph.lit(symbol, x, row * 2), glyph.lit(symbol, x, row * 2 + 1)) {
                        (true, true) => '█', (true, false) => '▀', (false, true) => '▄', _ => continue,
                    };
                    surface.write_char((left + x) as i32, (top + row) as i32, Character::new(block, ink, DIAL, CharFlags::None));
                }
            }
            left += columns + gap;
        }
        if !suffix.is_empty() {
            let x = (size.width - suffix.len() as u32) / 2;
            surface.write_string(x as i32, (top + rows) as i32, suffix, CharAttribute::new(Color::White, DIAL, CharFlags::Bold), false);
        }
        return true;
    }
    false
}
