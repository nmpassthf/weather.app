//! Organic atmospheric sky wash and soft alpha-contour glow for weather artwork.
//! Cached offscreen per geometry/theme/atmosphere with deterministic GPU atlas release.
use crate::style::Palette;
use gpui_kit::{prelude::*, *};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Material {
    /// Soft upper-sky radial light bloom that adapts to weather condition and theme.
    Atmosphere,
    /// Weather illustration with subtle alpha-contour ambient drop shadow.
    WeatherIcon { asset: &'static str },
}

impl Material {
    fn key(self) -> &'static str {
        match self {
            Self::Atmosphere => "weather-sky-atmosphere",
            Self::WeatherIcon { .. } => "weather-hero-icon",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    material: Material,
    width: u32,
    height: u32,
    scale_centi: u32,
    sky_top: Hsla,
    sky_glow: Hsla,
    weather_accent: Hsla,
    dark: bool,
}

impl Key {
    fn new(material: Material, width: f32, height: f32, scale: f32, p: Palette) -> Self {
        // Quantize container dimensions slightly for Atmosphere so live window resizing
        // stays silky-smooth without re-rasterizing on every single sub-pixel step.
        let (qw, qh) = match material {
            Material::Atmosphere => (
                ((width / 16.).ceil() as u32 * 16).max(16),
                ((height / 16.).ceil() as u32 * 16).max(16),
            ),
            Material::WeatherIcon { .. } => (width.ceil() as u32, height.ceil() as u32),
        };
        Self {
            material,
            width: qw,
            height: qh,
            scale_centi: (scale * 100.).round() as u32,
            sky_top: p.sky_top,
            sky_glow: p.sky_glow,
            weather_accent: p.weather_accent,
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

pub(crate) fn layer(material: Material, palette: Palette) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            if width <= 0. || height <= 0. {
                return None;
            }
            let key = Key::new(material, width, height, window.scale_factor(), palette);
            let cache = window.use_keyed_state(material.key(), cx, Cache::new);
            cache.update(cx, |cache, _| {
                match cache.get(key, |image| release_image(window, image)) {
                    Ok(image) => Some(image),
                    Err(error) => {
                        eprintln!("weather material {}: {error}", material.key());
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
                eprintln!("weather material paint: {error}");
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
    let body = match key.material {
        Material::Atmosphere => {
            defs.push_str(&format!(
                r#"<linearGradient id="sky" x1="0" y1="0" x2="0" y2="{h}" gradientUnits="userSpaceOnUse">{}{}{}</linearGradient>"#,
                stop(0.0, key.sky_top),
                stop(0.48, key.sky_top.opacity(key.sky_top.a * 0.32)),
                stop(1.0, key.sky_top.opacity(0.0)),
            ));
            let cx = w * 0.76;
            let cy = h * 0.14;
            let r = w.max(h) * 0.62;
            defs.push_str(&format!(
                r#"<radialGradient id="bloom" cx="{cx}" cy="{cy}" r="{r}" gradientUnits="userSpaceOnUse">{}{}{}</radialGradient>"#,
                stop(0.0, key.sky_glow),
                stop(0.55, key.sky_glow.opacity(key.sky_glow.a * 0.35)),
                stop(1.0, key.sky_glow.opacity(0.0)),
            ));
            format!(
                r#"<rect width="{w}" height="{h}" fill="url(#sky)"/><rect width="{w}" height="{h}" fill="url(#bloom)"/>"#
            )
        }
        Material::WeatherIcon { asset } => {
            let side = (w - 96.).max(16.);
            let source = crate::assets::Assets
                .load(asset)
                .expect("embedded weather asset")
                .expect("registered weather asset");
            let source = std::str::from_utf8(&source).expect("weather SVG is UTF-8");
            let source = source.replacen(
                "<svg",
                &format!(r#"<svg x="48" y="42" width="{side}" height="{side}""#),
                1,
            );
            let shadow_alpha = if key.dark { 0.28 } else { 0.20 };
            defs.push_str(&format!(
                r#"<filter id="icon-glow" filterUnits="userSpaceOnUse" x="0" y="0" width="{w}" height="{h}" color-interpolation-filters="sRGB"><feGaussianBlur in="SourceAlpha" stdDeviation="16"/><feOffset dy="10" result="blur"/><feFlood flood-color="{}" flood-opacity="{}"/><feComposite in2="blur" operator="in"/><feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge></filter>"#,
                css_rgb(key.weather_accent),
                key.weather_accent.a * shadow_alpha
            ));
            format!(r#"<g filter="url(#icon-glow)">{source}</g>"#)
        }
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs>{defs}</defs>{body}</svg>"#
    )
}

fn raster(key: Key) -> Result<Arc<RenderImage>> {
    let scale = key.scale_f32();
    let render_scale = match key.material {
        // Smooth gradients need no high-DPI oversampling; 0.5x physical saves 4x atlas memory.
        Material::Atmosphere => (scale * 0.5).clamp(0.5, 1.0),
        Material::WeatherIcon { .. } => scale,
    };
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
    let mut data = pixmap.take();
    for pixel in data.as_chunks_mut::<4>().0 {
        if pixel[3] != 0 {
            for c in 0..3 {
                pixel[c] = (u32::from(pixel[c]) * 255 / u32::from(pixel[3])).min(255) as u8;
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
    use super::{Cache, Key, Material, raster};
    use crate::style::Palette;
    use weather_gui_core::presentation::weather::{WeatherAtmosphere, weather_asset};

    #[test]
    fn atmosphere_and_hero_icons_rasterize_cleanly_across_themes_and_conditions() {
        for dark in [false, true] {
            for (desc, atmo) in [
                ("晴", WeatherAtmosphere::Clear),
                ("多云", WeatherAtmosphere::Cloudy),
                ("小雨", WeatherAtmosphere::Rain),
                ("雷阵雨", WeatherAtmosphere::Storm),
                ("小雪", WeatherAtmosphere::Snow),
                ("雾", WeatherAtmosphere::Fog),
            ] {
                let p = Palette::new(dark, atmo);
                let sky = raster(Key::new(Material::Atmosphere, 640., 360., 2., p)).unwrap();
                assert!(
                    sky.as_bytes(0)
                        .unwrap()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|px| px[3] > 0)
                );

                let icon = raster(Key::new(
                    Material::WeatherIcon {
                        asset: weather_asset(Some(desc)),
                    },
                    220.,
                    220.,
                    2.,
                    p,
                ))
                .unwrap();
                assert!(
                    icon.as_bytes(0)
                        .unwrap()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|px| px[3] == 255)
                );
            }
        }
    }

    #[test]
    fn cache_releases_previous_atlas_entry_on_replacement_and_unmount() {
        let p_clear = Palette::new(false, WeatherAtmosphere::Clear);
        let p_rain = Palette::new(false, WeatherAtmosphere::Rain);
        let k1 = Key::new(Material::Atmosphere, 400., 300., 2., p_clear);
        let k2 = Key::new(Material::Atmosphere, 400., 300., 2., p_rain);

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
