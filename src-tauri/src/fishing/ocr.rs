//! Reading text in the game: PaddleOCR (PP-OCRv6 "small") on ONNX Runtime, via
//! `oar-ocr`, set up the way memeity does it.
//!
//! The ~30 MB of model files aren't bundled: they're downloaded once, the first time
//! they're needed, into `%APPDATA%\StellarMacro\ocr`, and checked against pinned SHA-256
//! checksums.
//!
//! Models: PaddlePaddle's PaddleOCR (Apache-2.0), ONNX exports published by oar-ocr
//! (https://github.com/GreatV/oar-ocr).

use super::screen::Img;
use oar_ocr::core::config::OrtSessionConfig;
use oar_ocr::domain::tasks::TextDetectionConfig;
use oar_ocr::oarocr::{OAROCRBuilder, OAROCR};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Lines read with less confidence than this are dropped as noise.
const MIN_CONFIDENCE: f32 = 0.5;
/// Leave the CPU to Roblox.
const OCR_THREADS: usize = 2;
/// Small game text reads better a bit bigger.
const UPSCALE: u32 = 2;

const RELEASE: &str = "https://github.com/GreatV/oar-ocr/releases/download/v0.7.0";

struct ModelFile {
    name: &'static str,
    sha256: &'static str,
}

const DET: ModelFile = ModelFile {
    name: "pp-ocrv6_small_det.onnx",
    sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
};
const REC: ModelFile = ModelFile {
    name: "pp-ocrv6_small_rec.onnx",
    sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
};
const DICT: ModelFile = ModelFile {
    name: "ppocrv6_dict.txt",
    sha256: "b5f2bfe2bdd9448429e3e82b51c789775d9b42f2403d082b00662eb77e401c5d",
};
const FILES: [&ModelFile; 3] = [&DET, &REC, &DICT];

/// `%APPDATA%\StellarMacro\ocr`.
pub fn dir() -> PathBuf {
    crate::config::path().with_file_name("ocr")
}

pub struct Ocr {
    engine: OAROCR,
}

impl Ocr {
    /// True if the models are already downloaded (so `load` won't hit the network).
    pub fn is_downloaded() -> bool {
        FILES.iter().all(|f| dir().join(f.name).is_file())
    }

    /// Loads the models, downloading any that are missing first.
    pub fn load() -> Result<Self, String> {
        let dir = dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
        for file in FILES {
            ensure_file(&dir, file)?;
        }
        // PaddleOCR's official PP-OCRv6 detection settings (as in oar-ocr's preset).
        let detection = TextDetectionConfig {
            score_threshold: 0.2,
            box_threshold: 0.45,
            unclip_ratio: 1.4,
            max_candidates: 3000,
            ..TextDetectionConfig::default()
        };
        let engine = OAROCRBuilder::new(dir.join(DET.name), dir.join(REC.name), dir.join(DICT.name))
            .text_detection_config(detection)
            .ort_session(OrtSessionConfig::new().with_intra_threads(OCR_THREADS))
            .build()
            .map_err(|e| format!("Couldn't load the text reader: {e}"))?;
        Ok(Ocr { engine })
    }

    /// The text in a screenshot, lines joined by spaces, lowercased. Empty if none.
    pub fn read(&self, img: &Img) -> String {
        let (w, h) = (img.w as u32, img.h as u32);
        if w == 0 || h == 0 {
            return String::new();
        }
        let small = image::RgbImage::from_fn(w, h, |x, y| image::Rgb(img.at(x as usize, y as usize)));
        let big = image::imageops::resize(&small, w * UPSCALE, h * UPSCALE, image::imageops::FilterType::Triangle);
        let Ok(results) = self.engine.predict(vec![big]) else { return String::new() };
        results
            .first()
            .map(|r| {
                r.text_regions
                    .iter()
                    .filter_map(|region| region.text_with_confidence())
                    .filter(|(text, confidence)| *confidence >= MIN_CONFIDENCE && !text.trim().is_empty())
                    .map(|(text, _)| text.trim().to_lowercase())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default()
    }
}

// OCR misreads a lot: look-alike letters swap, spaces vanish, stray marks appear. So
// text is never compared as-is: it's "folded" (look-alikes made one) and matched loosely.

/// Lower case, letters and digits only, look-alikes made one: a/q/0 as o, l/1/|/! as i,
/// 5 as s, rn as m, vv as w. (MMacro's game.fold.)
pub fn fold(text: &str) -> String {
    let s = text.to_lowercase().replace("rn", "m").replace("vv", "w");
    s.chars()
        .filter_map(|c| match c {
            'a' | 'q' | '0' => Some('o'),
            'l' | '1' | '|' | '!' => Some('i'),
            '5' => Some('s'),
            c if c.is_ascii_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// How many mistakes a word of this length may have and still count.
fn slack(len: usize) -> usize {
    match len {
        0..=4 => 0, // one letter off a short word is another word
        5..=9 => 1,
        _ => 2,
    }
}

/// Where `word` shows in `text` despite OCR mistakes: (start, end) in `fold(text)`'s
/// characters, or None.
fn find_fuzzy(folded: &[char], word: &str) -> Option<(usize, usize)> {
    let w: Vec<char> = fold(word).chars().collect();
    if w.is_empty() {
        return None;
    }
    let allowed = slack(w.len());
    let mut best: Option<(usize, usize, usize)> = None;
    for len in w.len().saturating_sub(allowed).max(1)..=w.len() + allowed {
        for start in 0..=folded.len().saturating_sub(len) {
            let Some(window) = folded.get(start..start + len) else { continue };
            let d = edit_distance(window, &w);
            if d <= allowed && best.is_none_or(|(bd, ..)| d < bd) {
                best = Some((d, start, start + len));
            }
        }
    }
    best.map(|(_, s, e)| (s, e))
}

/// Does `word` show in OCR'd `text`, allowing for misreads?
pub fn fuzzy_has(text: &str, word: &str) -> bool {
    let folded: Vec<char> = fold(text).chars().collect();
    find_fuzzy(&folded, word).is_some()
}

/// N from "Sells for N", or None if the text doesn't say. Tolerates misreads in the
/// words ("Se1ls f0r") and in the number (O for 0, l or I for 1, commas, stray marks).
pub fn sells_for(text: &str) -> Option<u64> {
    // fold() would turn the number's digits into letters, so find the label on a folded
    // copy that keeps positions (one char in, one out), then read the number from the original
    let raw: Vec<char> = text.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let folded: Vec<char> = raw
        .iter()
        .map(|&c| match c {
            'a' | 'q' | '0' => 'o',
            'l' | '1' => 'i',
            '5' => 's',
            c => c,
        })
        .collect();
    let (_, end) = find_fuzzy(&folded, "sellsfor")?;
    let digit = |c: char| match c {
        '0'..='9' => Some(c),
        'o' => Some('0'),
        'l' | 'i' => Some('1'),
        _ => None,
    };
    // the number is the first run of digit-like characters after the label
    let rest = &raw[end..];
    let start = rest.iter().position(|c| c.is_ascii_digit())?;
    let digits: String = rest[start..].iter().map_while(|&c| digit(c)).collect();
    digits.parse().ok()
}

// ---------- model download ----------

fn sha256_of(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(format!("{:x}", Sha256::digest(&bytes)))
}

/// Makes sure `file` is in `dir` with the right checksum, downloading it if not.
fn ensure_file(dir: &Path, file: &ModelFile) -> Result<(), String> {
    let dest = dir.join(file.name);
    if dest.is_file() {
        return Ok(()); // checked when it was downloaded
    }
    let part = dir.join(format!("{}.part", file.name));
    let url = format!("{RELEASE}/{}", file.name);
    let mut last_err = String::new();
    for attempt in 1..=3u64 {
        match download(&url, &part) {
            Ok(()) => match sha256_of(&part) {
                Ok(hash) if hash == file.sha256 => return std::fs::rename(&part, &dest).map_err(|e| e.to_string()),
                Ok(hash) => last_err = format!("{} failed its integrity check (got {hash})", file.name),
                Err(e) => last_err = e.to_string(),
            },
            Err(e) => last_err = e,
        }
        let _ = std::fs::remove_file(&part);
        std::thread::sleep(Duration::from_secs(2 * attempt));
    }
    Err(format!("Couldn't download the text reader: {last_err}"))
}

fn download(url: &str, to: &Path) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut bytes = vec![];
    resp.body_mut()
        .with_config()
        .limit(200 * 1024 * 1024)
        .reader()
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    std::fs::write(to, &bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_sells_for() {
        assert_eq!(sells_for("sells for 1,250"), Some(1250));
        assert_eq!(sells_for("Sells For: 40 fish points"), Some(40));
        assert_eq!(sells_for("sells for 0"), Some(0));
        assert_eq!(sells_for("sellsfor12"), Some(12));
        assert_eq!(sells_for("sell all"), None);
        assert_eq!(sells_for(""), None);
    }

    #[test]
    fn reads_through_ocr_mistakes() {
        // look-alikes in the words, a lost space, stray marks
        assert_eq!(sells_for("Se1ls f0r 35"), Some(35));
        assert_eq!(sells_for("~Sel1sfor: 2,4O0."), Some(2400));
        assert_eq!(sells_for("Sels for 7"), Some(7)); // a dropped letter
        assert_eq!(sells_for("x Sells for 1l0 :"), Some(110));
        assert_eq!(sells_for("fish points 12"), None);
        // a short word must match exactly (after folding)
        assert!(fuzzy_has("[ SELL ]", "sell"));
        assert!(fuzzy_has("5e1l", "sell")); // 5/1 folded
        assert!(!fuzzy_has("seal", "sell"));
        // longer words take a mistake
        assert!(fuzzy_has("Strange Contro11er x3", "controller"));
        assert!(fuzzy_has("Biome Randomlzer", "randomizer"));
        assert!(!fuzzy_has("Biome Tracker", "randomizer"));
    }

    /// Loads the real models (downloading them the first time) and reads a probe image.
    /// `cargo test real_ocr -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_ocr() {
        let started = std::time::Instant::now();
        let ocr = Ocr::load().expect("models");
        println!("loaded in {:?}", started.elapsed());
        // "Sells for 120", drawn as dark-on-light blocks is too crude; use a real screenshot:
        let probe = std::env::temp_dir().join("stellar-ocr-probe.png");
        if let Ok(img) = image::open(&probe) {
            let rgb = img.to_rgb8();
            let shot = Img { w: rgb.width() as usize, h: rgb.height() as usize, px: rgb.pixels().map(|p| p.0).collect() };
            let started = std::time::Instant::now();
            println!("text: {:?} ({:?})", ocr.read(&shot), started.elapsed());
        } else {
            println!("put a screenshot at {} to read it", probe.display());
        }
    }
}
