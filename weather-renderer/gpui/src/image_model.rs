//! Resource decode runs only in the bridge's owned blocking task.
use gpui_kit::RenderImage;
use image::{AnimationDecoder, ImageDecoder, ImageFormat};
use std::{collections::VecDeque, io::Cursor, sync::Arc};
use weather_gui_core::ResourceBytes;

pub(crate) const MAX_ENCODED: usize = 8 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;
const MAX_PIXELS: u64 = 8 * 1024 * 1024;
const MAX_FRAMES: usize = 120;
const MAX_DECODED: usize = 64 * 1024 * 1024;
const MAX_CACHE: usize = 128 * 1024 * 1024;
#[derive(Clone, Debug)]
pub(crate) struct Picture {
    pub image: Arc<RenderImage>,
    pub bytes: usize,
    pub mime: String,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct ImageState {
    pub id: Option<String>,
    pub generation: u64,
    pub picture: Option<Picture>,
    pub error: Option<String>,
    pub loading: bool,
}
#[derive(Default)]
pub(crate) struct ImageCache(VecDeque<(String, Picture)>);
impl ImageCache {
    pub fn get(&mut self, id: &str) -> Option<Picture> {
        let i = self.0.iter().position(|(key, _)| key == id)?;
        let item = self.0.remove(i)?;
        let result = item.1.clone();
        self.0.push_back(item);
        Some(result)
    }
    pub fn insert(&mut self, id: String, picture: Picture) {
        self.0.retain(|(key, _)| key != &id);
        self.0.push_back((id, picture));
        while self.0.len() > 10 || self.0.iter().map(|(_, p)| p.bytes).sum::<usize>() > MAX_CACHE {
            self.0.pop_front();
        }
    }
}
fn budget(width: u32, height: u32) -> Result<usize, String> {
    let pixels = u64::from(width) * u64::from(height);
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE || pixels > MAX_PIXELS {
        return Err("图片尺寸超过解码预算".into());
    }
    Ok(pixels as usize * 4)
}
fn limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_DECODED as u64);
    limits
}
fn collect_frames<'a>(
    frames: image::Frames<'a>,
    frame_bytes: usize,
) -> Result<Vec<image::Frame>, String> {
    let mut frames = frames.into_iter();
    let mut output = Vec::new();
    // Reserve one decoder canvas and one intermediate canvas before requesting another frame.
    let cap = MAX_FRAMES.min(MAX_DECODED / frame_bytes).saturating_sub(2);
    loop {
        if output.len() >= cap {
            return Err("动画帧数或总解码内存超过预算".into());
        }
        let Some(frame) = frames.next() else {
            break;
        };
        let mut frame = frame.map_err(|e| e.to_string())?;
        if frame.buffer().as_raw().len() > frame_bytes {
            return Err("动画帧尺寸不一致".into());
        }
        // Zero-delay upstream frames must not spin the animation loop.
        if std::time::Duration::from(frame.delay()).is_zero() {
            frame = image::Frame::from_parts(
                frame.into_buffer(),
                0,
                0,
                image::Delay::from_numer_denom_ms(10, 1),
            );
        }
        output.push(frame);
    }
    if output.is_empty() {
        return Err("图片没有可显示帧".into());
    }
    Ok(output)
}
pub(crate) fn decode(resource: ResourceBytes) -> Result<Picture, String> {
    #[cfg(test)]
    tests::wait_for_decode_gate();
    if resource.bytes.len() > MAX_ENCODED || resource.bytes.is_empty() {
        return Err("图片编码大小超过预算或为空".into());
    }
    let mime = resource
        .content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let cursor = || Cursor::new(resource.bytes.as_slice());
    let mut frames = if mime == "image/svg+xml" {
        // No scripts, references, filters or embedded rasters; resolvers never access the filesystem/network.
        if resource.bytes.len() > 256 * 1024 {
            return Err("SVG 超过解析预算".into());
        }
        let text = std::str::from_utf8(&resource.bytes).map_err(|e| e.to_string())?;
        let lower = text.to_ascii_lowercase();
        if !lower.contains("<svg")
            || [
                "<!doctype",
                "<script",
                "href",
                "<filter",
                "<mask",
                "<pattern",
                "<animate",
                "<set",
                "<image",
                "<use",
            ]
            .iter()
            .any(|word| lower.contains(word))
        {
            return Err("SVG 包含不支持的引用、动画或复杂效果".into());
        }
        let document = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
        if document.descendants().filter(|n| n.is_element()).count() > 2048
            || document.descendants().filter(|n| n.is_element()).any(|n| {
                [
                    "filter",
                    "mask",
                    "pattern",
                    "image",
                    "use",
                    "script",
                    "animate",
                    "animateTransform",
                    "set",
                ]
                .contains(&n.tag_name().name())
                    || n.attributes().any(|a| a.name() == "href")
            })
        {
            return Err("SVG 节点或效果超过安全解析预算".into());
        }
        let mut options = resvg::usvg::Options::default();
        options.image_href_resolver.resolve_data = Box::new(|_, _, _| None);
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree =
            resvg::usvg::Tree::from_data(&resource.bytes, &options).map_err(|e| e.to_string())?;
        let size = tree.size().to_int_size();
        budget(size.width(), size.height())?;
        let mut pixmap =
            resvg::tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("SVG 分配失败")?;
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::identity(),
            &mut pixmap.as_mut(),
        );
        let mut data = pixmap.take();
        // tiny-skia is premultiplied RGBA; convert to straight before shared BGRA conversion.
        for pixel in data.as_chunks_mut::<4>().0 {
            if pixel[3] != 0 {
                for c in 0..3 {
                    pixel[c] = (u32::from(pixel[c]) * 255 / u32::from(pixel[3])).min(255) as u8;
                }
            }
        }
        vec![image::Frame::new(
            image::RgbaImage::from_raw(size.width(), size.height(), data).ok_or("SVG 像素无效")?,
        )]
    } else {
        let format = image::guess_format(&resource.bytes).map_err(|e| e.to_string())?;
        let expected = match format {
            ImageFormat::Png => "image/png",
            ImageFormat::Jpeg => "image/jpeg",
            ImageFormat::Gif => "image/gif",
            ImageFormat::WebP => "image/webp",
            _ => return Err("不支持的图片格式".into()),
        };
        if mime != expected {
            return Err("图片 MIME 与字节签名不一致".into());
        }
        let mut reader = image::ImageReader::with_format(cursor(), format);
        reader.limits(limits());
        let decoder = reader.into_decoder().map_err(|e| e.to_string())?;
        let (width, height) = decoder.dimensions();
        let frame_bytes = budget(width, height)?;
        // High bit-depth sources may need both their native buffer and RGBA output.
        if decoder.total_bytes().saturating_add(frame_bytes as u64) > MAX_DECODED as u64 {
            return Err("原生像素与转换缓冲超过解码预算".into());
        }
        drop(decoder);
        match format {
            ImageFormat::Gif => {
                let mut decoder =
                    image::codecs::gif::GifDecoder::new(cursor()).map_err(|e| e.to_string())?;
                decoder.set_limits(limits()).map_err(|e| e.to_string())?;
                collect_frames(decoder.into_frames(), frame_bytes)?
            }
            ImageFormat::WebP => {
                let mut decoder =
                    image::codecs::webp::WebPDecoder::new(cursor()).map_err(|e| e.to_string())?;
                decoder.set_limits(limits()).map_err(|e| e.to_string())?;
                if decoder.has_animation() {
                    collect_frames(decoder.into_frames(), frame_bytes)?
                } else {
                    vec![image::Frame::new(
                        image::DynamicImage::from_decoder(decoder)
                            .map_err(|e| e.to_string())?
                            .to_rgba8(),
                    )]
                }
            }
            ImageFormat::Png => {
                let mut decoder = image::codecs::png::PngDecoder::with_limits(cursor(), limits())
                    .map_err(|e| e.to_string())?;
                decoder.set_limits(limits()).map_err(|e| e.to_string())?;
                if decoder.is_apng().map_err(|e| e.to_string())? {
                    collect_frames(
                        decoder.apng().map_err(|e| e.to_string())?.into_frames(),
                        frame_bytes,
                    )?
                } else {
                    vec![image::Frame::new(
                        image::DynamicImage::from_decoder(decoder)
                            .map_err(|e| e.to_string())?
                            .to_rgba8(),
                    )]
                }
            }
            _ => {
                let mut reader = image::ImageReader::with_format(cursor(), format);
                reader.limits(limits());
                vec![image::Frame::new(
                    reader.decode().map_err(|e| e.to_string())?.to_rgba8(),
                )]
            }
        }
    };
    let bytes = frames.iter().map(|f| f.buffer().as_raw().len()).sum();
    for frame in &mut frames {
        for pixel in frame.buffer_mut().pixels_mut() {
            pixel.0.swap(0, 2);
        }
    }
    Ok(Picture {
        image: Arc::new(RenderImage::new(smallvec::SmallVec::from_vec(frames))),
        bytes,
        mime: resource.content_type,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) struct DecodeGate {
        pub started: tokio::sync::Notify,
        released: std::sync::Mutex<bool>,
        ready: std::sync::Condvar,
    }
    static DECODE_GATE: std::sync::Mutex<Option<Arc<DecodeGate>>> = std::sync::Mutex::new(None);
    pub(crate) fn arm_decode() -> Arc<DecodeGate> {
        let gate = Arc::new(DecodeGate {
            started: tokio::sync::Notify::new(),
            released: std::sync::Mutex::new(false),
            ready: std::sync::Condvar::new(),
        });
        *DECODE_GATE.lock().unwrap() = Some(gate.clone());
        gate
    }
    impl DecodeGate {
        pub fn release(&self) {
            *self.released.lock().unwrap() = true;
            self.ready.notify_one();
        }
    }
    pub(super) fn wait_for_decode_gate() {
        let gate = DECODE_GATE.lock().unwrap().take();
        if let Some(gate) = gate {
            gate.started.notify_one();
            let (_guard, timeout) = gate
                .ready
                .wait_timeout_while(
                    gate.released.lock().unwrap(),
                    std::time::Duration::from_secs(5),
                    |released| !*released,
                )
                .unwrap();
            assert!(!timeout.timed_out(), "production decoder gate not released");
        }
    }
    pub(crate) fn png() -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            2,
            2,
            image::Rgba([255, 0, 0, 255]),
        ))
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
        bytes.into_inner()
    }
    fn resource(bytes: Vec<u8>, mime: &str) -> ResourceBytes {
        ResourceBytes {
            bytes,
            content_type: mime.into(),
        }
    }
    #[test]
    fn five_formats_and_real_gif_frames() {
        for (format, mime) in [
            (ImageFormat::Png, "image/png"),
            (ImageFormat::Jpeg, "image/jpeg"),
            (ImageFormat::WebP, "image/webp"),
        ] {
            let mut bytes = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(image::RgbImage::new(2, 2))
                .write_to(&mut bytes, format)
                .unwrap();
            assert_eq!(
                decode(resource(bytes.into_inner(), mime))
                    .unwrap()
                    .image
                    .frame_count(),
                1
            );
        }
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2" fill="red"/></svg>"#;
        assert_eq!(
            decode(resource(svg.to_vec(), "image/svg+xml"))
                .unwrap()
                .bytes,
            16
        );
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
            for delay in [20, 80] {
                encoder
                    .encode_frame(image::Frame::from_parts(
                        image::RgbaImage::new(2, 2),
                        0,
                        0,
                        image::Delay::from_numer_denom_ms(delay, 1),
                    ))
                    .unwrap();
            }
        }
        let picture = decode(resource(bytes, "image/gif")).unwrap();
        assert_eq!(picture.image.frame_count(), 2);
        assert_eq!(
            std::time::Duration::from(picture.image.delay(1)).as_millis(),
            80
        );
    }
    // Offline synthetic RIFF: locked image encoder supplies VP8L; ANIM/ANMF
    // containers are constructed here (two opaque 2x2 canvases, no third-party art).
    pub(crate) fn animated_webp() -> Vec<u8> {
        fn chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
            let mut out = tag.to_vec();
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(data);
            if !data.len().is_multiple_of(2) {
                out.push(0);
            }
            out
        }
        let mut body = b"WEBP".to_vec();
        body.extend(chunk(b"VP8X", &[2, 0, 0, 0, 1, 0, 0, 1, 0, 0]));
        body.extend(chunk(b"ANIM", &[0; 6]));
        for (color, delay) in [([255, 0, 0, 255], 20u8), ([0, 255, 0, 255], 80)] {
            let mut encoded = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(2, 2, image::Rgba(color)))
                .write_to(&mut encoded, ImageFormat::WebP)
                .unwrap();
            let mut frame = vec![0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, delay, 0, 0, 2];
            frame.extend(&encoded.into_inner()[12..]);
            body.extend(chunk(b"ANMF", &frame));
        }
        let mut out = b"RIFF".to_vec();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }
    #[test]
    fn animated_webp_and_apng_decode_every_pixel_and_delay() {
        for (bytes, mime) in [
            (animated_webp(), "image/webp"),
            (
                include_bytes!("../tests/fixtures/two-frame.apng").to_vec(),
                "image/png",
            ),
        ] {
            let picture = decode(resource(bytes, mime)).unwrap();
            assert_eq!(picture.image.frame_count(), 2);
            assert_eq!(picture.bytes, 32);
            for (i, (pixel, delay)) in [([0, 0, 255, 255], 20), ([0, 255, 0, 255], 80)]
                .into_iter()
                .enumerate()
            {
                assert_eq!(picture.image.as_bytes(i).unwrap(), pixel.repeat(4));
                assert_eq!(
                    std::time::Duration::from(picture.image.delay(i)).as_millis(),
                    delay
                );
            }
        }
    }
    #[test]
    fn bad_header_truncation_mime_and_budget_reject() {
        assert!(decode(resource(vec![0; 10], "image/png")).is_err());
        assert!(decode(resource(png()[..20].to_vec(), "image/png")).is_err());
        assert!(
            decode(resource(png(), "image/jpeg"))
                .unwrap_err()
                .contains("MIME")
        );
        assert!(decode(resource(vec![0; MAX_ENCODED + 1], "image/png")).is_err());
        assert!(budget(4097, 1).is_err());
        assert!(budget(4096, 4096).is_err());
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="999999" height="999999"/>"#;
        assert!(decode(resource(svg.to_vec(), "image/svg+xml")).is_err());
    }
    #[test]
    fn lru_count_memory_and_viewer_strong_reference() {
        let picture = decode(resource(png(), "image/png")).unwrap();
        let held = picture.image.clone();
        let mut cache = ImageCache::default();
        for i in 0..11 {
            cache.insert(i.to_string(), picture.clone());
        }
        assert!(cache.get("0").is_none());
        assert!(cache.get("1").is_some());
        for i in 11..15 {
            let mut large = picture.clone();
            large.bytes = MAX_CACHE / 2;
            cache.insert(i.to_string(), large);
        }
        assert_eq!(cache.0.len(), 2);
        assert_eq!(held.frame_count(), 1);
    }
}
