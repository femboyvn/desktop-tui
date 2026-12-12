use appcui::prelude::*;

// Each card holds a pair of three-cell digits, with a hinge at mid-height.
const BLOCKS: [[&str; 5]; 10] = [
    ["▄█▄", "█ █", "█ █", "█ █", "▀█▀"],
    [" █ ", "██ ", " █ ", " █ ", "███"],
    ["██▄", "  █", "▄█▀", "█  ", "███"],
    ["██▄", "  █", " ██", "  █", "██▀"],
    ["█ █", "█ █", "███", "  █", "  █"],
    ["███", "█  ", "██▄", "  █", "██▀"],
    ["▄██", "█  ", "██▄", "█ █", "▀█▀"],
    ["███", "  █", " ▄▀", " █ ", " █ "],
    ["▄█▄", "█ █", "▄█▄", "█ █", "▀█▀"],
    ["▄█▄", "█ █", "▀██", "  █", "██▀"],
];

pub(super) fn flip(surface: &mut Surface, size: Size, theme: &Theme, values: &[u32], suffix: &str) -> bool {
    let width = values.len() as u32 * 13 - 2;
    if size.width < width || size.height < 7 { return false; }
    let left = ((size.width - width) / 2) as i32;
    let y = ((size.height - 7) / 2) as i32;
    for (index, &value) in values.iter().enumerate() {
        let x = left + index as i32 * 13;
        surface.write_string(x, y, "╭─────────╮", theme.lines.normal, false);
        let tens = BLOCKS[value as usize / 10];
        let units = BLOCKS[value as usize % 10];
        for (row, (a, b)) in tens.into_iter().zip(units).enumerate() {
            let attr = if row < 2 { theme.button.regular.text.normal } else { theme.list_current_item.selected };
            let digits = format!(" {a} {b} ");
            let line = y + 1 + row as i32;
            let (left, right) = if row == 2 { ('├', '┤') } else { ('│', '│') };
            surface.write_char(x, line, Character::with_attributes(left, theme.lines.normal));
            surface.write_string(x + 1, line, &digits, attr, false);
            surface.write_char(x + 10, line, Character::with_attributes(right, theme.lines.normal));
        }
        surface.write_string(x, y + 6, "╰─────────╯", theme.lines.normal, false);
        if index == 0 && !suffix.is_empty() {
            surface.write_string(x + 3, y + 6, &format!(" {suffix} "), theme.text.normal, false);
        }
    }
    true
}

pub(super) fn binary(surface: &mut Surface, size: Size, theme: &Theme, values: &[u32], suffix: &str) -> bool {
    // One column per decimal digit. Weights on the left and the decimal
    // readout below let the user read the lights without memorizing the code.
    let width = 2 + values.len() as u32 * 8;
    if size.width < width || size.height < 7 { return false; }
    let left = ((size.width - width) / 2) as i32;
    let y = ((size.height - 7) / 2) as i32;
    for (row, weight) in ['8', '4', '2', '1'].into_iter().enumerate() {
        surface.write_char(left, y + 1 + row as i32, Character::with_attributes(weight, theme.text.inactive));
    }
    let headings = [if suffix.is_empty() { "HR" } else { suffix }, "MIN", "SEC"];
    for (index, &value) in values.iter().enumerate() {
        let x = left + 2 + index as i32 * 8;
        surface.write_string(x + 2, y, headings[index], theme.text.normal, false);
        for (column, digit) in [value / 10, value % 10].into_iter().enumerate() {
            let x = x + 1 + column as i32 * 4;
            for row in 0..4 {
                let (lamp, attr) = if digit & (8 >> row) != 0 { (" ● ", theme.list_current_item.selected) }
                    else { (" ○ ", theme.text.inactive) };
                surface.write_string(x - 1, y + 1 + row, lamp, attr, false);
            }
            surface.write_char(x, y + 6, Character::with_attributes((b'0' + digit as u8) as char, theme.text.normal));
        }
    }
    true
}

fn number(n: u32) -> String {
    const SMALL: [&str; 20] = [
        "ZERO", "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE",
        "TEN", "ELEVEN", "TWELVE", "THIRTEEN", "FOURTEEN", "FIFTEEN", "SIXTEEN", "SEVENTEEN", "EIGHTEEN", "NINETEEN",
    ];
    if n < 20 { return SMALL[n as usize].into(); }
    let tens = ["TWENTY", "THIRTY", "FORTY", "FIFTY"][(n / 10 - 2) as usize];
    if n.is_multiple_of(10) { tens.into() } else { format!("{tens}-{}", SMALL[(n % 10) as usize]) }
}

pub(super) fn words(surface: &mut Surface, size: Size, theme: &Theme, values: &[u32], suffix: &str) -> bool {
    let height = if values.len() == 3 { 7 } else { 4 };
    if size.width < 20 || size.height < height { return false; }
    let y = ((size.height - height) / 2) as i32;
    let mut center = |row, text: &str, attr| {
        let x = (size.width as i32 - text.len() as i32) / 2;
        surface.write_string(x, y + row, text, attr, false);
    };
    let hour = number(values[0]);
    let minute = match values[1] {
        0 if suffix.is_empty() => "HUNDRED".into(),
        0 => "O'CLOCK".into(),
        n @ 1..=9 => format!("OH {}", number(n)),
        n => number(n),
    };
    let mut bold = theme.button.regular.text.normal;
    bold.flags |= CharFlags::Bold;
    center(0, &format!("  {hour}  "), bold);
    center(2, &minute, theme.text.normal);
    center(3, suffix, theme.text.inactive);
    if let Some(&second) = values.get(2) {
        let unit = if second == 1 { "SECOND" } else { "SECONDS" };
        center(6, &format!("{} {unit}", number(second)), theme.text.inactive);
    }
    true
}
