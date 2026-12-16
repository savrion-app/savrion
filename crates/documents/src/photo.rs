//! Photos of an iPhone (HEIC) as a JPEG that agents and the window can use.
//!
//! Windows only opens these with an extra part that Microsoft sells in its store, and most computers don't have it. So we
//! decode them ourselves. Nothing but the pixels goes into the JPEG: not where it was taken, not when, not with what.

use crate::hand::{Made, Order};

pub const UNAVAILABLE: &str =
    "Savrion can’t open HEIC. Sending shares the file path. Remove this photo and add a JPEG.";

#[cfg(not(all(windows, feature = "heic")))]
pub fn make(_: &Order, _: &[u8]) -> Result<Made, String> {
    Err(UNAVAILABLE.into())
}

#[cfg(all(windows, feature = "heic"))]
pub use heic::make;

#[cfg(all(windows, feature = "heic"))]
mod heic {
    use super::*;
    use crate::hand::{DAMAGED, save};
    use zune_core::bytestream::ZCursor;
    use zune_core::options::DecoderOptions;
    use zune_heic::HeifDecoder;

    /// The longest side. Models make larger ones smaller again, so those only cost more.
    const LONG: usize = 2000;
    /// Pixels. A phone makes at most 48 million.
    const MOST: usize = 80_000_000;

    pub fn make(o: &Order, bytes: &[u8]) -> Result<Made, String> {
        let options = DecoderOptions::default()
            .set_max_width(16384)
            .set_max_height(16384)
            .set_num_threads(4)
            .set_hevc_max_mdat_size(100 << 20);
        let mut d = HeifDecoder::new_with_options(ZCursor::new(bytes), options);
        let bad = |_| DAMAGED.to_string();
        d.decode_headers().map_err(bad)?;
        let (w, h) = d.width().zip(d.height()).ok_or(DAMAGED)?;
        if w.saturating_mul(h) > MOST {
            return Err(
                "This photo is too big to read here. Save it as JPEG and add that one.".into(),
            );
        }
        // Turned and mirrored as the file says.
        let pixels = d.decode().map_err(bad)?;
        let (w, h) = d.width().zip(d.height()).ok_or(DAMAGED)?;
        let parts = d.colorspace().ok_or(DAMAGED)?.num_components();
        if w == 0 || h == 0 || parts == 0 || pixels.len() != w * h * parts {
            return Err(DAMAGED.into());
        }
        let p3 = d.icc_data().is_some_and(|icc| is_p3(icc));
        let (small, w, h) = smaller(&pixels, w, h, parts, p3);
        drop(pixels);
        let stem = o.name.rsplit_once('.').map_or(&o.name[..], |n| n.0);
        let name = format!("{stem}.jpg");
        let jpeg = crate::pages::jpeg(&small, w as u32, h as u32)
            .map_err(|_| "Windows can’t make a JPEG of this photo.")?;
        save(o, &name, &jpeg)?;
        Ok(Made {
            made: Some(name),
            ..Made::default()
        })
    }

    /// The colours of an iPhone go further than those of a JPEG without a profile. The name of the profile says it.
    fn is_p3(icc: &[u8]) -> bool {
        let wide: Vec<u8> = "Display P3".bytes().flat_map(|b| [0, b]).collect();
        let start = &icc[..icc.len().min(4096)];
        let has = |name: &[u8]| start.windows(name.len()).any(|w| w == name);
        has(&wide) || has(b"Display P3")
    }

    /// Each new pixel is the average of the ones it covers, in RGBA and in the usual colours (sRGB).
    fn smaller(from: &[u8], w: usize, h: usize, parts: usize, p3: bool) -> (Vec<u8>, usize, usize) {
        let long = w.max(h).max(LONG);
        let (nw, nh) = ((w * LONG / long).max(1), (h * LONG / long).max(1));
        let light = |v: f32| match v <= 0.04045 {
            true => v / 12.92,
            false => ((v + 0.055) / 1.055).powf(2.4),
        };
        let light: Vec<f32> = (0..256).map(|v| light(v as f32 / 255.0)).collect();
        let dark = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            let v = match v <= 0.0031308 {
                true => v * 12.92,
                false => 1.055 * v.powf(1.0 / 2.4) - 0.055,
            };
            (v * 255.0 + 0.5) as u8
        };
        let span = |i: usize, new: usize, old: usize| {
            let at = i * old / new;
            at..((i + 1) * old / new).max(at + 1)
        };
        let mut out = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            for x in 0..nw {
                let (mut sum, mut n) = ([0f32; 3], 0f32);
                let across = span(x, nw, w);
                for yy in span(y, nh, h) {
                    let row = &from[(yy * w + across.start) * parts..(yy * w + across.end) * parts];
                    for p in row.chunks_exact(parts) {
                        // One or two parts: grey. How see-through it is, is left out.
                        let rgb = match parts >= 3 {
                            true => [p[0], p[1], p[2]],
                            false => [p[0]; 3],
                        };
                        for (s, v) in sum.iter_mut().zip(rgb) {
                            *s += light[usize::from(v)];
                        }
                        n += 1.0;
                    }
                }
                let [r, g, b] = sum.map(|s| s / n);
                let rgb = match p3 {
                    true => [
                        1.22494 * r - 0.22494 * g,
                        -0.04206 * r + 1.04206 * g,
                        -0.01964 * r - 0.07864 * g + 1.09827 * b,
                    ],
                    false => [r, g, b],
                };
                out.extend(rgb.map(dark));
                out.push(255);
            }
        }
        (out, nw, nh)
    }
}
