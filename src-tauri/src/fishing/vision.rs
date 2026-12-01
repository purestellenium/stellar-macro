//! Pixel tests on screenshots of the fishing UI. Pure functions, no I/O.

use super::screen::Img;

pub type Rgb = [i32; 3];

pub fn rgb(p: [u8; 3]) -> Rgb {
    [p[0] as i32, p[1] as i32, p[2] as i32]
}

/// Zone colour within this of the sampled colour counts as the zone (it drifts ~15; the fill is ~100 off).
pub const RUN_TOL: i32 = 20;
/// Pixels just left of the zone that tell fill from empty bar.
pub const NEXT_PX: usize = 6;
/// Fill is >= ~166 at its brightest channel, the empty bar <= ~102.
pub const FILL_MIN: f64 = 130.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Blue,
    Red,
    /// White or any bright colour.
    Text,
    Dark,
    White,
}

/// Share of pixels in the image that look like `kind`.
pub fn share(img: &Img, kind: Kind) -> f64 {
    if img.px.is_empty() {
        return 0.0;
    }
    let hits = img
        .px
        .iter()
        .filter(|p| {
            let [r, g, b] = rgb(**p);
            let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
            match kind {
                Kind::Blue => b >= 140 && b > r + 30 && b > g + 30,
                Kind::Red => r >= 140 && r > g + 50 && r > b + 20,
                Kind::Text => lo >= 225 || (hi >= 180 && hi - lo >= 90),
                Kind::Dark => hi <= 120,
                Kind::White => lo >= 225,
            }
        })
        .count();
    hits as f64 / img.px.len() as f64
}

/// White bite flash, dark backdrop, or the grey fade-in: not a real bar colour.
pub fn bad_colour(c: Rgb) -> bool {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    lo >= 245 || hi < 100 || hi - lo < 30
}

/// 3x3 majority vote with edge padding: speckles go, straight edges stay.
pub fn majority(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let at = |x: isize, y: isize| {
        let x = x.clamp(0, w as isize - 1) as usize;
        let y = y.clamp(0, h as isize - 1) as usize;
        mask[y * w + x] as u8
    };
    let mut out = vec![false; w * h];
    for y in 0..h as isize {
        for x in 0..w as isize {
            let mut n = 0;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    n += at(x + dx, y + dy);
                }
            }
            out[y as usize * w + x as usize] = n >= 5;
        }
    }
    out
}

/// (width, left x) of the longest run of the zone colour on any row, or None if it's not there.
pub fn run_span(img: &Img, colour: Rgb) -> Option<(usize, usize)> {
    let mask: Vec<bool> = img
        .px
        .iter()
        .map(|p| {
            let c = rgb(*p);
            (0..3).all(|i| (c[i] - colour[i]).abs() <= RUN_TOL)
        })
        .collect();
    let run = majority(&mask, img.w, img.h);
    if run.iter().filter(|&&b| b).count() < 6 {
        return None;
    }
    let mut best = (0, 0);
    for y in 0..img.h {
        let mut x = 0;
        while x < img.w {
            if run[y * img.w + x] {
                let start = x;
                while x < img.w && run[y * img.w + x] {
                    x += 1;
                }
                best = best.max((x - start, start));
            } else {
                x += 1;
            }
        }
    }
    Some(best)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Fill,
    Empty,
}

/// Columns just left of the zone.
fn side_cols(img: &Img, x: usize) -> impl Iterator<Item = Rgb> + '_ {
    (0..img.h).flat_map(move |y| (x - NEXT_PX - 2..x - 2).map(move |c| rgb(img.at(c, y))))
}

/// Just left of a run: the fill (bright) or the empty bar (dark)? None at the bar's left end.
pub fn left_of(img: &Img, x: usize) -> Option<Side> {
    if x < NEXT_PX + 2 {
        return None;
    }
    let (sum, n) = side_cols(img, x).fold((0.0, 0usize), |(s, n), c| (s + c[0].max(c[1]).max(c[2]) as f64, n + 1));
    Some(if n > 0 && sum / n as f64 >= FILL_MIN { Side::Fill } else { Side::Empty })
}

/// Median colour of the columns left of the zone (the fill once it's under the zone).
pub fn left_median(img: &Img, x: usize) -> Option<Rgb> {
    if x < NEXT_PX + 2 {
        return None;
    }
    let px: Vec<Rgb> = side_cols(img, x).collect();
    if px.is_empty() {
        return None;
    }
    let mut out = [0; 3];
    for (i, o) in out.iter_mut().enumerate() {
        let mut ch: Vec<i32> = px.iter().map(|p| p[i]).collect();
        ch.sort_unstable();
        let n = ch.len();
        *o = if n % 2 == 1 { ch[n / 2] } else { (ch[n / 2 - 1] + ch[n / 2]) / 2 };
    }
    Some(out)
}

/// The zone colour in a block: the most common colour (in steps of 12), ignoring text, backdrop and grey.
pub fn sample_colour(img: &Img) -> Option<Rgb> {
    let px: Vec<Rgb> = img
        .px
        .iter()
        .map(|p| rgb(*p))
        .filter(|c| {
            let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
            lo < 200 && hi >= 100 && hi - lo >= 30
        })
        .collect();
    if px.len() < 20 {
        return None;
    }
    let mut counts: std::collections::BTreeMap<[i32; 3], (usize, [i64; 3])> = Default::default();
    for c in &px {
        let e = counts.entry([c[0] / 12, c[1] / 12, c[2] / 12]).or_insert((0, [0; 3]));
        e.0 += 1;
        for i in 0..3 {
            e.1[i] += c[i] as i64;
        }
    }
    // most common bucket; ties go to the lowest bucket, like numpy's unique + argmax
    let (_, (n, sum)) = counts.iter().fold(None::<(&[i32; 3], &(usize, [i64; 3]))>, |best, (k, v)| match best {
        Some((_, bv)) if bv.0 >= v.0 => best,
        _ => Some((k, v)),
    })?;
    Some([(sum[0] / *n as i64) as i32, (sum[1] / *n as i64) as i32, (sum[2] / *n as i64) as i32])
}

/// Rows where at least `frac` of pixels have their darkest channel >= `min`.
pub fn light_rows(img: &Img, min: u8, frac: f64) -> Vec<usize> {
    (0..img.h)
        .filter(|&y| {
            let lit = (0..img.w).filter(|&x| img.at(x, y).iter().min().copied().unwrap_or(0) >= min).count();
            lit as f64 >= frac * img.w as f64
        })
        .collect()
}

/// Catch bar showing in this crop (a long light outline line)? With `new`, it must also be darker inside.
pub fn catch_bar(img: &Img, new: bool) -> bool {
    let on = light_rows(img, 120, 0.9);
    let (Some(&first), Some(&last)) = (on.first(), on.last()) else { return false };
    if !new {
        return true;
    }
    let means: Vec<f64> = (first..=last)
        .map(|y| (0..img.w).map(|x| *img.at(x, y).iter().min().unwrap() as f64).sum::<f64>() / img.w as f64)
        .collect();
    let (lo, hi) = means.iter().fold((f64::MAX, f64::MIN), |(lo, hi), &m| (lo.min(m), hi.max(m)));
    lo < hi - 40.0
}

/// The light-on-dark top edge of the centred ("bugged") prompt window, in a 12-row crop.
pub fn centred_edge(img: &Img) -> bool {
    if img.h != 12 || img.w == 0 {
        return false;
    }
    let light: Vec<f64> = (0..12)
        .map(|y| {
            (0..img.w).filter(|&x| img.at(x, y).iter().min().copied().unwrap_or(0) >= 120).count() as f64 / img.w as f64
        })
        .collect();
    light[..7].iter().cloned().fold(0.0, f64::max) >= 0.9 && light[7..].iter().cloned().fold(0.0, f64::max) <= 0.3
}

/// Cells the matching pixels are grouped in, and how many cells apart still count as the
/// same patch (the gaps between letters and brackets).
const PATCH_CELL: usize = 6;
const PATCH_GAP: usize = 2;
/// Fewer matching pixels than this in the biggest patch: no choice there.
const CHOICE_MIN: usize = 30;

/// Where a dialogue choice of that colour is (green = a reply, red = Leave), as the centre
/// of the biggest patch of that colour in the crop, or None. Only the biggest patch, so
/// scenery showing through the gaps (a red portal, sunlit grass) can't drag the click off
/// the button.
pub fn choice(img: &Img, green: bool) -> Option<(usize, usize)> {
    if img.w == 0 || img.h == 0 {
        return None;
    }
    let (cw, ch) = (img.w.div_ceil(PATCH_CELL), img.h.div_ceil(PATCH_CELL));
    // per cell: matching pixels, and the sums of their x and y
    let mut cells = vec![(0usize, 0usize, 0usize); cw * ch];
    for y in 0..img.h {
        for x in 0..img.w {
            let [r, g, b] = rgb(img.at(x, y));
            let (main, a, c) = if green { (g, r, b) } else { (r, g, b) };
            if main >= 120 && main > a + 40 && main > c + 40 {
                let cell = &mut cells[(y / PATCH_CELL) * cw + x / PATCH_CELL];
                cell.0 += 1;
                cell.1 += x;
                cell.2 += y;
            }
        }
    }
    // join cells within PATCH_GAP of each other into patches; keep the one with most pixels
    let mut seen = vec![false; cw * ch];
    let mut best = (0usize, 0usize, 0usize);
    for start in 0..cells.len() {
        if seen[start] || cells[start].0 == 0 {
            continue;
        }
        seen[start] = true;
        let (mut patch, mut todo) = ((0usize, 0usize, 0usize), vec![start]);
        while let Some(i) = todo.pop() {
            let (n, sx, sy) = cells[i];
            patch = (patch.0 + n, patch.1 + sx, patch.2 + sy);
            let (cx, cy) = (i % cw, i / cw);
            for ny in cy.saturating_sub(PATCH_GAP)..(cy + PATCH_GAP + 1).min(ch) {
                for nx in cx.saturating_sub(PATCH_GAP)..(cx + PATCH_GAP + 1).min(cw) {
                    let j = ny * cw + nx;
                    if !seen[j] && cells[j].0 > 0 {
                        seen[j] = true;
                        todo.push(j);
                    }
                }
            }
        }
        if patch.0 > best.0 {
            best = patch;
        }
    }
    let (n, sx, sy) = best;
    (n >= CHOICE_MIN).then(|| (sx / n, sy / n))
}

/// Is Collection open? Looks for the thin bright lines around its list buttons, in the
/// lower part of the list.
pub fn collection_open(img: &Img) -> bool {
    if img.h < 6 || img.w == 0 {
        return false;
    }
    let v = |x: usize, y: usize| *img.at(x, y).iter().min().unwrap() as i32;
    let rows = (2..img.h - 2)
        .filter(|&y| {
            let on = (0..img.w).filter(|&x| v(x, y) >= v(x, y - 2) + 30 && v(x, y) >= v(x, y + 2) + 30).count();
            on as f64 / img.w as f64 >= 0.8
        })
        .count();
    rows >= 3
}

/// The daily rewards window, judged from its Claim button:
/// Some(true) = Claim is lit (green), Some(false) = already claimed (dim green), None = no window.
pub fn daily(img: &Img) -> Option<bool> {
    let n = img.px.len();
    if n == 0 {
        return None;
    }
    // the window darkens what's behind it; without that, it isn't up
    let dark = img.px.iter().filter(|p| *p.iter().max().unwrap() < 45).count();
    if dark * 2 < n {
        return None;
    }
    let greenish = |p: &[u8; 3]| {
        let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
        g - r > 40 && g - b > 30 && b >= r - 5 // grass has less blue than red
    };
    let share = |f: &dyn Fn(&[u8; 3]) -> bool| img.px.iter().filter(|p| f(p)).count() * 100 > n * 3;
    if share(&|p| greenish(p) && p[1] > 200) {
        return Some(true);
    }
    if share(&|p| greenish(p) && p[1] > 90 && p[1] < 160) {
        return Some(false);
    }
    None
}

/// Do two same-sized crops (say, two inventory slots) look clearly different? Average
/// colour difference per pixel, over the size both share.
pub fn differ(a: &Img, b: &Img) -> bool {
    let (w, h) = (a.w.min(b.w), a.h.min(b.h));
    if w == 0 || h == 0 {
        return false;
    }
    let mut total = 0u64;
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.at(x, y), b.at(x, y));
            total += (0..3).map(|i| (p[i] as i32 - q[i] as i32).unsigned_abs() as u64).sum::<u64>();
        }
    }
    total as f64 / (w * h * 3) as f64 >= 12.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 3]) -> Img {
        Img { w, h, px: (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| f(x, y)).collect() }
    }

    #[test]
    fn daily_claim_states() {
        // dark cover with a band of the button showing through
        let with = |c: [u8; 3]| img(100, 20, move |x, _| if x < 10 { c } else { [10, 10, 12] });
        assert_eq!(daily(&with([60, 230, 90])), Some(true)); // lit Claim
        assert_eq!(daily(&with([40, 130, 70])), Some(false)); // dimmed: claimed
        assert_eq!(daily(&with([200, 40, 40])), None); // something else
        assert_eq!(daily(&img(100, 20, |_, _| [120, 160, 200])), None); // no window: the game
        assert_eq!(daily(&img(100, 20, |_, _| [70, 230, 60])), None); // bright grass, no cover
    }

    #[test]
    fn filled_slot_differs_from_empty() {
        let empty = img(40, 40, |_, _| [25, 25, 30]);
        let noisy_empty = img(40, 40, |x, y| [25 + ((x + y) % 4) as u8, 25, 30]);
        // an item: a bright icon in the middle
        let item = img(40, 40, |x, y| if (10..30).contains(&x) && (8..28).contains(&y) { [200, 160, 60] } else { [25, 25, 30] });
        assert!(!differ(&empty, &noisy_empty));
        assert!(differ(&item, &empty));
    }

    #[test]
    fn finds_dialogue_choices_by_colour() {
        // a green patch on the left, red on the right, dark elsewhere
        let shot = img(100, 20, |x, _| if x < 30 { [40, 200, 60] } else if x > 70 { [210, 40, 40] } else { [20, 20, 20] });
        let (gx, _) = choice(&shot, true).unwrap();
        let (rx, _) = choice(&shot, false).unwrap();
        assert!(gx < 30 && rx > 70);
        assert!(choice(&img(100, 20, |_, _| [20, 20, 20]), true).is_none());
    }

    #[test]
    fn choice_ignores_smaller_scenery_patches() {
        // a red button (x 120..180) and a smaller red patch of scenery at the left edge
        let shot = img(200, 20, |x, y| {
            if (120..180).contains(&x) && (4..16).contains(&y) {
                [240, 64, 64]
            } else if x < 15 {
                [230, 30, 30]
            } else {
                [20, 20, 20]
            }
        });
        let (x, y) = choice(&shot, false).unwrap();
        assert!((145..=155).contains(&x) && (8..=12).contains(&y), "clicked {x},{y}, not the button");
        // letters a few pixels apart are still one button
        let word = img(200, 20, |x, y| if (60..140).contains(&x) && x % 10 < 6 && (5..15).contains(&y) { [48, 240, 48] } else { [20, 20, 20] });
        let (x, _) = choice(&word, true).unwrap();
        assert!((95..=105).contains(&x), "split the word: {x}");
    }

    #[test]
    fn sees_collection_list_lines() {
        // bright one-pixel lines every 6 rows across a dark list
        let open = img(50, 40, |_, y| if y % 6 == 3 { [200, 200, 200] } else { [30, 30, 30] });
        assert!(collection_open(&open));
        assert!(!collection_open(&img(50, 40, |_, _| [30, 30, 30])));
    }

    #[test]
    fn bad_colours() {
        assert!(bad_colour([250, 250, 250])); // bite flash
        assert!(bad_colour([40, 50, 60])); // backdrop
        assert!(bad_colour([150, 140, 145])); // grey fade
        assert!(!bad_colour([80, 200, 120])); // a real zone
    }

    #[test]
    fn majority_drops_speckles_keeps_blocks() {
        let mut m = vec![false; 25];
        m[12] = true; // lone speckle
        assert!(majority(&m, 5, 5).iter().all(|&b| !b));
        let block = vec![true; 25];
        assert!(majority(&block, 5, 5).iter().all(|&b| b));
    }

    #[test]
    fn finds_the_zone_run() {
        let zone = [60, 200, 90];
        let bar = img(100, 8, |x, _| if (40..60).contains(&x) { [60, 205, 88] } else { [30, 30, 30] });
        assert_eq!(run_span(&bar, zone), Some((20, 40)));
        let empty = img(100, 8, |_, _| [30, 30, 30]);
        assert_eq!(run_span(&empty, zone), None);
    }

    #[test]
    fn tells_fill_from_empty() {
        let filled = img(100, 6, |x, _| if x < 40 { [220, 220, 230] } else { [60, 200, 90] });
        assert_eq!(left_of(&filled, 40), Some(Side::Fill));
        let empty = img(100, 6, |x, _| if x < 40 { [35, 35, 40] } else { [60, 200, 90] });
        assert_eq!(left_of(&empty, 40), Some(Side::Empty));
        assert_eq!(left_of(&empty, 3), None);
        assert_eq!(left_median(&filled, 40), Some([220, 220, 230]));
    }

    #[test]
    fn samples_the_zone_colour() {
        let block = img(20, 10, |x, _| if x < 2 { [255, 255, 255] } else { [61, 171, 66] });
        assert_eq!(sample_colour(&block), Some([61, 171, 66]));
        assert_eq!(sample_colour(&img(20, 10, |_, _| [20, 20, 20])), None);
    }

    #[test]
    fn sees_the_catch_bar() {
        // light outline rows 1 and 6, dark inside
        let bar = img(50, 8, |_, y| if y == 1 || y == 6 { [200, 200, 200] } else { [40, 40, 40] });
        assert!(catch_bar(&bar, false));
        assert!(catch_bar(&bar, true));
        assert!(!catch_bar(&img(50, 8, |_, _| [40, 40, 40]), false));
    }

    #[test]
    fn centred_window_edge() {
        let edge = img(30, 12, |_, y| if y < 6 { [230, 230, 230] } else { [20, 20, 25] });
        assert!(centred_edge(&edge));
        assert!(!centred_edge(&img(30, 12, |_, _| [70, 120, 220])));
    }
}
