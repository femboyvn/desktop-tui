use appcui::prelude::*;
use std::time::{Duration, Instant};

const STEP: Duration = Duration::from_millis(300);
const WIDTH: i32 = 7;
const HEIGHT: i32 = 3;
const CAT: &str = include_str!("../../../backgrounds/cat.asc");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase { Wander, Chase, Swat, Return, Boxed }

pub(super) struct DeskCat {
    area: Option<Rect>,
    position: Point,
    yarn: Point,
    phase: Phase,
    wander_right: bool,
    last_step: Instant,
}

fn box_position(area: Rect) -> Point {
    Point::new(area.right() - WIDTH + 1, area.bottom() - HEIGHT + 1)
}

fn fit_cat(point: Point, area: Rect) -> Point {
    let limit = box_position(area);
    Point::new(point.x.clamp(area.left(), limit.x), point.y.clamp(area.top(), limit.y))
}

fn outside_box(mut point: Point, area: Rect) -> Point {
    let corner = box_position(area);
    if point.x >= corner.x && point.y >= corner.y {
        if corner.y > area.top() { point.y = corner.y - 1; }
        else { point.x = corner.x - 1; }
    }
    point
}

impl DeskCat {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            area: None, position: Point::new(2, 3), yarn: Point::new(13, 5),
            phase: Phase::Wander, wander_right: true, last_step: now,
        }
    }

    pub(super) fn resize(&mut self, area: Rect) {
        // Leave room for the cat, box and ball side by side or stacked.
        let (width, height) = (area.width() as i32, area.height() as i32);
        let fits_with_spare_cell = |columns, rows| {
            width >= columns && height >= rows && (width > columns || height > rows)
        };
        self.area = (fits_with_spare_cell(2 * WIDTH, HEIGHT) || fits_with_spare_cell(WIDTH, 2 * HEIGHT)).then_some(area);
        if self.area.is_none() { return; }
        self.position = if self.phase == Phase::Boxed { box_position(area) } else { fit_cat(self.position, area) };
        self.yarn.x = self.yarn.x.clamp(area.left(), area.right());
        self.yarn.y = self.yarn.y.clamp(area.top(), area.bottom());
        if self.phase != Phase::Chase { self.yarn = outside_box(self.yarn, area); }
    }

    pub(super) fn toss(&mut self, target: Option<Point>, now: Instant) -> bool {
        let Some(area) = self.area else { return false; };
        let target = target.unwrap_or_else(|| {
            let x = if self.position.x + WIDTH / 2 <= area.center_x() { area.right() } else { area.left() };
            Point::new(x, area.center_y())
        });
        if !area.contains(target) { return false; }
        self.yarn = target;
        self.phase = Phase::Chase;
        self.last_step = now;
        true
    }

    fn walk_to(&mut self, target: Point, stride: i32) -> bool {
        self.position.x += (target.x - self.position.x).clamp(-stride, stride);
        self.position.y += (target.y - self.position.y).signum();
        self.position == target
    }

    pub(super) fn advance(&mut self, now: Instant) -> bool {
        let Some(area) = self.area else { return false; };
        if self.phase == Phase::Boxed || now.duration_since(self.last_step) < STEP { return false; }
        self.last_step = now;
        match self.phase {
            Phase::Wander => {
                let target = if self.wander_right { Point::new(area.right(), area.center_y()) }
                    else { Point::new(area.left(), area.top()) };
                if self.walk_to(fit_cat(target, area), 1) { self.wander_right = !self.wander_right; }
            }
            Phase::Chase => {
                // Approach from the side with room for the full sprite, including at an edge.
                let left_of_ball = self.yarn.x >= area.center_x();
                let x = if left_of_ball { self.yarn.x - WIDTH } else { self.yarn.x + 1 };
                let target = fit_cat(Point::new(x, self.yarn.y - HEIGHT + 1), area);
                if self.walk_to(target, 2) {
                    let kick = if left_of_ball { 3 } else { -3 };
                    let mut landing = Point::new(self.yarn.x + kick, self.yarn.y);
                    if !area.contains(landing) || outside_box(landing, area) != landing {
                        landing.x = (self.yarn.x - kick).clamp(area.left(), area.right());
                    }
                    self.yarn = outside_box(landing, area);
                    self.phase = Phase::Swat;
                }
            }
            Phase::Swat => self.phase = Phase::Return,
            Phase::Return => if self.walk_to(box_position(area), 2) { self.phase = Phase::Boxed; },
            Phase::Boxed => return false,
        }
        true
    }

    pub(super) fn paint(&self, surface: &mut Surface, theme: &Theme) {
        let Some(area) = self.area else { return; };
        let bg = theme.desktop.character.background;
        let ink = CharAttribute::with_color(theme.desktop.character.foreground, bg);
        let cardboard = CharAttribute::with_color(theme.text.inactive.foreground, bg);
        let corner = box_position(area);
        let lid = if self.phase == Phase::Boxed { r" /\ /\ " } else { " _____ " };
        for (row, line) in [lid, "|     |", "|_____|"].into_iter().enumerate() {
            let color = if row == 0 && self.phase == Phase::Boxed { ink } else { cardboard };
            surface.write_ascii(corner.x, corner.y + row as i32, line.as_bytes(), color, false);
        }
        if self.phase != Phase::Boxed {
            for (row, line) in CAT.lines().enumerate() {
                let line = if self.phase == Phase::Swat && row == 2 {
                    if self.yarn.x < self.position.x + WIDTH / 2 { "-( ^ <" } else { " > ^ )-" }
                } else { line };
                surface.write_ascii(self.position.x, self.position.y + row as i32, line.as_bytes(), ink, false);
            }
        }
        surface.write_ascii(self.yarn.x, self.yarn.y, b"@", theme.symbol.hovered, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toss_redirects_a_chase_swats_once_then_sleeps_until_woken() {
        let start = Instant::now();
        let area = Rect::new(0, 1, 79, 23);
        let mut cat = DeskCat::new(start);
        cat.resize(area);
        let initial = cat.position;
        assert!(!cat.advance(start + Duration::from_millis(299)));
        assert!(cat.advance(start + STEP));
        assert_ne!(cat.position, initial);

        let mut now = start + STEP;
        cat.toss(Some(Point::new(5, 22)), now);
        let target = Point::new(65, 3);
        assert!(cat.toss(Some(target), now));
        let before = cat.position;
        now += STEP * 20;
        assert!(cat.advance(now));
        assert!((cat.position.x - before.x).abs() <= 2);
        assert!(!cat.advance(now));
        assert_eq!(cat.yarn, target);
        let mut swats = 0;
        let mut ball_moves = 0;
        for _ in 0..120 {
            let previous = cat.yarn;
            now += STEP;
            if !cat.advance(now) { break; }
            swats += usize::from(cat.phase == Phase::Swat);
            ball_moves += usize::from(cat.yarn != previous);
        }
        assert_eq!((swats, ball_moves), (1, 1));
        assert_eq!(cat.phase, Phase::Boxed);
        assert_eq!(cat.position, box_position(area));
        assert!(!cat.advance(now + STEP));
        assert!(cat.toss(None, now + STEP));
        assert_eq!(cat.phase, Phase::Chase);
        assert_eq!(cat.yarn.x, area.left());
    }

    #[test]
    fn swatting_yarn_at_the_box_leaves_both_ears_and_ball_visible() {
        let start = Instant::now();
        let mut cat = DeskCat::new(start);
        cat.resize(Rect::new(0, 1, 79, 23));
        cat.toss(Some(Point::new(77,21)), start);
        for tick in 1..100 { cat.advance(start + STEP * tick); }
        assert_eq!(cat.phase, Phase::Boxed);
        for area in [Rect::new(0,1,79,23), Rect::new(0,1,46,17), Rect::new(0,1,6,10)] {
            cat.resize(area);
            let corner = box_position(area);
            let mut surface = Surface::new(80,24);
            cat.paint(&mut surface, &Theme::new(appcui::system::Themes::Light));
            let lid: String = (0..WIDTH).map(|x| surface.char(corner.x+x, corner.y).unwrap().code).collect();
            assert_eq!(lid, r" /\ /\ ");
            assert_eq!(surface.char(cat.yarn.x,cat.yarn.y).unwrap().code, '@');
        }
    }

    #[test]
    fn tiny_desktops_pause_the_chase_and_resize_keeps_every_sprite_inside() {
        let start = Instant::now();
        let mut cat = DeskCat::new(start);
        cat.resize(Rect::new(0, 1, 79, 23));
        cat.toss(Some(Point::new(79, 23)), start);
        cat.advance(start + STEP);
        let previous = (cat.position, cat.yarn, cat.phase);
        cat.resize(Rect::new(0, 1, 4, 2));
        assert!(!cat.advance(start + STEP * 2));
        assert!(!cat.toss(None, start + STEP * 2));
        assert_eq!((cat.position, cat.yarn, cat.phase), previous);
        let area = Rect::new(0, 1, 18, 5);
        cat.resize(area);
        for tick in 3..35 {
            assert!(area.contains(cat.position));
            assert!(area.contains(Point::new(cat.position.x + 6, cat.position.y + 2)));
            assert!(area.contains(cat.yarn));
            cat.advance(start + STEP * tick);
        }
        assert_eq!(cat.phase, Phase::Boxed);
        cat.resize(Rect::new(0, 1, 99, 30));
        assert_eq!(cat.position, Point::new(93, 28));
    }

    #[test]
    fn sprites_fit_beside_or_above_each_other_with_a_spare_cell_for_yarn() {
        let start = Instant::now();
        let mut cat = DeskCat::new(start);
        for (width, height, fits) in [(14,3,false), (7,6,false), (14,4,true), (8,6,true)] {
            cat.resize(Rect::with_size(0,1,width,height));
            assert_eq!(cat.toss(None, start), fits, "{width}x{height}");
        }
    }
}
