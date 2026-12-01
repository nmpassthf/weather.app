//! Native, application-only weather decoration from the fixed Tauri CSS.
//! SVG supplies gradients/masks absent from GPUI Background, not a WebView.
//! Dimensions are CSS logical pixels; only the backing bitmap uses display scale.
use crate::legacy_style::{Palette, mix};
use gpui_kit::{prelude::*, *};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Material {
    Shell,
    Hero { compact: bool },
    WeatherRing,
    WeatherIcon { asset: &'static str },
}
impl Material {
    fn key(self) -> &'static str {
        match self {
            Self::Shell => "weather-shell-material",
            Self::Hero { .. } => "weather-hero-material",
            Self::WeatherRing => "weather-icon-material",
            Self::WeatherIcon { .. } => "weather-hero-icon",
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
struct Key {
    material: Material,
    width: f32,
    height: f32,
    scale: f32,
    palette: Palette,
}
#[derive(Default)]
struct Cache {
    image: Option<(Key, Arc<RenderImage>)>,
}

impl Cache {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // The listener owns neither this entity nor the window. GPUI runs it
        // after the keyed state loses its last reference. Closed windows are
        // ignored by on_release_in; their atlas teardown belongs to GPUI.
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
        // Keep the last valid image owned if rasterization fails.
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

/// One cached raster per mounted material. Replacement and unmount release the
/// atlas entry; theme/weather/resize/scale changes invalidate this decoration.
pub(crate) fn layer(material: Material, palette: Palette) -> impl IntoElement {
    // Theme colors tween in GPU styles; raster artwork uses the final palette
    // so changing text/background colors does not rerasterize it every frame.
    let palette = Palette {
        weather_accent: palette.weather_accent,
        weather_wash: palette.weather_wash,
        weather_line: palette.weather_line,
        ..Palette::new(
            palette.dark,
            weather_gui_core::presentation::weather::WeatherAtmosphere::Unknown,
        )
    };
    canvas(
        move |bounds, window, cx| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            if width <= 0. || height <= 0. {
                return None;
            }
            let key = Key {
                material,
                width,
                height,
                scale: window.scale_factor(),
                palette,
            };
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
            if let Some(image) = image {
                let corners = match material {
                    Material::Hero { compact } => Corners {
                        top_left: px(if compact { 24. } else { 30. }),
                        top_right: px(if compact { 24. } else { 30. }),
                        bottom_right: px(if compact { 24. } else { 30. }),
                        bottom_left: px(if compact { 8. } else { 10. }),
                    },
                    _ => Corners::all(px(0.)),
                };
                if let Err(error) = window.paint_image(bounds, bounds, corners, image, 0, false) {
                    eprintln!("weather material paint: {error}");
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

fn color(color: Hsla) -> String {
    let c: Rgba = color.into();
    format!(
        "rgb({:.6}%,{:.6}%,{:.6}%)",
        c.r * 100.,
        c.g * 100.,
        c.b * 100.
    )
}
fn stop(offset: f32, c: Hsla) -> String {
    format!(
        r#"<stop offset="{offset}" stop-color="{}" stop-opacity="{}"/>"#,
        color(c),
        c.a
    )
}
/// CSS linear-gradient uses the projected corner-to-corner length (magic corners).
fn linear_endpoints(width: f32, height: f32, degrees: f32) -> [f32; 4] {
    let angle = degrees.to_radians();
    let dx = angle.sin();
    let dy = -angle.cos();
    let half = (width * dx.abs() + height * dy.abs()) / 2.;
    [
        width / 2. - dx * half,
        height / 2. - dy * half,
        width / 2. + dx * half,
        height / 2. + dy * half,
    ]
}
fn linear(id: &str, width: f32, height: f32, degrees: f32, stops: &[(f32, Hsla)]) -> String {
    let [x1, y1, x2, y2] = linear_endpoints(width, height, degrees);
    format!(
        r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}">{}</linearGradient>"#,
        stops.iter().map(|(o, c)| stop(*o, *c)).collect::<String>()
    )
}
fn svg(material: Material, w: f32, h: f32, p: Palette) -> String {
    let mut defs = String::new();
    let body = match material {
        Material::Shell => {
            defs.push_str(&linear(
                "slope",
                w,
                h,
                112.,
                &[(0.18, p.bg_deep.opacity(0.)), (1., p.bg_deep.opacity(0.58))],
            ));
            defs.push_str(&format!(r#"<radialGradient id="wash" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="{}" gradientTransform="translate({} {}) scale(1 {})">{}{}</radialGradient>"#,
                w*0.68,w*0.82,h*0.10,h*0.54/(w*0.68),stop(0.,p.weather_wash),stop(0.72,p.weather_wash.opacity(0.))));
            let isobar: Hsla = rgb(if p.dark { 0xb5dfdb } else { 0x1f4f52 })
                .opacity(if p.dark { 0.055 } else { 0.07 })
                .into();
            defs.push_str(&format!(r#"<radialGradient id="isobars" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="76" spreadMethod="repeat" gradientTransform="translate({} {}) scale(1 {})">{}{}{}{}{}{}</radialGradient>"#,
                w*0.87,h*0.12,h*0.46/(w*0.72),stop(0.,isobar.opacity(0.)),stop(43./76.,isobar.opacity(0.)),stop(44./76.,isobar),stop(45./76.,isobar),stop(46./76.,isobar.opacity(0.)),stop(1.,isobar.opacity(0.))));
            defs.push_str(r#"<linearGradient id="fade" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="white"/><stop offset=".7" stop-color="white"/><stop offset="1" stop-color="white" stop-opacity="0"/></linearGradient><mask id="bottom-mask" maskContentUnits="objectBoundingBox"><rect width="1" height="1" fill="url(#fade)"/></mask>"#);
            format!(
                r#"<g mask="url(#bottom-mask)"><path d="M0 0H{w}V{h}H0Z" fill="url(#slope)"/><path d="M0 0H{w}V{h}H0Z" fill="url(#isobars)"/><path d="M0 0H{w}V{h}H0Z" fill="url(#wash)"/></g>"#
            )
        }
        Material::Hero { .. } => {
            defs.push_str(&linear(
                "hero",
                w,
                h,
                115.,
                &[
                    (0., mix(p.solid, p.weather_wash, 0.34)),
                    (0.52, p.solid),
                    (1., mix(p.solid, p.weather_wash, 0.56)),
                ],
            ));
            format!(
                r#"<path d="M0 0H{w}V{h}H0Z" fill="url(#hero)"/><ellipse cx="{}" cy="{}" rx="{}" ry="{}" transform="rotate(-8 {} {})" fill="none" stroke="{}" stroke-opacity="{}" stroke-width="1"/>"#,
                w * 0.80,
                h * 0.28,
                (w * 0.27 - 0.5).max(0.),
                (h * 0.60 - 0.5).max(0.),
                w * 0.80,
                h * 0.28,
                color(p.weather_line),
                p.weather_line.a * 0.5
            )
        }
        Material::WeatherIcon { asset } => {
            // CSS drop-shadow's blur length is Gaussian sigma, in logical px.
            // Three sigma of transparent padding plus the 18px downwards offset
            // keeps the filter outside the SVG viewport without resizing artwork.
            let side = w - 144.;
            let source = crate::assets::Assets
                .load(asset)
                .expect("embedded weather asset")
                .expect("registered weather asset");
            let source = std::str::from_utf8(&source).expect("weather SVG is UTF-8");
            let source = source.replacen(
                "<svg",
                &format!(r#"<svg x="72" y="72" width="{side}" height="{side}""#),
                1,
            );
            defs.push_str(&format!(r#"<filter id="hero-icon-shadow" filterUnits="userSpaceOnUse" x="0" y="0" width="{w}" height="{h}" color-interpolation-filters="sRGB"><feGaussianBlur in="SourceAlpha" stdDeviation="24"/><feOffset dy="18" result="blur"/><feFlood flood-color="{}" flood-opacity="{}"/><feComposite in2="blur" operator="in"/><feMerge><feMergeNode/><feMergeNode in="SourceGraphic"/></feMerge></filter>"#, color(p.weather_accent), p.weather_accent.a * 0.22));
            format!(r#"<g filter="url(#hero-icon-shadow)">{source}</g>"#)
        }
        Material::WeatherRing => {
            let c = w / 2.;
            let inner = w * 0.41;
            // 3e9ba8c styles.css:266: 9% inset, 1px border; background-origin
            // is padding-box. The centered circle's farthest corner is the
            // half-diagonal of that square, not the circular clip radius.
            let aura_radius = (inner - 1.).max(0.) * std::f32::consts::SQRT_2;
            defs.push_str(&format!(r#"<radialGradient id="aura" gradientUnits="userSpaceOnUse" cx="{c}" cy="{c}" r="{aura_radius}">{}{}{}</radialGradient><clipPath id="arc"><path d="M{} {}H{}V{}H{}Z"/></clipPath>"#,
                stop(0.,p.weather_wash.opacity(0.9)),stop(0.45,p.weather_wash.opacity(0.9)),stop(0.72,p.weather_wash.opacity(0.)), -w*0.01,-h*0.01,w*0.6122,h*1.01,-w*0.01));
            format!(
                r#"<circle cx="{c}" cy="{c}" r="{inner}" fill="url(#aura)"/><circle cx="{c}" cy="{c}" r="{}" fill="none" stroke="{}" stroke-opacity="{}" stroke-width="10"/><circle cx="{c}" cy="{c}" r="{}" fill="none" stroke="{}" stroke-opacity="{}" stroke-width="1"/><g transform="rotate(24 {c} {c})"><circle cx="{c}" cy="{c}" r="{}" clip-path="url(#arc)" fill="none" stroke="{}" stroke-opacity="{}" stroke-width="1"/></g>"#,
                (inner - 5.).max(0.),
                color(p.weather_wash),
                p.weather_wash.a * 0.38,
                (inner - 0.5).max(0.),
                color(p.weather_line),
                p.weather_line.a,
                (w * 0.51 - 0.5).max(0.),
                color(p.weather_line),
                p.weather_line.a * 0.64
            )
        }
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><defs>{defs}</defs>{body}</svg>"#
    )
}
fn raster(key: Key) -> Result<Arc<RenderImage>> {
    let physical_width = (key.width * key.scale).ceil() as u32;
    let physical_height = (key.height * key.scale).ceil() as u32;
    // Own generated artwork only. Never feed external resources into this path.
    anyhow::ensure!(
        physical_width > 0
            && physical_height > 0
            && physical_width <= 8192
            && physical_height <= 8192
            && u64::from(physical_width) * u64::from(physical_height) <= 32 * 1024 * 1024,
        "material exceeds 32M pixel budget"
    );
    let mut options = resvg::usvg::Options::default();
    options.image_href_resolver.resolve_data = Box::new(|_, _, _| None);
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = resvg::usvg::Tree::from_str(
        &svg(key.material, key.width, key.height, key.palette),
        &options,
    )?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(physical_width, physical_height)
        .ok_or_else(|| anyhow::anyhow!("material allocation failed"))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(key.scale, key.scale),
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
    use super::{Cache, Key, Material, linear_endpoints, raster, svg};
    use crate::legacy_style::Palette;
    use weather_gui_core::presentation::weather::WeatherAtmosphere;

    #[test]
    fn hero_icon_raster_uses_asset_alpha_not_rectangular_bounds() {
        use gpui_kit::Rgba;
        for (description, side, scale, dark) in [
            ("晴", 180., 1., false),
            ("晴", 180., 2., true),
            ("晴", 91.84, 1.5, false),
            ("多云", 180.4, 2., true),
            ("小雨", 180., 1., false),
            ("雷阵雨", 180., 1., true),
            ("小雪", 180., 1., false),
            ("雾", 180., 1., true),
            ("未知", 180., 1., false),
        ] {
            let asset = weather_gui_core::presentation::weather::weather_asset(Some(description));
            let palette = Palette::new(
                dark,
                weather_gui_core::presentation::weather::weather_atmosphere(Some(description)),
            );
            let key = Key {
                material: Material::WeatherIcon { asset },
                width: side + 144.,
                height: side + 162.,
                scale,
                palette,
            };
            let rendered = raster(key).unwrap();
            let mut unshadowed = key;
            unshadowed.palette.weather_accent = palette.weather_accent.opacity(0.);
            let original = raster(unshadowed).unwrap();
            let pixels = rendered.as_bytes(0).unwrap();
            let source = original.as_bytes(0).unwrap();
            let w = (key.width * scale).ceil() as usize;
            let h = (key.height * scale).ceil() as usize;
            assert_eq!(pixels.len(), w * h * 4);
            let tint: Rgba = palette.weather_accent.into();
            let mut shadow_pixels = 0;
            let mut opaque_pixels = 0;
            let mut upper_alpha = 0u64;
            let mut lower_alpha = 0u64;
            for y in 0..h {
                for x in 0..w {
                    let i = (y * w + x) * 4;
                    let a = pixels[i + 3];
                    let original_alpha = source[i + 3];
                    if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                        assert!(a <= 1, "filter padding must include visible falloff");
                    }
                    assert!(a >= original_alpha, "shadow must not erase artwork");
                    if original_alpha == 255 {
                        opaque_pixels += 1;
                        assert_eq!(&pixels[i..i + 4], &source[i..i + 4]);
                    }
                    if original_alpha == 0 && a > 0 {
                        shadow_pixels += 1;
                        assert!(a <= 57, "shadow cannot exceed the CSS 22% opacity");
                        if a > 20 {
                            // The renderer stores straight BGRA; low-alpha quantization
                            // is bounded by one premultiplied channel step.
                            for (channel, expected) in
                                [tint.b, tint.g, tint.r].into_iter().enumerate()
                            {
                                assert!(
                                    (pixels[i + channel] as f32 / 255. - expected).abs() < 0.055
                                );
                            }
                        }
                    }
                    if y < (72. * scale) as usize {
                        upper_alpha += u64::from(a);
                    }
                    if y >= ((72. + side) * scale).ceil() as usize {
                        lower_alpha += u64::from(a);
                    }
                }
            }
            assert!(opaque_pixels > 100 && shadow_pixels > 1000);
            assert!(
                lower_alpha > upper_alpha,
                "18px downward shadow extends below image"
            );
            assert_eq!(pixels[3], 0);
            assert_eq!(pixels[(w * h - 1) * 4 + 3], 0);
            // A transparent corner of the source viewport must not cast a box.
            let corner = (((74. * scale) as usize) * w + (74. * scale) as usize) * 4;
            assert_eq!(source[corner + 3], 0);
            assert!(pixels[corner + 3] < 8, "alpha contour, not a rectangle");
        }
    }

    #[test]
    fn hero_icon_cache_releases_on_asset_theme_dpi_change_and_unmount() {
        let mut key = Key {
            material: Material::WeatherIcon {
                asset: "assets/weather/clear.svg",
            },
            width: 324.,
            height: 342.,
            scale: 1.,
            palette: Palette::new(false, WeatherAtmosphere::Clear),
        };
        let mut cache = Cache::default();
        let mut releases = Vec::new();
        let first = cache.get(key, |image| releases.push(image.id)).unwrap();
        assert_eq!(
            first.id,
            cache.get(key, |image| releases.push(image.id)).unwrap().id
        );
        assert!(releases.is_empty());
        key.material = Material::WeatherIcon {
            asset: "assets/weather/rain.svg",
        };
        let second = cache.get(key, |image| releases.push(image.id)).unwrap();
        assert_eq!(releases, [first.id]);
        key.palette = Palette::new(true, WeatherAtmosphere::Rain);
        let third = cache.get(key, |image| releases.push(image.id)).unwrap();
        assert_eq!(releases, [first.id, second.id]);
        key.scale = 2.;
        let fourth = cache.get(key, |image| releases.push(image.id)).unwrap();
        key.width += 1.;
        key.height += 1.;
        let fifth = cache.get(key, |image| releases.push(image.id)).unwrap();
        assert_eq!(releases, [first.id, second.id, third.id, fourth.id]);
        assert!(
            cache
                .get(
                    Key {
                        width: 100000.,
                        ..key
                    },
                    |image| releases.push(image.id)
                )
                .is_err()
        );
        assert_eq!(cache.image.as_ref().unwrap().1.id, fifth.id);
        assert_eq!(releases, [first.id, second.id, third.id, fourth.id]);
        cache.release(|image| releases.push(image.id));
        cache.release(|image| releases.push(image.id));
        assert_eq!(
            releases,
            [first.id, second.id, third.id, fourth.id, fifth.id]
        );
        assert!(cache.image.is_none());
        let remounted = cache.get(key, |image| releases.push(image.id)).unwrap();
        assert_ne!(remounted.id, fifth.id);
        cache.release(|image| releases.push(image.id));
        assert_eq!(releases.last(), Some(&remounted.id));
        assert!(first.as_bytes(0).is_some() && fifth.as_bytes(0).is_some());
    }

    // CPU-only: exercise the production owner with real RenderImages. The sink
    // records explicit atlas-release requests, not Arc drops or native GPU work.
    #[test]
    fn cache_replacement_unmount_and_remount_release_each_image_once() {
        for material in [
            Material::Shell,
            Material::Hero { compact: false },
            Material::WeatherRing,
        ] {
            let key = Key {
                material,
                width: 24.,
                height: 24.,
                scale: 1.,
                palette: Palette::new(false, WeatherAtmosphere::Clear),
            };
            let mut released = Vec::new();
            let mut cache = Cache::default();
            cache.release(|image| released.push(image.id));
            let first = cache.get(key, |image| released.push(image.id)).unwrap();
            let hit = cache.get(key, |image| released.push(image.id)).unwrap();
            assert_eq!(first.id, hit.id);
            assert!(released.is_empty());

            let changed = Key { scale: 2., ..key };
            let second = cache.get(changed, |image| released.push(image.id)).unwrap();
            assert_ne!(first.id, second.id);
            assert_eq!(released, [first.id]);
            cache.release(|image| released.push(image.id));
            cache.release(|image| released.push(image.id));
            assert!(cache.image.is_none());
            assert_eq!(released, [first.id, second.id]);
            drop(cache);

            let mut remounted = Cache::default();
            let third = remounted
                .get(changed, |image| released.push(image.id))
                .unwrap();
            assert_ne!(third.id, first.id);
            assert_ne!(third.id, second.id);
            remounted.release(|image| released.push(image.id));
            remounted.release(|image| released.push(image.id));
            assert_eq!(released, [first.id, second.id, third.id]);
            // Paint-time clones intentionally survive cleanup: Arc lifetime
            // must not be used as the signal to return an atlas allocation.
            assert!(first.as_bytes(0).is_some());
            assert!(second.as_bytes(0).is_some());
        }
    }

    #[test]
    fn cache_failed_replacement_keeps_image_owned_until_release() {
        let key = Key {
            material: Material::Shell,
            width: 24.,
            height: 24.,
            scale: 1.,
            palette: Palette::new(false, WeatherAtmosphere::Clear),
        };
        let mut cache = Cache::default();
        let mut released = Vec::new();
        let image = cache.get(key, |image| released.push(image.id)).unwrap();
        assert!(
            cache
                .get(
                    Key {
                        width: 100000.,
                        ..key
                    },
                    |image| released.push(image.id)
                )
                .is_err()
        );
        assert!(released.is_empty());
        assert_eq!(cache.image.as_ref().unwrap().1.id, image.id);
        let hit = cache.get(key, |image| released.push(image.id)).unwrap();
        assert_eq!(hit.id, image.id);
        cache.release(|image| released.push(image.id));
        cache.release(|image| released.push(image.id));
        assert_eq!(released, [image.id]);
    }
    #[test]
    fn css_gradient_projection_retains_three_stops_and_magic_corners() {
        let p = Palette::new(false, WeatherAtmosphere::Rain);
        let s = svg(Material::Hero { compact: false }, 800., 320., p);
        let doc = roxmltree::Document::parse(&s).unwrap();
        let stops: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("stop"))
            .map(|n| n.attribute("offset").unwrap())
            .collect();
        assert_eq!(stops, ["0", "0.52", "1"]);
        let [x1, y1, x2, y2] = linear_endpoints(800., 320., 115.);
        assert!((x1 + x2 - 800.).abs() < 0.001 && (y1 + y2 - 320.).abs() < 0.001);
        assert!(x1 < x2 && y1 < y2);
        assert!(doc.descendants().any(|n| n.has_tag_name("ellipse")
            && n.attribute("transform").unwrap().starts_with("rotate(-8")));
    }
    #[test]
    fn production_materials_rasterize_offscreen_in_both_themes_and_scales() {
        for dark in [false, true] {
            for material in [
                Material::Shell,
                Material::Hero { compact: false },
                Material::WeatherRing,
            ] {
                for scale in [1., 2.] {
                    let image = raster(Key {
                        material,
                        width: 240.,
                        height: 160.,
                        scale,
                        palette: Palette::new(dark, WeatherAtmosphere::Rain),
                    })
                    .unwrap();
                    assert_eq!(image.size(0).width, ((240. * scale) as u32).into());
                    assert!(
                        image
                            .as_bytes(0)
                            .unwrap()
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|p| p[3] > 0)
                    );
                }
            }
        }
    }
    #[test]
    fn shell_slope_midpoint_preserves_bg_deep_rgb() {
        for dark in [false, true] {
            for scale in [1., 2.] {
                let palette = Palette::new(dark, WeatherAtmosphere::Rain);
                let image = raster(Key {
                    material: Material::Shell,
                    width: 200.,
                    height: 160.,
                    scale,
                    palette,
                })
                .unwrap();
                // This midpoint is outside wash/isobars and above mask fade.
                let width = (200. * scale) as usize;
                let offset = ((80. * scale) as usize * width + (100. * scale) as usize) * 4;
                let bytes = image.as_bytes(0).unwrap();
                let pixel = &bytes[offset..offset + 4];
                let expected: gpui_kit::Rgba = palette.bg_deep.into();
                assert!((55..=61).contains(&pixel[3]), "{pixel:?}");
                // raster returns straight BGRA; allow quantized unpremultiplication.
                for (actual, channel) in pixel[..3].iter().zip([expected.b, expected.g, expected.r])
                {
                    assert!(
                        (*actual as f32 - channel * 255.).abs() <= 5.,
                        "dark={dark}, scale={scale}, pixel={pixel:?}, channel={channel}"
                    );
                }
            }
        }
    }
    #[test]
    fn weather_ring_aura_uses_padding_box_farthest_corner_and_keeps_clip() {
        // Production square sizes: compact, clamp minimum, intermediate, maximum.
        for size in [112., 145., 200., 220.] {
            for scale in [1., 2.] {
                let palette = Palette::new(false, WeatherAtmosphere::Rain);
                let image = raster(Key {
                    material: Material::WeatherRing,
                    width: size,
                    height: size,
                    scale,
                    palette,
                })
                .unwrap();
                let bytes = image.as_bytes(0).unwrap();
                let width = (size * scale) as usize;
                let center = size / 2.;
                // Independent CSS construction: inset removes 18%, then borders
                // remove 2px from the background positioning box's side.
                let padding_side: f32 = size * (1. - 2. * 0.09) - 2.;
                let radius = (2. * (padding_side / 2.).powi(2)).sqrt();
                let clip_radius = size * 0.41;
                let sample = |distance: f32| {
                    let x = ((center + distance) * scale).floor() as usize;
                    let y = (center * scale).floor() as usize;
                    let dx = (x as f32 + 0.5) / scale - center;
                    let dy = (y as f32 + 0.5) / scale - center;
                    (bytes[(y * width + x) * 4 + 3], dx.hypot(dy))
                };
                for distance in [
                    0.,
                    radius * 0.45 - 2.,
                    radius * 0.45 + 2.,
                    radius * 0.60,
                    radius * 0.72 - 3.,
                    clip_radius - 3.,
                ] {
                    let (alpha, distance) = sample(distance);
                    let fade = ((0.72 - distance / radius) / (0.72 - 0.45)).clamp(0., 1.);
                    let aura = palette.weather_wash.a * 0.9 * fade;
                    // Preserve the existing 10px inset wash; samples avoid the
                    // 1px border and antialiased stroke boundaries.
                    let shadow = if distance > clip_radius - 10. {
                        palette.weather_wash.a * 0.38
                    } else {
                        0.
                    };
                    let expected = (aura + shadow * (1. - aura)) * 255.;
                    assert!(
                        (alpha as f32 - expected).abs() <= 2.,
                        "size={size}, scale={scale}, distance={distance}, alpha={alpha}, expected={expected}"
                    );
                }
                // 72% lies close to the circle's edge: its fill still clips to
                // that circle, with the original border and outer arc intact.
                assert!(sample(clip_radius - 0.5).0 >= 60);
                assert_eq!(sample(clip_radius + 2.).0, 0);
                assert_eq!(sample(radius * 0.72 + 2.).0, 0);
                // Check the exact CSS radius too: pixel quantization alone can
                // conceal accidentally including the 1px border in this box.
                let source = svg(Material::WeatherRing, size, size, palette);
                let doc = roxmltree::Document::parse(&source).unwrap();
                let aura = doc
                    .descendants()
                    .find(|node| node.attribute("id") == Some("aura"))
                    .unwrap();
                assert_eq!(aura.attribute("gradientUnits"), Some("userSpaceOnUse"));
                let actual_radius: f32 = aura.attribute("r").unwrap().parse().unwrap();
                assert!((actual_radius - radius).abs() < 0.001);
                let stops: Vec<_> = aura
                    .children()
                    .filter_map(|node| node.attribute("offset"))
                    .collect();
                assert_eq!(stops, ["0", "0.45", "0.72"]);
            }
        }
    }
    #[test]
    fn shell_mask_fades_to_transparent_and_cache_key_tracks_weather() {
        let key = Key {
            material: Material::Shell,
            width: 240.,
            height: 160.,
            scale: 1.,
            palette: Palette::new(false, WeatherAtmosphere::Clear),
        };
        let image = raster(key).unwrap();
        let bytes = image.as_bytes(0).unwrap();
        let top: u32 = bytes[..240 * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u32::from(p[3]))
            .sum();
        let bottom: u32 = bytes[159 * 240 * 4..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u32::from(p[3]))
            .sum();
        assert!(top > bottom * 10, "top={top}, bottom={bottom}");
        assert!(
            key != Key {
                palette: Palette::new(false, WeatherAtmosphere::Rain),
                ..key
            }
        );
        assert!(
            raster(Key {
                width: 100000.,
                ..key
            })
            .is_err()
        );
    }
}
