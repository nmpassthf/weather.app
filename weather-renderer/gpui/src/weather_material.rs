//! Multi-layered atmospheric sky wash with horizon light blooms and ordered anti-banding dither.
//! Cached offscreen per quantized geometry/theme/atmosphere with deterministic GPU atlas release.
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
        // Quantize container dimensions so live window resizing stays silky-smooth
        // without re-rasterizing on every single sub-pixel step.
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

fn css_rgb(color: Hsla) -> String {
    let c: Rgba = color.into();
    format!(
        "rgb({:.4}%,{:.4}%,{:.4}%)",
        c.r * 100.,
        c.g * 100.,
        c.b * 100.
    )
}

fn stop(offset: f32, c: Hsla) -> String {
    format!(
        r#"<stop offset="{offset}" stop-color="{}" stop-opacity="{}"/>"#,
        css_rgb(c),
        c.a
    )
}

fn svg(key: Key) -> String {
    let w = key.width as f32;
    let h = key.height as f32;
    let mut defs = String::new();
    let x1 = w * 0.14;
    let x2 = w * 0.86;
    defs.push_str(&format!(
        r#"<linearGradient id="sky" x1="{x1}" y1="0" x2="{x2}" y2="{h}" gradientUnits="userSpaceOnUse">{}{}{}</linearGradient>"#,
        stop(0.0, key.sky_top),
        stop(0.54, key.sky_mid),
        stop(1.0, key.sky_horizon),
    ));
    let cx1 = w * 0.78;
    let cy1 = h * 0.15;
    let r1 = w.max(h) * 0.64;
    defs.push_str(&format!(
        r#"<radialGradient id="bloom" cx="{cx1}" cy="{cy1}" r="{r1}" gradientUnits="userSpaceOnUse">{}{}{}</radialGradient>"#,
        stop(0.0, key.sky_glow),
        stop(0.52, key.sky_glow.opacity(key.sky_glow.a * 0.38)),
        stop(1.0, key.sky_glow.opacity(0.0)),
    ));
    let cx2 = w * 0.22;
    let cy2 = h * 0.86;
    let r2 = w.max(h) * 0.58;
    defs.push_str(&format!(
        r#"<radialGradient id="horizon-bloom" cx="{cx2}" cy="{cy2}" r="{r2}" gradientUnits="userSpaceOnUse">{}{}{}</radialGradient>"#,
        stop(0.0, key.sky_secondary_glow),
        stop(0.55, key.sky_secondary_glow.opacity(key.sky_secondary_glow.a * 0.36)),
        stop(1.0, key.sky_secondary_glow.opacity(0.0)),
    ));
    let veil_color = if key.dark {
        Hsla::from(rgb(0xFFFFFF)).opacity(0.032)
    } else {
        Hsla::from(rgb(0xFFFFFF)).opacity(0.36)
    };
    defs.push_str(&format!(
        r#"<linearGradient id="veil" x1="0" y1="0" x2="{w}" y2="{}" gradientUnits="userSpaceOnUse">{}{}</linearGradient>"#,
        h * 0.55,
        stop(0.0, veil_color),
        stop(1.0, veil_color.opacity(0.0)),
    ));
    let arc_y = h * 0.34;
    let arc_ctrl = h * 0.16;
    let body = format!(
        r#"<rect width="{w}" height="{h}" fill="url(#sky)"/><rect width="{w}" height="{h}" fill="url(#bloom)"/><rect width="{w}" height="{h}" fill="url(#horizon-bloom)"/><path d="M 0 {arc_y} Q {} {arc_ctrl} {w} {} L {w} 0 L 0 0 Z" fill="url(#veil)"/>"#,
        w * 0.52,
        h * 0.24,
    );
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs>{defs}</defs>{body}</svg>"#
    )
}

fn raster(key: Key) -> Result<Arc<RenderImage>> {
    let scale = key.scale_f32();
    // Smooth gradients need no high-DPI oversampling; 0.5x physical saves 4x atlas memory.
    let render_scale = (scale * 0.5).clamp(0.5, 1.0);
    let physical_width = (key.width as f32 * render_scale).ceil() as u32;
    let physical_height = (key.height as f32 * render_scale).ceil() as u32;
    anyhow::ensure!(
        physical_width > 0
            && physical_height > 0
            && physical_width <= 8192
            && physical_height <= 8192
            && u64::from(physical_width) * u64::from(physical_height) <= 16 * 1024 * 1024,
        "material exceeds pixel budget"
    );
    let mut options = resvg::usvg::Options::default();
    options.image_href_resolver.resolve_data = Box::new(|_, _, _| None);
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = resvg::usvg::Tree::from_str(&svg(key), &options)?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(physical_width, physical_height)
        .ok_or_else(|| anyhow::anyhow!("material allocation failed"))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(render_scale, render_scale),
        &mut pixmap.as_mut(),
    );
    const BAYER_4X4: [[i16; 4]; 4] = [
        [-7, 1, -5, 3],
        [5, -3, 7, -1],
        [-4, 4, -6, 2],
        [8, 0, 6, -2],
    ];
    let pw = physical_width as usize;
    let mut data = pixmap.take();
    for (idx, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        if pixel[3] != 0 {
            let noise = BAYER_4X4[(idx / pw) & 3][(idx % pw) & 3];
            for c in 0..3 {
                let unpremul = (u32::from(pixel[c]) * 255 / u32::from(pixel[3])).min(255) as i16;
                pixel[c] = (unpremul + (noise >> 3)).clamp(0, 255) as u8;
            }
        }
        pixel.swap(0, 2);
    }
    let image = image::RgbaImage::from_raw(physical_width, physical_height, data)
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
