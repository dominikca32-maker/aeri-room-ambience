//! Screen colours for lamps.

use crate::art::{Px, SIZE};

/// LEDs are driven in linear light, which also makes the colour as strong as it looks on screen.
pub fn led(c: Px, bright: u8) -> [u8; 3] {
    let l = c.map(|v| v.powf(2.2));
    let most = l[0].max(l[1]).max(l[2]).max(1e-4);
    l.map(|v| (v / most * bright as f32).round() as u8)
}

/// The cover's colour at a place in it (0..1), as strong as the screen shows it, darker
/// parts darker, but never dark.
pub fn spot(px: &[Px], x: f32, y: f32, bright: u8) -> [u8; 3] {
    let at = |v: f32| (v.clamp(0.0, 1.0) * (SIZE - 1) as f32).round() as usize;
    let c = px[at(y) * SIZE + at(x)];
    let grey = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let strong = c.map(|v| (grey + (v - grey) * 1.5).clamp(0.0, 1.0));
    let light = 0.45 + 0.55 * (c[0].max(c[1]).max(c[2]) * 1.4).min(1.0);
    led(strong, (bright as f32 * light) as u8)
}

/// Hue in degrees and saturation in percent, of the same strong colour.
pub fn hs(c: Px) -> [f32; 2] {
    let c = led(c, 255).map(|v| v as f32 / 255.0);
    let (max, min) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let d = max - min;
    if d < 1e-3 {
        return [0.0, 0.0];
    }
    let h = if max == c[0] {
        ((c[1] - c[2]) / d).rem_euclid(6.0)
    } else if max == c[1] {
        (c[2] - c[0]) / d + 2.0
    } else {
        (c[0] - c[1]) / d + 4.0
    };
    [(h * 60.0).round(), (d / max * 100.0).round()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_get_strong_and_grey_stays_white() {
        assert_eq!(hs([0.5; 3]), [0.0, 0.0]);
        assert_eq!(led([0.5; 3], 245), [245; 3]);
        let [h, s] = hs([0.2, 0.3, 0.8]);
        assert!((h - 230.0).abs() < 15.0 && s > 85.0, "{h} {s}");
    }
}
