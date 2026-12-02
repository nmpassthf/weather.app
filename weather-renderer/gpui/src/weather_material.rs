//! Multi-layered atmospheric sky wash with horizon light blooms and ordered anti-banding dither.
//! Computed analytically in sRGB without inline SVG markup, cached offscreen per quantized
//! geometry/theme/atmosphere with deterministic GPU atlas release.
use crate::style::Palette;
use gpui_kit::{prelude::*, *};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
struct Key {
    width: u32,
    height: u32,
    scale_centi: u32,
    sky_top: Hsla,
    sky_mid: Hsla,
    sky_horizon: Hsla,
    sky_glow: Hsla,
    sky_secondary_glow: Hsla,
    dark: bool,
}

impl Key {
    fn new(width: f32, height: f32, scale: f32, p: Palette) -> Self {
        let qw = ((width / 16.).ceil() as u32 * 16).max(16);
        let qh = ((height / 16.).ceil() as u32 * 16).max(16);
        Self {
            width: qw,
            height: qh,
            scale_centi: (scale * 100.).round() as u32,
            sky_top: p.sky_top,
            sky_mid: p.sky_mid,
            sky_horizon: p.sky_horizon,
            sky_glow: p.sky_glow,
            sky_secondary_glow: p.sky_secondary_glow,
            dark: p.dark,
        }
    }

    fn scale_f32(self) -> f32 {
        (self.scale_centi as f32 / 100.).max(0.5)
    }
}

#[derive(Default)]
struct Cache {
    image: Option<(Key, Arc<RenderImage>)>,
}

impl Cache {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.on_release_in(window, |cache, window, _| {
            cache.release(|image| release_image(window, image));
        })
        .detach();
        Self::default()
    }

    fn get(
        &mut self,
        key: Key,
        release: impl FnOnce(Arc<RenderImage>),
    ) -> Result<Arc<RenderImage>> {
        if let Some((old, image)) = &self.image
            && *old == key
        {
            return Ok(image.clone());
        }
        let image = raster(key)?;
        self.release(release);
        self.image = Some((key, image.clone()));
        Ok(image)
    }

    fn release(&mut self, release: impl FnOnce(Arc<RenderImage>)) {
        if let Some((_, image)) = self.image.take() {
            release(image);
        }
    }
}

fn release_image(window: &mut Window, image: Arc<RenderImage>) {
    if let Err(error) = window.drop_image(image) {
        eprintln!("weather material atlas release: {error}");
    }
}

pub(crate) fn atmosphere(palette: Palette) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            if width <= 0. || height <= 0. {
                return None;
            }
            let key = Key::new(width, height, window.scale_factor(), palette);
            let cache = window.use_keyed_state("weather-sky-atmosphere", cx, Cache::new);
            cache.update(cx, |cache, _| {
                match cache.get(key, |image| release_image(window, image)) {
                    Ok(image) => Some(image),
                    Err(error) => {
                        eprintln!("weather atmosphere: {error}");
                        None
                    }
                }
            })
        },
        move |bounds, image, window, _| {
            if let Some(image) = image
                && let Err(error) =
                    window.paint_image(bounds, bounds, Corners::all(px(0.)), image, 0, false)
            {
                eprintln!("weather atmosphere paint: {error}");
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

#[inline]
fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn blend_over(dst: [f32; 3], src: [f32; 3], alpha: f32) -> [f32; 3] {
    let a = alpha.clamp(0., 1.);
    [
        dst[0] * (1. - a) + src[0] * a,
        dst[1] * (1. - a) + src[1] * a,
        dst[2] * (1. - a) + src[2] * a,
    ]
}

fn to_rgb(c: Hsla) -> ([f32; 3], f32) {
    let r: Rgba = c.into();
    ([r.r, r.g, r.b], r.a)
}

fn radial_weight(dist_norm: f32, mid_stop: f32, mid_scale: f32) -> f32 {
    if dist_norm >= 1.0 {
        0.0
    } else if dist_norm <= mid_stop {
        let u = dist_norm / mid_stop.max(1e-4);
        1.0 + (mid_scale - 1.0) * u
    } else {
        let u = (dist_norm - mid_stop) / (1.0 - mid_stop).max(1e-4);
        mid_scale * (1.0 - u)
    }
}

fn raster(key: Key) -> Result<Arc<RenderImage>> {
    let scale = key.scale_f32();
    // Smooth atmospheric washes need no high-DPI oversampling; 0.5x physical saves 4x atlas memory.
    let render_scale = (scale * 0.5).clamp(0.5, 1.0);
    let pw = (key.width as f32 * render_scale).ceil() as u32;
    let ph = (key.height as f32 * render_scale).ceil() as u32;
    anyhow::ensure!(
        pw > 0 && ph > 0 && pw <= 8192 && ph <= 8192 && u64::from(pw) * u64::from(ph) <= 16_777_216,
        "material exceeds pixel budget"
    );

    let w = pw as f32;
    let h = ph as f32;
    let (top_rgb, _) = to_rgb(key.sky_top);
    let (mid_rgb, _) = to_rgb(key.sky_mid);
    let (hor_rgb, _) = to_rgb(key.sky_horizon);
    let (glow_rgb, glow_a) = to_rgb(key.sky_glow);
    let (sec_rgb, sec_a) = to_rgb(key.sky_secondary_glow);
    let veil_a = if key.dark { 0.032 } else { 0.36 };

    // Linear gradient axis from (0.14w, 0) -> (0.86w, h)
    let gx1 = w * 0.14;
    let gdx = w * 0.72;
    let gdy = h;
    let glen2 = (gdx * gdx + gdy * gdy).max(1.);

    // Radial bloom 1: upper-right celestial light
    let cx1 = w * 0.78;
    let cy1 = h * 0.15;
    let inv_r1 = 1.0 / (w.max(h) * 0.64).max(1.);

    // Radial bloom 2: lower-left horizon scatter
    let cx2 = w * 0.22;
    let cy2 = h * 0.86;
    let inv_r2 = 1.0 / (w.max(h) * 0.58).max(1.);

    // Upper veil axis from (0, 0) -> (w, 0.55h)
    let vdx = w;
    let vdy = h * 0.55;
    let vlen2 = (vdx * vdx + vdy * vdy).max(1.);

    const BAYER_4X4: [[i16; 4]; 4] = [
        [-7, 1, -5, 3],
        [5, -3, 7, -1],
        [-4, 4, -6, 2],
        [8, 0, 6, -2],
    ];

    let pw_usize = pw as usize;
    let mut data = vec![0u8; pw_usize * (ph as usize) * 4];
    for y in 0..ph {
        let yf = y as f32 + 0.5;
        let bayer_row = BAYER_4X4[(y as usize) & 3];
        for x in 0..pw {
            let xf = x as f32 + 0.5;
            let u = xf / w;

            // 1. Three-stop linear sky gradient
            let t_sky = (((xf - gx1) * gdx + yf * gdy) / glen2).clamp(0., 1.);
            let mut rgb = if t_sky <= 0.54 {
                lerp_rgb(top_rgb, mid_rgb, t_sky / 0.54)
            } else {
                lerp_rgb(mid_rgb, hor_rgb, (t_sky - 0.54) / 0.46)
            };

            // 2. Primary upper-right bloom
            let d1 = ((xf - cx1).hypot(yf - cy1)) * inv_r1;
            let w1 = radial_weight(d1, 0.52, 0.38) * glow_a;
            if w1 > 0. {
                rgb = blend_over(rgb, glow_rgb, w1);
            }

            // 3. Secondary lower-left horizon bloom
            let d2 = ((xf - cx2).hypot(yf - cy2)) * inv_r2;
            let w2 = radial_weight(d2, 0.55, 0.36) * sec_a;
            if w2 > 0. {
                rgb = blend_over(rgb, sec_rgb, w2);
            }

            // 4. Curved upper atmospheric veil: Q (0.52w, 0.16h) -> (w, 0.24h)
            let omt = 1. - u;
            let curve_y = h * (omt * omt * 0.34 + 2. * omt * u * 0.16 + u * u * 0.24);
            if yf <= curve_y {
                let edge_aa = ((curve_y - yf) * 0.75).clamp(0., 1.);
                let tv = ((xf * vdx + yf * vdy) / vlen2).clamp(0., 1.);
                let va = veil_a * (1. - tv) * edge_aa;
                if va > 0. {
                    rgb = blend_over(rgb, [1., 1., 1.], va);
                }
            }

            // 5. Ordered 4×4 Bayer anti-banding dither + BGRA output for GPUI
            let noise = bayer_row[(x as usize) & 3] >> 3;
            let r8 = ((rgb[0] * 255.).round() as i16 + noise).clamp(0, 255) as u8;
            let g8 = ((rgb[1] * 255.).round() as i16 + noise).clamp(0, 255) as u8;
            let b8 = ((rgb[2] * 255.).round() as i16 + noise).clamp(0, 255) as u8;
            let base = ((y as usize) * pw_usize + (x as usize)) * 4;
            data[base] = b8;
            data[base + 1] = g8;
            data[base + 2] = r8;
            data[base + 3] = 255;
        }
    }

    let image = image::RgbaImage::from_raw(pw, ph, data)
        .ok_or_else(|| anyhow::anyhow!("material buffer invalid"))?;
    Ok(Arc::new(RenderImage::new(smallvec::smallvec![
        image::Frame::new(image)
    ])))
}

#[cfg(test)]
mod tests {
    use super::{Cache, Key, raster};
    use crate::style::Palette;
    use weather_gui_core::presentation::weather::WeatherAtmosphere;

    #[test]
    fn atmosphere_rasterizes_cleanly_across_themes_and_conditions() {
        for dark in [false, true] {
            for atmo in [
                WeatherAtmosphere::Clear,
                WeatherAtmosphere::Cloudy,
                WeatherAtmosphere::Rain,
                WeatherAtmosphere::Storm,
                WeatherAtmosphere::Snow,
                WeatherAtmosphere::Fog,
                WeatherAtmosphere::Unknown,
            ] {
                let p = Palette::new(dark, atmo);
                let sky = raster(Key::new(640., 360., 2., p)).unwrap();
                assert!(
                    sky.as_bytes(0)
                        .unwrap()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .all(|px| px[3] == 255)
                );
            }
        }
    }

    #[test]
    fn cache_releases_previous_atlas_entry_on_replacement_and_unmount() {
        let p_clear = Palette::new(false, WeatherAtmosphere::Clear);
        let p_rain = Palette::new(false, WeatherAtmosphere::Rain);
        let k1 = Key::new(400., 300., 2., p_clear);
        let k2 = Key::new(400., 300., 2., p_rain);

        let mut cache = Cache::default();
        let mut released = Vec::new();
        let first = cache.get(k1, |img| released.push(img.id)).unwrap();
        let hit = cache.get(k1, |img| released.push(img.id)).unwrap();
        assert_eq!(first.id, hit.id);
        assert!(released.is_empty());

        let second = cache.get(k2, |img| released.push(img.id)).unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(released, [first.id]);

        cache.release(|img| released.push(img.id));
        assert_eq!(released, [first.id, second.id]);
    }
}
