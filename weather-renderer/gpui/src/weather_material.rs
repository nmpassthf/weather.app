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
}
impl Material {
    fn key(self) -> &'static str {
        match self {
            Self::Shell => "weather-shell-material",
            Self::Hero { .. } => "weather-hero-material",
            Self::WeatherRing => "weather-icon-material",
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

/// One cached raster per mounted material. Replacement releases the old atlas
/// entry; theme/weather/resize/scale changes invalidate exactly this decoration.
pub(crate) fn layer(material: Material, palette: Palette) -> impl IntoElement {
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
            let cache = window.use_keyed_state(material.key(), cx, |_, _| Cache::default());
            cache.update(cx, |cache, _| {
                if let Some((old, image)) = &cache.image
                    && *old == key
                {
                    return Some(image.clone());
                }
                match raster(key) {
                    Ok(image) => {
                        if let Some((_, old)) = cache.image.replace((key, image.clone()))
                            && let Err(error) = window.drop_image(old)
                        {
                            eprintln!("weather material atlas release: {error}");
                        }
                        Some(image)
                    }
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
                &[(0.18, transparent_black()), (1., p.bg_deep.opacity(0.58))],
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
        Material::WeatherRing => {
            let c = w / 2.;
            let inner = w * 0.41;
            defs.push_str(&format!(r#"<radialGradient id="aura">{}{}{}</radialGradient><clipPath id="arc"><path d="M{} {}H{}V{}H{}Z"/></clipPath>"#,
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
    use super::{Key, Material, linear_endpoints, raster, svg};
    use crate::legacy_style::Palette;
    use weather_gui_core::presentation::weather::WeatherAtmosphere;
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
