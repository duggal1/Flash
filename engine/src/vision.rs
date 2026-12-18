//! Visual evidence for coordinate actions. The planner chooses the object and the action.
//! A bounded sample grid keeps tracking independent of display resolution and AX layout.
use base64::{engine::general_purpose::STANDARD, Engine};
use zune_jpeg::JpegDecoder;

type Pixel = [u8; 3];
const SAMPLE: usize = 4;
fn distance(a: Pixel, b: Pixel) -> u8 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(y))
        .max()
        .unwrap()
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Region {
    pub x: usize,
    pub y: usize,
    w: usize,
    h: usize,
    color: Pixel,
}
impl Region {
    pub fn matches(&self, other: &Self) -> bool {
        self.w.abs_diff(other.w) <= SAMPLE
            && self.h.abs_diff(other.h) <= SAMPLE
            && distance(self.color, other.color) < 28
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        (x - self.x as f64).abs() < self.w as f64 / 2.
            && (y - self.y as f64).abs() < self.h as f64 / 2.
    }
    fn hue(&self) -> &'static str {
        let [r, g, b] = self.color.map(f32::from);
        let hi = r.max(g).max(b);
        let d = hi - r.min(g).min(b);
        let h = if hi == r {
            (g - b) / d
        } else if hi == g {
            2. + (b - r) / d
        } else {
            4. + (r - g) / d
        };
        match (h * 60.).rem_euclid(360.) as i32 {
            0..=14 | 345..=359 => "red",
            15..=42 => "orange",
            43..=70 => "yellow",
            71..=164 => "green",
            165..=193 => "cyan",
            194..=256 => "blue",
            257..=298 => "purple",
            _ => "pink",
        }
    }
}

pub(super) struct Scene {
    width: usize,
    pixels: Vec<Pixel>,
    pub regions: Vec<Region>,
}
impl Scene {
    pub fn decode(encoded: &str) -> Option<Self> {
        let bytes = STANDARD.decode(encoded).ok()?;
        let mut decoder = JpegDecoder::new(std::io::Cursor::new(bytes));
        decoder.decode_headers().ok()?;
        let info = decoder.info()?;
        let (w, h) = (usize::from(info.width), usize::from(info.height));
        if w < 16 || h < 16 || w * h > 4_194_304 {
            return None;
        }
        let rgb = decoder.decode().ok()?;
        if rgb.len() != 3 * w * h {
            return None;
        }
        let mut pixels = Vec::with_capacity(w * h / 16);
        for y in 0..h / SAMPLE {
            for x in 0..w / SAMPLE {
                let i = ((y * SAMPLE + 2) * w + x * SAMPLE + 2) * 3;
                pixels.push([rgb[i], rgb[i + 1], rgb[i + 2]]);
            }
        }
        Some(Self::from_pixels(w / SAMPLE, pixels))
    }
    fn from_pixels(width: usize, pixels: Vec<Pixel>) -> Self {
        let mut regions = Vec::new();
        let mut visited = vec![false; pixels.len()];
        let mut queue = Vec::new();
        for (index, &color) in pixels.iter().enumerate() {
            if visited[index] || color.iter().max().unwrap() - color.iter().min().unwrap() < 82 {
                continue;
            }
            let x = index % width;
            let y = index / width;
            let (mut left, mut right, mut bottom) = (x, x, y);
            visited[index] = true;
            queue.push(index);
            let mut area = 0;
            while let Some(i) = queue.pop() {
                area += 1;
                let x = i % width;
                left = left.min(x);
                right = right.max(x);
                bottom = bottom.max(i / width);
                for j in [
                    i.wrapping_sub(width),
                    i + width,
                    if x > 0 { i - 1 } else { i },
                    if x + 1 < width { i + 1 } else { i },
                ] {
                    if j < pixels.len() && !visited[j] && distance(color, pixels[j]) <= 36 {
                        visited[j] = true;
                        queue.push(j);
                    }
                }
            }
            let (w, h) = (right + 1 - left, bottom + 1 - y);
            if w.min(h) < 4 || w.max(h) > 48 || area * 4 < w * h * 3 {
                continue;
            }
            let (cx, cy) = ((left + right) / 2, (y + bottom) / 2);
            if distance(pixels[cy * width + cx], color) > 36 {
                continue;
            }
            regions.push(Region {
                x: (left + right + 1) * SAMPLE / 2,
                y: (y + bottom + 1) * SAMPLE / 2,
                w: w * SAMPLE,
                h: h * SAMPLE,
                color: pixels[cy * width + cx],
            });
            if regions.len() > 48 {
                regions.clear();
                break;
            }
        }
        Self {
            width,
            pixels,
            regions,
        }
    }
    pub fn describe(&self) -> String {
        self.regions
            .iter()
            .map(|r| format!("{} {}x{} at {} {}", r.hue(), r.w, r.h, r.x, r.y))
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub fn stable(&self, other: &Self) -> bool {
        self.width == other.width
            && self.pixels.len() == other.pixels.len()
            && self
                .pixels
                .iter()
                .zip(&other.pixels)
                .filter(|(a, b)| distance(**a, **b) > 44)
                .count()
                * 100
                < self.pixels.len() * 4
    }
    pub fn changed(&self, other: &Self, x: f64, y: f64) -> bool {
        if self.width != other.width || self.pixels.len() != other.pixels.len() {
            return false;
        }
        let (x, y) = ((x as usize) / SAMPLE, (y as usize) / SAMPLE);
        if x >= self.width || y >= self.pixels.len() / self.width {
            return false;
        }
        let mut changed = 0;
        for row in y.saturating_sub(2)..=(y + 2).min(self.pixels.len() / self.width - 1) {
            for col in x.saturating_sub(2)..=(x + 2).min(self.width - 1) {
                let i = row * self.width + col;
                changed += usize::from(distance(self.pixels[i], other.pixels[i]) > 38);
            }
        }
        changed >= 5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "timing only, needs FLASH_FRAME with a base64 JPEG"]
    fn bench_decode() {
        let frame = std::fs::read_to_string(std::env::var_os("FLASH_FRAME").unwrap()).unwrap();
        let mut times: Vec<_> = (0..40).map(|_| {
            let start = std::time::Instant::now();
            assert!(Scene::decode(&frame).is_some());
            start.elapsed()
        }).collect();
        times.sort();
        println!("decode and find regions, n=40, median {:?}, p95 {:?}", times[20], times[37]);
    }
    #[test]
    fn unrelated_motion_is_not_evidence() {
        let mut pixels = vec![[30, 31, 34]; 10000];
        for i in 10..20 {
            pixels[100 * i + 10..100 * i + 20].fill([235, 25, 44]);
        }
        let a = Scene::from_pixels(100, pixels.clone());
        pixels[..160].fill([20, 160, 220]);
        let b = Scene::from_pixels(100, pixels);
        assert!(!a.changed(&b, 60., 60.));
        assert!(a.changed(
            &Scene::from_pixels(100, vec![[30, 31, 34]; 10000]),
            60.,
            60.
        ));
        assert!(Scene::decode("not a JPEG").is_none());
    }
}
