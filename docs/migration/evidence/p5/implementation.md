P5 resource implementation (native display and interaction NOT verified; Mac remains locked).

Production path: engine WeatherSnapshot radar/alert IDs -> bridge Image command -> GuiService::resource (existing validated chunks) -> owned spawn_blocking decode -> bounded LRU -> GPUI RenderImage viewer. No fabricated URLs. Download cancellation is signalled, blocking decode always joined. Cached/viewing images use Arc. Existing runtime/service/actualClosed ownership remains intact.

Formats: PNG/JPEG/GIF/WebP/SVG. GIF/WebP/APNG retain actual frames/delays; GPUI image element owns animation scheduling while rendered, respects reduced motion/inactive window. SVG restricted to 256 KiB, 2048 elements, no references/scripts/animations/filter/mask/pattern. Limits provisional pending real upstream sample confirmation: encoded 8 MiB, side 4096, pixels 8 Mi, frame cap at most 118 including two reserved working canvases within 64 MiB, cache 10 entries/128 MiB. Decoder limits applied before pixel decode; dimensions validated before canvas allocations.

Current limitations: native rendering, pointer/keyboard/focus, animation stop timing and VoiceOver remain unverified; no P5 theme/assets migration claimed. Cache accounts pixel buffers, excludes driver textures/allocator/parser overhead. Focus/pan/resize parity requires native acceptance. Real upstream sample calibration pending.
