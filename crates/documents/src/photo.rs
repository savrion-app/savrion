//! Photos of an iPhone (HEIC) as a JPEG that agents and the window can use.
//!
//! Windows only opens these with an extra part that Microsoft sells in its store, and most computers don't have it. So we
//! decode them ourselves. A Mac opens them by itself. Nothing but the pixels goes into the JPEG: not where it was taken, not
//! when, not with what.

use crate::hand::{Made, Order};

pub const UNAVAILABLE: &str =
    "Savrion can’t open HEIC. Sending shares the file path. Remove this photo and add a JPEG.";

#[cfg(not(any(target_os = "macos", all(windows, feature = "heic"))))]
pub fn make(_: &Order, _: &[u8]) -> Result<Made, String> {
    Err(UNAVAILABLE.into())
}

#[cfg(all(windows, feature = "heic"))]
pub use heic::make;

#[cfg(target_os = "macos")]
pub use mac::make;

/// With ImageIO of macOS itself: https://developer.apple.com/documentation/imageio
#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::hand::{DAMAGED, save};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    /// As on Windows, below.
    const LONG: i32 = 2000;
    const MOST: i64 = 80_000_000;

    type Ref = *const c_void;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCFBooleanTrue: Ref;
        fn CFDataCreate(a: Ref, bytes: *const u8, n: isize) -> Ref;
        fn CFDataCreateMutable(a: Ref, most: isize) -> *mut c_void;
        fn CFDataGetBytePtr(data: Ref) -> *const u8;
        fn CFDataGetLength(data: Ref) -> isize;
        fn CFNumberCreate(a: Ref, kind: isize, value: Ref) -> Ref;
        fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> u8;
        fn CFDictionaryCreate(
            a: Ref,
            keys: *const Ref,
            values: *const Ref,
            n: isize,
            k: Ref,
            v: Ref,
        ) -> Ref;
        fn CFDictionaryGetValue(all: Ref, key: Ref) -> Ref;
        fn CFStringCreateWithCString(a: Ref, text: *const std::ffi::c_char, encoding: u32) -> Ref;
        fn CFRelease(it: Ref);
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        static kCGColorSpaceSRGB: Ref;
        fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
        fn CGBitmapContextCreate(
            at: *mut c_void,
            w: usize,
            h: usize,
            bits: usize,
            row: usize,
            space: Ref,
            how: u32,
        ) -> *mut c_void;
        fn CGBitmapContextCreateImage(context: *mut c_void) -> Ref;
        fn CGContextDrawImage(context: *mut c_void, to: Rect, image: Ref);
        fn CGContextSetRGBFillColor(context: *mut c_void, r: f64, g: f64, b: f64, a: f64);
        fn CGContextFillRect(context: *mut c_void, to: Rect);
        fn CGImageGetWidth(image: Ref) -> usize;
        fn CGImageGetHeight(image: Ref) -> usize;
    }
    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C" {
        static kCGImageSourceCreateThumbnailFromImageAlways: Ref;
        static kCGImageSourceCreateThumbnailWithTransform: Ref;
        static kCGImageSourceThumbnailMaxPixelSize: Ref;
        static kCGImagePropertyPixelWidth: Ref;
        static kCGImagePropertyPixelHeight: Ref;
        static kCGImageDestinationLossyCompressionQuality: Ref;
        fn CGImageSourceCreateWithData(data: Ref, how: Ref) -> Ref;
        fn CGImageSourceGetPrimaryImageIndex(source: Ref) -> usize;
        fn CGImageSourceCopyPropertiesAtIndex(source: Ref, i: usize, how: Ref) -> Ref;
        fn CGImageSourceCreateThumbnailAtIndex(source: Ref, i: usize, how: Ref) -> Ref;
        fn CGImageDestinationCreateWithData(to: *mut c_void, kind: Ref, n: usize, how: Ref) -> Ref;
        fn CGImageDestinationAddImage(to: Ref, image: Ref, how: Ref);
        fn CGImageDestinationFinalize(to: Ref) -> u8;
    }
    const UTF8: u32 = 0x0800_0100;
    const INT32: isize = 3;
    const INT64: isize = 4;
    const FLOAT64: isize = 6;
    /// Four bytes a pixel, of which the last doesn't count.
    const NO_ALPHA: u32 = 5;

    /// Something that the system made for us. It goes back when this goes.
    struct Own(Ref);
    impl Own {
        /// None when the system gave nothing. An `Own` of nothing must never exist: giving that back ends the program.
        fn of(it: Ref) -> Option<Own> {
            if it.is_null() { None } else { Some(Own(it)) }
        }
    }
    impl Drop for Own {
        fn drop(&mut self) {
            // SAFETY: ours, and given back once.
            unsafe { CFRelease(self.0) };
        }
    }

    pub fn make(o: &Order, bytes: &[u8]) -> Result<Made, String> {
        // SAFETY: every reference is kept in an `Own` for as long as it's used, and `bytes` lives longer than that.
        let jpeg = unsafe { convert(bytes) }?;
        let stem = o.name.rsplit_once('.').map_or(&o.name[..], |n| n.0);
        let name = format!("{stem}.jpg");
        save(o, &name, &jpeg)?;
        Ok(Made {
            made: Some(name),
            ..Made::default()
        })
    }

    unsafe fn table(all: &[(Ref, Ref)]) -> Option<Own> {
        let (keys, values): (Vec<Ref>, Vec<Ref>) = all.iter().copied().unzip();
        // SAFETY: both lists have `n` references, and the table keeps them itself.
        Own::of(unsafe {
            CFDictionaryCreate(
                null(),
                keys.as_ptr(),
                values.as_ptr(),
                all.len() as isize,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            )
        })
    }

    unsafe fn convert(bytes: &[u8]) -> Result<Vec<u8>, String> {
        let bad = || DAMAGED.to_string();
        // SAFETY: as in `make`.
        unsafe {
            let data = Own::of(CFDataCreate(null(), bytes.as_ptr(), bytes.len() as isize));
            let data = data.ok_or_else(bad)?;
            let source = Own::of(CGImageSourceCreateWithData(data.0, null())).ok_or_else(bad)?;
            let first = CGImageSourceGetPrimaryImageIndex(source.0);
            let about = Own::of(CGImageSourceCopyPropertiesAtIndex(source.0, first, null()));
            let about = about.ok_or_else(bad)?;
            let side = |name: Ref| -> i64 {
                let (number, mut is) = (CFDictionaryGetValue(about.0, name), 0i64);
                if !number.is_null() {
                    CFNumberGetValue(number, INT64, (&raw mut is).cast());
                }
                is
            };
            let (w, h) = (
                side(kCGImagePropertyPixelWidth),
                side(kCGImagePropertyPixelHeight),
            );
            if w <= 0 || h <= 0 {
                return Err(bad());
            }
            if w.saturating_mul(h) > MOST {
                return Err(
                    "This photo is too big to read here. Save it as JPEG and add that one.".into(),
                );
            }
            // Turned as the file says, and never larger than it is.
            let most = LONG;
            let long = Own::of(CFNumberCreate(null(), INT32, (&raw const most).cast()));
            let long = long.ok_or_else(bad)?;
            let how = table(&[
                (kCGImageSourceCreateThumbnailFromImageAlways, kCFBooleanTrue),
                (kCGImageSourceCreateThumbnailWithTransform, kCFBooleanTrue),
                (kCGImageSourceThumbnailMaxPixelSize, long.0),
            ]);
            let how = how.ok_or_else(bad)?;
            let image = CGImageSourceCreateThumbnailAtIndex(source.0, first, how.0);
            let image = Own::of(image).ok_or_else(bad)?;
            let (w, h) = (CGImageGetWidth(image.0), CGImageGetHeight(image.0));
            // Drawn anew: in the usual colours, and without anything else that the photo says.
            let space = Own::of(CGColorSpaceCreateWithName(kCGColorSpaceSRGB)).ok_or_else(bad)?;
            let context = CGBitmapContextCreate(null_mut(), w, h, 8, 0, space.0, NO_ALPHA);
            let _context = Own::of(context).ok_or_else(bad)?;
            let all = Rect {
                x: 0.0,
                y: 0.0,
                w: w as f64,
                h: h as f64,
            };
            CGContextSetRGBFillColor(context, 1.0, 1.0, 1.0, 1.0);
            CGContextFillRect(context, all);
            CGContextDrawImage(context, all, image.0);
            let drawn = Own::of(CGBitmapContextCreateImage(context)).ok_or_else(bad)?;

            let out = CFDataCreateMutable(null(), 0);
            let _out = Own::of(out).ok_or_else(bad)?;
            let kind = CFStringCreateWithCString(null(), c"public.jpeg".as_ptr(), UTF8);
            let kind = Own::of(kind).ok_or_else(bad)?;
            let to = CGImageDestinationCreateWithData(out, kind.0, 1, null());
            let to = Own::of(to).ok_or_else(bad)?;
            let good = 0.9f64;
            let good = Own::of(CFNumberCreate(null(), FLOAT64, (&raw const good).cast()));
            let good = good.ok_or_else(bad)?;
            let how = table(&[(kCGImageDestinationLossyCompressionQuality, good.0)]);
            let how = how.ok_or_else(bad)?;
            CGImageDestinationAddImage(to.0, drawn.0, how.0);
            if CGImageDestinationFinalize(to.0) == 0 {
                return Err("This Mac can’t make a JPEG of this photo.".into());
            }
            let n = usize::try_from(CFDataGetLength(out)).unwrap_or(0);
            Ok(std::slice::from_raw_parts(CFDataGetBytePtr(out), n).to_vec())
        }
    }
}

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
