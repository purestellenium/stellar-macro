//! Where each part of the fishing UI sits for a given Roblox client size.
//!
//! Stored sizes use the measured boxes as they are. Other sizes follow
//! these rules: the minigame is placed by client width (lerped across the
//! stored 16:9 sizes, bottom anchored at 0.797 of the height), and the catch
//! window is centred and scales by its own width formula.

use super::boxes::{Box4, Part, SIZES, TRIP_SIZES, Ui};

/// (left, top, right, bottom), relative to the client area.
pub type Rect = (i32, i32, i32, i32);

fn exact(cw: i32, ch: i32) -> Option<usize> {
    SIZES.iter().position(|&(w, h, _)| w == cw && h == ch)
}

/// The stored size closest in shape, then height.
fn nearest(cw: i32, ch: i32) -> usize {
    let want = cw as f64 / ch as f64;
    (0..SIZES.len())
        .min_by_key(|&i| {
            let (w, h, _) = SIZES[i];
            (((w as f64 / h as f64 - want).abs() * 100.0).round() as i64, (h - ch).abs())
        })
        .unwrap_or(0)
}

fn lerp(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    // the stored sizes either side, else the end pair
    let i = xs.partition_point(|&v| v < x).clamp(1, xs.len() - 1);
    ys[i - 1] + (ys[i] - ys[i - 1]) * (x - xs[i - 1]) / (xs[i] - xs[i - 1])
}

/// Minigame box at an unstored size: placed by width.
fn bar_box(part: Part, ow: f64, oh: f64) -> [f64; 4] {
    let mut rows: Vec<(f64, f64, Box4)> = SIZES
        .iter()
        .filter(|(w, h, _)| (*w as f64 / *h as f64 - 16.0 / 9.0).abs() < 0.01)
        .map(|(w, h, b)| (*w as f64, *h as f64, b[part.index()]))
        .collect();
    rows.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let ws: Vec<f64> = rows.iter().map(|r| r.0).collect();
    let col = |f: &dyn Fn(&(f64, f64, Box4)) -> f64| -> Vec<f64> { rows.iter().map(f).collect() };
    let bw = lerp(&ws, &col(&|r| r.2[2] as f64), ow);
    let bh = lerp(&ws, &col(&|r| r.2[3] as f64), ow);
    let cx = ow / 2.0 + lerp(&ws, &col(&|r| r.2[0] as f64 + r.2[2] as f64 / 2.0 - r.0 / 2.0), ow);
    let cy = 0.797 * oh - lerp(&ws, &col(&|r| 0.797 * r.1 - r.2[1] as f64 - r.2[3] as f64 / 2.0), ow);
    [cx - bw / 2.0, cy - bh / 2.0, bw, bh]
}

/// Catch window box at an unstored size: centred, scaled by its width formula.
fn result_box(part: Part, ow: f64, oh: f64, size: usize) -> [f64; 4] {
    let width = |w: f64, h: f64| (0.185 * w + 250.0).min(0.8 * (0.185 * h + 250.0));
    let (sw, sh, boxes) = SIZES[size];
    let [l, t, bw, bh] = boxes[part.index()].map(|v| v as f64);
    let k = width(ow, oh) / width(sw as f64, sh as f64);
    [ow / 2.0 + (l - sw as f64 / 2.0) * k, oh / 2.0 + (t - sh as f64 / 2.0) * k, bw * k, bh * k]
}

/// A part's box in client pixels.
pub fn part_box(part: Part, cw: i32, ch: i32) -> Rect {
    let [l, t, w, h] = match exact(cw, ch) {
        Some(i) => SIZES[i].2[part.index()].map(|v| v as f64),
        None if part.in_result() => result_box(part, cw as f64, ch as f64, nearest(cw, ch)),
        None => bar_box(part, cw as f64, ch as f64),
    };
    (l.round() as i32, t.round() as i32, (l + w).round() as i32, (t + h).round() as i32)
}

/// A shop-trip button's box in client pixels: as measured at a stored size, else the
/// nearest stored shape scaled to fit.
pub fn ui_box(ui: Ui, cw: i32, ch: i32) -> Rect {
    let want = cw as f64 / ch as f64;
    let (sw, sh, boxes) = TRIP_SIZES
        .iter()
        .min_by_key(|(w, h, _)| {
            (((*w as f64 / *h as f64 - want).abs() * 100.0).round() as i64, (h - ch).abs())
        })
        .copied()
        .unwrap_or(TRIP_SIZES[0]);
    let (kx, ky) = (cw as f64 / sw as f64, ch as f64 / sh as f64);
    let [l, t, w, h] = boxes[ui.index()].map(|v| v as f64);
    ((l * kx).round() as i32, (t * ky).round() as i32, ((l + w) * kx).round() as i32, ((t + h) * ky).round() as i32)
}

/// Under Windows display scaling Roblox lays its interface out for the client size divided
/// by the scale, then draws it that much bigger (at 125%, a 1920x1080 window gets the
/// 1536x864 layout, 1.25 times as big). So: look the box up at the smaller size, scale it up.
fn at_scale(cw: i32, ch: i32, scale: f64, lookup: impl Fn(i32, i32) -> Rect) -> Rect {
    if (scale - 1.0).abs() < 0.01 {
        return lookup(cw, ch);
    }
    let (l, t, r, b) = lookup((cw as f64 / scale).round() as i32, (ch as f64 / scale).round() as i32);
    let up = |v: i32| (v as f64 * scale).round() as i32;
    (up(l), up(t), up(r), up(b))
}

/// `part_box` for a window at this Windows display scale.
pub fn part_box_scaled(part: Part, cw: i32, ch: i32, scale: f64) -> Rect {
    at_scale(cw, ch, scale, |w, h| part_box(part, w, h))
}

/// `ui_box` for a window at this Windows display scale.
pub fn ui_box_scaled(ui: Ui, cw: i32, ch: i32, scale: f64) -> Rect {
    at_scale(cw, ch, scale, |w, h| ui_box(ui, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_size_is_used_as_is() {
        assert_eq!(part_box(Part::Bar, 1920, 1080), (759, 762, 759 + 405, 762 + 21));
        assert_eq!(part_box(Part::ResultClose, 2560, 1440), (1424, 462, 1424 + 63, 462 + 63));
    }

    #[test]
    fn width_rule_reproduces_stored_16_9_sizes() {
        for &(w, h, boxes) in SIZES.iter().filter(|(w, h, _)| (*w as f64 / *h as f64 - 16.0 / 9.0).abs() < 0.01) {
            for part in [Part::Bar, Part::FishButton, Part::Icon] {
                let [l, t, bw, bh] = bar_box(part, w as f64, h as f64);
                let b = boxes[part.index()];
                for (got, want) in [(l, b[0]), (t, b[1]), (bw, b[2]), (bh, b[3])] {
                    assert!((got - want as f64).abs() <= 2.0, "{w}x{h} {part:?}: {got} vs {want}");
                }
            }
        }
    }

    #[test]
    fn unstored_size_lands_between_neighbours() {
        let (l, t, r, b) = part_box(Part::Bar, 1700, 956);
        let small = part_box(Part::Bar, 1600, 900);
        let big = part_box(Part::Bar, 1920, 1080);
        assert!(r - l > small.2 - small.0 && r - l < big.2 - big.0);
        assert!(t > small.1 && t < big.1 && b > t);
        // centred
        assert!(((l + r) / 2 - 850).abs() <= 3);
    }

    #[test]
    fn trip_buttons_scale_from_the_nearest_size() {
        assert_eq!(ui_box(Ui::SellAll, 1920, 1080), (599, 785, 599 + 139, 785 + 41));
        let (l, t, r, b) = ui_box(Ui::SellAll, 3840, 2160); // stored too
        assert!(r > l && b > t);
        let (l2, t2, ..) = ui_box(Ui::SellAll, 1940, 1091); // not stored: ~1920x1080 scaled
        assert!((l2 - 605).abs() <= 3 && (t2 - 793).abs() <= 3, "{l2},{t2}");
    }

    #[test]
    fn result_window_stays_centred() {
        let (l, _, r, _) = part_box(Part::ResultHeader, 1700, 956);
        assert!(((l + r) / 2 - 850).abs() <= 4);
    }

    #[test]
    fn display_scaling_uses_the_smaller_layout_drawn_bigger() {
        // measured from a 1920x1080 screenshot at 125%: the reel bar and the catch bar
        let near = |a: Rect, b: Rect| (a.0 - b.0).abs() <= 2 && (a.1 - b.1).abs() <= 2 && (a.2 - b.2).abs() <= 2 && (a.3 - b.3).abs() <= 2;
        assert!(near(part_box_scaled(Part::Bar, 1920, 1080, 1.25), (733, 750, 1186, 774)));
        assert!(near(part_box_scaled(Part::CatchBar, 1920, 1080, 1.25), (758, 798, 1161, 813)));
        // 100%: unchanged
        assert_eq!(part_box_scaled(Part::Bar, 1920, 1080, 1.0), part_box(Part::Bar, 1920, 1080));
    }
}
