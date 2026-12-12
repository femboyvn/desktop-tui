use appcui::prelude::*;

pub(super) const CANVAS: Color = Color::RGB(29, 30, 33);
const SEPARATOR: Color = Color::RGB(18, 19, 21);
const LIGHT: Color = Color::RGB(248, 250, 252);
const DARK: Color = Color::RGB(24, 28, 32);
type Rgb = [u8; 3];

fn mix(a: Rgb, b: Rgb, factor: f64) -> Rgb {
    std::array::from_fn(|i| (a[i] as f64 + (b[i] as f64 - a[i] as f64) * factor).round() as u8)
}
fn color([r, g, b]: Rgb) -> Color { Color::RGB(r, g, b) }

// Interpolate the sampled Graphite body and title colors together. The title
// samples are approximately 21% closer to the dark separator.
fn gradient(t: f64) -> (Rgb, Rgb) {
    const GREEN: (Rgb, Rgb) = ([76,150,96], [64,122,80]);
    const GOLD: (Rgb, Rgb) = ([185,154,73], [150,125,62]);
    const AMBER: (Rgb, Rgb) = ([186,144,73], [150,117,61]);
    const RED: (Rgb, Rgb) = ([190,83,74], [154,69,62]);
    let (a, b, factor) = if t <= 0.5 { (GREEN, GOLD, t * 2.0) }
        else if t <= 0.57 { (GOLD, AMBER, (t - 0.5) / 0.07) }
        else { (AMBER, RED, (t - 0.57) / 0.43) };
    (mix(a.0, b.0, factor), mix(a.1, b.1, factor))
}

pub(super) fn swatch(t: f64) -> Color { color(gradient(t).0) }

pub(super) fn size_text(bytes: u64) -> String {
    if bytes < 1024 { return format!("{bytes} B"); }
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if value < 1024.0 { break; }
        value /= 1024.0;
        unit = next;
    }
    format!("{value:.2} {unit}")
}

pub(super) fn entries_text(entries: usize) -> String {
    if entries == 1 { return "1 entry".into(); }
    let mut count = entries.to_string();
    for i in (1..count.len()).rev().skip(2).step_by(3) { count.insert(i, ','); }
    format!("{count} entries")
}

// Labels alone use lossy text. Keep control bytes out of the terminal and
// never split a wide or multi-codepoint grapheme across a tile boundary.
pub(super) fn write(surface: &mut Surface, x: i32, y: i32, width: i32, text: &str, attr: CharAttribute) {
    if width <= 0 { return; }
    if text.is_ascii() && !text.bytes().any(|b| b.is_ascii_control()) {
        surface.write_ascii(x, y, &text.as_bytes()[..text.len().min(width as usize)], attr, false);
        return;
    }
    let text = text.replace(char::is_control, "�");
    let line = tattoy_wezterm_term::Line::from_text(&text, &tattoy_wezterm_term::CellAttributes::default(), 0, None);
    let mut offset = 0;
    for cell in line.visible_cells() {
        if offset + cell.width() > width as usize { break; }
        surface.write_grapheme(x+offset as i32, y, cell.str(), cell.width(), attr);
        offset += cell.width();
    }
}

pub(super) struct Label<'a> {
    pub name: &'a str,
    pub entries: Option<usize>,
    pub bytes: u64,
    pub selected: bool,
}

pub(super) fn paint(surface: &mut Surface, bounds: Rect, label: Label<'_>, largest: Option<u64>) {
    let (mut body, title) = match largest {
        Some(max) => gradient((label.bytes.min(max) as f64 / max.max(1) as f64).sqrt()),
        None => ([74,79,88], [62,66,73]),
    };
    let folder = label.entries.is_some();
    if !folder { body = mix(body, [29,30,33], 0.16); }
    let [r, g, b] = body.map(u32::from);
    let text = if 299*r + 587*g + 114*b >= 150_000 { DARK } else { LIGHT };
    let attr = CharAttribute::with_color(text, color(body));
    let outline = CharAttribute::with_color(if label.selected { LIGHT } else { SEPARATOR }, attr.background);
    surface.fill_rect(bounds, Character::with_attributes(' ', attr));
    let (w, h) = (bounds.width(), bounds.height());
    if w < 4 || h < 3 {
        surface.fill_vertical_line(bounds.left(), bounds.top(), bounds.bottom(), Character::with_attributes('▏', outline));
        if w > 3 { write(surface, bounds.left()+1, bounds.top(), w as i32-1, label.name, attr); }
        return;
    }
    let line = if label.selected { LineType::SingleThick } else { LineType::Single };
    surface.draw_rect(bounds, line, outline);
    let mut inset = 1;
    if !folder && w >= 10 && h >= 6 {
        let inner = Rect::new(bounds.left()+1, bounds.top()+1, bounds.right()-1, bounds.bottom()-1);
        surface.draw_rect(inner, LineType::Single, CharAttribute::with_color(color(mix(body, [248,250,252], 0.45)), attr.background));
        inset = 2;
    }
    let left = bounds.left() + inset;
    let right = bounds.right() - inset;
    let top = bounds.top() + inset;
    let bottom = bounds.bottom() - inset;
    let x = left + i32::from(right - left >= 6);
    let width = right - x + 1;
    let heading = CharAttribute::new(text, if folder { color(title) } else { attr.background }, CharFlags::Bold);
    if folder { surface.fill_horizontal_line(left, top, right, Character::with_attributes(' ', heading)); }
    let icon = if folder && width >= 5 { "▣ " } else { "" };
    write(surface, x, top, width, &format!("{icon}{}", label.name), heading);
    if let Some(entries) = label.entries && top+1 < bottom {
        let count = entries_text(entries);
        if count.len() <= width as usize { write(surface, x, top+1, width, &count, attr); }
    }
    if bottom > top {
        let size = size_text(label.bytes);
        if size.len() <= width as usize { write(surface, x, bottom, width, &size, attr); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(bytes: u64, selected: bool) -> Label<'static> {
        Label { name: ".cache", entries: Some(49_958), bytes, selected }
    }

    #[test]
    fn graphite_folder_cells_match_the_reference_at_gradient_stops_and_while_scanning() {
        use Color::RGB;
        for (bytes, largest, body, title, text) in [
            (0, Some(10_000), RGB(76,150,96), RGB(64,122,80), RGB(248,250,252)),
            (2500, Some(10_000), RGB(185,154,73), RGB(150,125,62), RGB(24,28,32)),
            (3249, Some(10_000), RGB(186,144,73), RGB(150,117,61), RGB(248,250,252)),
            (10_000, Some(10_000), RGB(190,83,74), RGB(154,69,62), RGB(248,250,252)),
            (0, None, RGB(74,79,88), RGB(62,66,73), RGB(248,250,252)),
        ] {
            let mut surface = Surface::new(32, 9);
            paint(&mut surface, Rect::with_size(0, 0, 32, 9), folder(bytes, false), largest);
            assert_eq!(surface.char(5, 4).unwrap().background, body);
            for x in 1..31 { assert_eq!(surface.char(x, 1).unwrap().background, title); }
            let name = surface.char(4, 1).unwrap();
            assert_eq!(name.code, '.');
            assert!(name.flags.contains(CharFlags::Bold));
            assert_eq!(name.foreground, text);
            assert_eq!(surface.char(2, 2).unwrap().foreground, text);
            assert_eq!(surface.char(0, 4).unwrap().foreground, RGB(18,19,21));
        }
    }

    #[test]
    fn selection_preserves_folder_colors_and_positions_counts_and_size() {
        let mut surface = Surface::new(32, 9);
        let bytes = 12 * 1024_u64.pow(3);
        let rect = Rect::with_size(0, 0, 32, 9);
        paint(&mut surface, rect, folder(bytes, true), Some(bytes));
        let row = |y| (0..32).map(|x| surface.char(x, y).unwrap().code).collect::<String>();
        assert!(row(1).contains("▣ .cache"));
        assert!(row(2).contains("49,958 entries"));
        assert!(row(7).contains("12.00 GiB"));
        assert_eq!(surface.char(0, 0).unwrap().foreground, Color::RGB(248,250,252));
        assert_eq!(surface.char(1, 1).unwrap().background, Color::RGB(154,69,62));
        assert_eq!(surface.char(1, 2).unwrap().background, Color::RGB(190,83,74));
    }

    #[test]
    fn file_is_muted_with_an_inset_outline_and_tiny_tiles_stay_in_bounds() {
        let mut surface = Surface::new(30, 10);
        let rect = Rect::with_size(1, 1, 20, 8);
        paint(&mut surface, rect, Label { entries: None, ..folder(1, false) }, Some(1));
        assert_eq!(surface.char(2, 2).unwrap().code, '┌');
        assert_ne!(surface.char(5, 5).unwrap().background, Color::RGB(190,83,74));
        assert_eq!(surface.char(5, 5).unwrap().background, surface.char(5, 3).unwrap().background);
        for w in 1..=6 {
            for h in 1..=5 {
                let guard = Character::new('x', Color::Black, Color::White, CharFlags::None);
                surface.clear(guard);
                let rect = Rect::with_size(3, 2, w, h);
                paint(&mut surface, rect, folder(0, true), Some(0));
                for y in 0..10 {
                    for x in 0..30 {
                        assert_eq!(*surface.char(x, y).unwrap() != guard, rect.contains(Point::new(x, y)));
                    }
                }
            }
        }
    }
}
