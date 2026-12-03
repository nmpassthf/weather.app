# Weather Core — Third-Party Crate Dependencies

Independent inventory of external crates used by `weather-core/*` and `weather-schema`
(across Linux, macOS, and Windows targets, generated from `Cargo.lock`).
Run `weather.app daemon --about` or `weather.app tui --about` to inspect the active platform subset at runtime,
or view the **Core 依赖** tab under **设置 → 开源许可** in the GPUI desktop client.

Total unique Core external crates across supported platforms: **235**

| Crate | Version | License | Upstream |
| --- | --- | --- | --- |
| `ahash` | `0.8.12` | `MIT OR Apache-2.0` | <https://github.com/tkaitchuck/ahash> |
| `aho-corasick` | `1.1.5` | `Unlicense OR MIT` | <https://github.com/BurntSushi/aho-corasick> |
| `allocator-api2` | `0.2.21` | `MIT OR Apache-2.0` | <https://github.com/zakarumych/allocator-api2> |
| `anstream` | `1.0.0` | `MIT OR Apache-2.0` | <https://github.com/rust-cli/anstyle.git> |
| `anstyle` | `1.0.14` | `MIT OR Apache-2.0` | <https://github.com/rust-cli/anstyle.git> |
| `anstyle-parse` | `1.0.0` | `MIT OR Apache-2.0` | <https://github.com/rust-cli/anstyle.git> |
| `anstyle-query` | `1.1.5` | `MIT OR Apache-2.0` | <https://github.com/rust-cli/anstyle.git> |
| `anstyle-wincon` | `3.0.11` | `MIT OR Apache-2.0` | <https://github.com/rust-cli/anstyle.git> |
| `anyhow` | `1.0.104` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/anyhow> |
| `async-io` | `2.6.0` | `Apache-2.0 OR MIT` | <https://github.com/smol-rs/async-io> |
| `async-trait` | `0.1.92` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/async-trait> |
| `asynchronous-codec` | `0.7.0` | `MIT` | <https://github.com/mxinden/asynchronous-codec> |
| `atomic` | `0.6.1` | `Apache-2.0 OR MIT` | <https://github.com/Amanieu/atomic-rs> |
| `atomic-waker` | `1.1.2` | `Apache-2.0 OR MIT` | <https://github.com/smol-rs/atomic-waker> |
| `base64` | `0.22.1` | `MIT OR Apache-2.0` | <https://github.com/marshallpierce/rust-base64> |
| `base64` | `0.23.1` | `MIT OR Apache-2.0` | <https://github.com/marshallpierce/rust-base64> |
| `bitflags` | `2.13.2` | `MIT OR Apache-2.0` | <https://github.com/bitflags/bitflags> |
| `block-buffer` | `0.10.4` | `MIT OR Apache-2.0` | <https://github.com/RustCrypto/utils> |
| `bytemuck` | `1.25.2` | `Zlib OR Apache-2.0 OR MIT` | <https://github.com/Lokathor/bytemuck> |
| `bytemuck_derive` | `1.12.1` | `Zlib OR Apache-2.0 OR MIT` | <https://github.com/Lokathor/bytemuck> |
| `bytes` | `1.12.2` | `MIT` | <https://github.com/tokio-rs/bytes> |
| `cfg-if` | `1.0.5` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/cfg-if> |
| `chacha20` | `0.10.2` | `MIT OR Apache-2.0` | <https://github.com/RustCrypto/stream-ciphers> |
| `chrono` | `0.4.45` | `MIT OR Apache-2.0` | <https://github.com/chronotope/chrono> |
| `chrono-tz` | `0.10.4` | `MIT OR Apache-2.0` | <https://github.com/chronotope/chrono-tz> |
| `clap` | `4.5.61` | `MIT OR Apache-2.0` | <https://github.com/clap-rs/clap> |
| `clap_builder` | `4.5.61` | `MIT OR Apache-2.0` | <https://github.com/clap-rs/clap> |
| `clap_derive` | `4.5.61` | `MIT OR Apache-2.0` | <https://github.com/clap-rs/clap> |
| `clap_lex` | `1.1.2` | `MIT OR Apache-2.0` | <https://github.com/clap-rs/clap> |
| `colorchoice` | `1.0.5` | `MIT OR Apache-2.0` | <https://github.com/rust-cli/anstyle.git> |
| `concurrent-queue` | `2.5.0` | `Apache-2.0 OR MIT` | <https://github.com/smol-rs/concurrent-queue> |
| `const-random` | `0.1.18` | `MIT OR Apache-2.0` | <https://github.com/tkaitchuck/constrandom> |
| `const-random-macro` | `0.1.16` | `MIT OR Apache-2.0` | <https://github.com/tkaitchuck/constrandom> |
| `core-foundation` | `0.10.1` | `MIT OR Apache-2.0` | <https://github.com/servo/core-foundation-rs> |
| `core-foundation-sys` | `0.8.7` | `MIT OR Apache-2.0` | <https://github.com/servo/core-foundation-rs> |
| `cpufeatures` | `0.2.17` | `MIT OR Apache-2.0` | <https://github.com/RustCrypto/utils> |
| `cpufeatures` | `0.3.1` | `MIT OR Apache-2.0` | <https://github.com/RustCrypto/utils> |
| `crossbeam-queue` | `0.3.14` | `MIT OR Apache-2.0` | <https://github.com/crossbeam-rs/crossbeam> |
| `crossbeam-utils` | `0.8.23` | `MIT OR Apache-2.0` | <https://github.com/crossbeam-rs/crossbeam> |
| `crunchy` | `0.2.4` | `MIT` | <https://github.com/eira-fransham/crunchy> |
| `crypto-common` | `0.1.7` | `MIT OR Apache-2.0` | <https://github.com/RustCrypto/traits> |
| `digest` | `0.10.7` | `MIT OR Apache-2.0` | <https://github.com/RustCrypto/traits> |
| `displaydoc` | `0.2.7` | `MIT OR Apache-2.0` | <https://github.com/yaahc/displaydoc> |
| `either` | `1.19.0` | `MIT OR Apache-2.0` | <https://github.com/rayon-rs/either> |
| `equivalent` | `1.0.3` | `Apache-2.0 OR MIT` | <https://github.com/indexmap-rs/equivalent> |
| `errno` | `0.3.15` | `MIT OR Apache-2.0` | <https://github.com/lambda-fairy/rust-errno> |
| `fallible-iterator` | `0.3.0` | `MIT OR Apache-2.0` | <https://github.com/sfackler/rust-fallible-iterator> |
| `fallible-streaming-iterator` | `0.1.9` | `MIT OR Apache-2.0` | <https://github.com/sfackler/fallible-streaming-iterator> |
| `fastrand` | `2.5.0` | `Apache-2.0 OR MIT` | <https://github.com/smol-rs/fastrand> |
| `fnv` | `1.0.7` | `Apache-2.0  OR  MIT` | <https://github.com/servo/rust-fnv> |
| `foldhash` | `0.2.0` | `Zlib` | <https://github.com/orlp/foldhash> |
| `form_urlencoded` | `1.2.2` | `MIT OR Apache-2.0` | <https://github.com/servo/rust-url> |
| `fs2` | `0.4.3` | `MIT OR Apache-2.0` | <https://github.com/danburkert/fs2-rs> |
| `futures` | `0.3.34` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/futures-rs> |
| `futures-channel` | `0.3.34` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/futures-rs> |
| `futures-core` | `0.3.34` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/futures-rs> |
| `futures-executor` | `0.3.34` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/futures-rs> |
| `futures-io` | `0.3.34` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/futures-rs> |
| `futures-lite` | `2.6.1` | `Apache-2.0 OR MIT` | <https://github.com/smol-rs/futures-lite> |
| `futures-macro` | `0.3.34` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/futures-rs> |
| `futures-sink` | `0.3.34` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/futures-rs> |
| `futures-task` | `0.3.34` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/futures-rs> |
| `futures-util` | `0.3.34` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/futures-rs> |
| `generic-array` | `0.14.7` | `MIT` | <https://github.com/fizyk20/generic-array.git> |
| `getrandom` | `0.2.17` | `MIT OR Apache-2.0` | <https://github.com/rust-random/getrandom> |
| `getrandom` | `0.3.4` | `MIT OR Apache-2.0` | <https://github.com/rust-random/getrandom> |
| `getrandom` | `0.4.3` | `MIT OR Apache-2.0` | <https://github.com/rust-random/getrandom> |
| `h2` | `0.4.20` | `MIT` | <https://github.com/hyperium/h2> |
| `hashbrown` | `0.14.5` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/hashbrown> |
| `hashbrown` | `0.17.1` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/hashbrown> |
| `hashlink` | `0.9.1` | `MIT OR Apache-2.0` | <https://github.com/kyren/hashlink> |
| `heck` | `0.5.0` | `MIT OR Apache-2.0` | <https://github.com/withoutboats/heck> |
| `hex` | `0.4.3` | `MIT OR Apache-2.0` | <https://github.com/KokaKiwi/rust-hex> |
| `hmac` | `0.12.1` | `MIT OR Apache-2.0` | <https://github.com/RustCrypto/MACs> |
| `http` | `1.5.0` | `MIT OR Apache-2.0` | <https://github.com/hyperium/http> |
| `http-body` | `1.1.0` | `MIT` | <https://github.com/hyperium/http-body> |
| `http-body-util` | `0.1.5` | `MIT` | <https://github.com/hyperium/http-body> |
| `httparse` | `1.10.1` | `MIT OR Apache-2.0` | <https://github.com/seanmonstar/httparse> |
| `hyper` | `1.12.0` | `MIT` | <https://github.com/hyperium/hyper> |
| `hyper-rustls` | `0.27.10` | `Apache-2.0 OR ISC OR MIT` | <https://github.com/rustls/hyper-rustls> |
| `hyper-util` | `0.1.21` | `MIT` | <https://github.com/hyperium/hyper-util> |
| `iana-time-zone` | `0.1.65` | `MIT OR Apache-2.0` | <https://github.com/strawlab/iana-time-zone> |
| `icu_collections` | `2.4.0` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `icu_locale_core` | `2.4.0` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `icu_normalizer` | `2.4.0` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `icu_normalizer_data` | `2.4.0` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `icu_properties` | `2.4.0` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `icu_properties_data` | `2.4.0` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `icu_provider` | `2.4.0` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `idna` | `1.1.0` | `MIT OR Apache-2.0` | <https://github.com/servo/rust-url/> |
| `idna_adapter` | `1.2.2` | `Apache-2.0 OR MIT` | <https://github.com/hsivonen/idna_adapter> |
| `indexmap` | `2.14.2` | `Apache-2.0 OR MIT` | <https://github.com/indexmap-rs/indexmap> |
| `ipnet` | `2.12.2` | `MIT OR Apache-2.0` | <https://github.com/krisprice/ipnet> |
| `is_terminal_polyfill` | `1.70.2` | `MIT OR Apache-2.0` | <https://github.com/polyfill-rs/is_terminal_polyfill> |
| `itertools` | `0.15.0` | `MIT OR Apache-2.0` | <https://github.com/rust-itertools/itertools> |
| `itoa` | `1.0.19` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/itoa> |
| `libc` | `0.2.191` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/libc> |
| `libm` | `0.2.16` | `MIT` | <https://github.com/rust-lang/compiler-builtins> |
| `libsqlite3-sys` | `0.30.1` | `MIT` | <https://github.com/rusqlite/rusqlite> |
| `linux-raw-sys` | `0.12.1` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | <https://github.com/sunfishcode/linux-raw-sys> |
| `litemap` | `0.8.3` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `lock_api` | `0.4.14` | `MIT OR Apache-2.0` | <https://github.com/Amanieu/parking_lot> |
| `log` | `0.4.35` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/log> |
| `lru-slab` | `0.1.3` | `MIT OR Apache-2.0 OR Zlib` | <https://github.com/Ralith/lru-slab> |
| `memchr` | `2.8.3` | `Unlicense OR MIT` | <https://github.com/BurntSushi/memchr> |
| `mio` | `1.2.5` | `MIT` | <https://github.com/tokio-rs/mio> |
| `num-traits` | `0.2.19` | `MIT OR Apache-2.0` | <https://github.com/rust-num/num-traits> |
| `once_cell` | `1.21.4` | `MIT OR Apache-2.0` | <https://github.com/matklad/once_cell> |
| `once_cell_polyfill` | `1.70.2` | `MIT OR Apache-2.0` | <https://github.com/polyfill-rs/once_cell_polyfill> |
| `openssl-probe` | `0.2.2` | `MIT OR Apache-2.0` | <https://github.com/rustls/openssl-probe> |
| `parking` | `2.2.1` | `Apache-2.0 OR MIT` | <https://github.com/smol-rs/parking> |
| `parking_lot` | `0.12.5` | `MIT OR Apache-2.0` | <https://github.com/Amanieu/parking_lot> |
| `parking_lot_core` | `0.9.12` | `MIT OR Apache-2.0` | <https://github.com/Amanieu/parking_lot> |
| `percent-encoding` | `2.3.2` | `MIT OR Apache-2.0` | <https://github.com/servo/rust-url/> |
| `phf` | `0.12.1` | `MIT` | <https://github.com/rust-phf/rust-phf> |
| `phf_shared` | `0.12.1` | `MIT` | <https://github.com/rust-phf/rust-phf> |
| `pin-project-lite` | `0.2.18` | `Apache-2.0 OR MIT` | <https://github.com/taiki-e/pin-project-lite> |
| `polling` | `3.11.0` | `Apache-2.0 OR MIT` | <https://github.com/smol-rs/polling> |
| `potential_utf` | `0.1.6` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `ppv-lite86` | `0.2.21` | `MIT OR Apache-2.0` | <https://github.com/cryptocorrosion/cryptocorrosion> |
| `proc-macro2` | `1.0.107` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/proc-macro2> |
| `prost` | `0.14.6` | `Apache-2.0` | <https://github.com/tokio-rs/prost> |
| `prost-derive` | `0.14.6` | `Apache-2.0` | <https://github.com/tokio-rs/prost> |
| `quinn` | `0.11.12` | `MIT OR Apache-2.0` | <https://github.com/quinn-rs/quinn> |
| `quinn-proto` | `0.11.19` | `MIT OR Apache-2.0` | <https://github.com/quinn-rs/quinn> |
| `quinn-udp` | `0.5.16` | `MIT OR Apache-2.0` | <https://github.com/quinn-rs/quinn> |
| `quote` | `1.0.47` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/quote> |
| `rand` | `0.10.4` | `MIT OR Apache-2.0` | <https://github.com/rust-random/rand> |
| `rand` | `0.9.5` | `MIT OR Apache-2.0` | <https://github.com/rust-random/rand> |
| `rand_chacha` | `0.9.0` | `MIT OR Apache-2.0` | <https://github.com/rust-random/rand> |
| `rand_core` | `0.10.1` | `MIT OR Apache-2.0` | <https://github.com/rust-random/rand_core> |
| `rand_core` | `0.9.5` | `MIT OR Apache-2.0` | <https://github.com/rust-random/rand> |
| `rand_pcg` | `0.10.3` | `MIT OR Apache-2.0` | <https://github.com/rust-random/rngs> |
| `regex` | `1.13.2` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/regex> |
| `regex-automata` | `0.4.19` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/regex> |
| `regex-syntax` | `0.8.12` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/regex> |
| `reqwest` | `0.12.28` | `MIT OR Apache-2.0` | <https://github.com/seanmonstar/reqwest> |
| `ring` | `0.17.14` | `Apache-2.0 AND ISC` | <https://github.com/briansmith/ring> |
| `rusqlite` | `0.32.1` | `MIT` | <https://github.com/rusqlite/rusqlite> |
| `rustc-hash` | `2.1.3` | `Apache-2.0 OR MIT` | <https://github.com/rust-lang/rustc-hash> |
| `rustix` | `1.1.6` | `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | <https://github.com/bytecodealliance/rustix> |
| `rustls` | `0.23.46` | `Apache-2.0 OR ISC OR MIT` | <https://github.com/rustls/rustls> |
| `rustls-native-certs` | `0.8.5` | `Apache-2.0 OR ISC OR MIT` | <https://github.com/rustls/rustls-native-certs> |
| `rustls-pki-types` | `1.16.0` | `MIT OR Apache-2.0` | <https://github.com/rustls/pki-types> |
| `rustls-webpki` | `0.103.17` | `ISC` | <https://github.com/rustls/webpki> |
| `ryu` | `1.0.23` | `Apache-2.0 OR BSL-1.0` | <https://github.com/dtolnay/ryu> |
| `saa` | `5.6.4` | `Apache-2.0` | <https://codeberg.org/wvwwvwwv/synchronous-and-asynchronous> |
| `same-file` | `1.0.6` | `Unlicense OR MIT` | <https://github.com/BurntSushi/same-file> |
| `scc` | `3.9.0` | `Apache-2.0` | <https://codeberg.org/wvwwvwwv/scalable-concurrent-containers/> |
| `schannel` | `0.1.30` | `MIT` | <https://github.com/steffengy/schannel-rs> |
| `scopeguard` | `1.2.0` | `MIT OR Apache-2.0` | <https://github.com/bluss/scopeguard> |
| `sdd` | `4.10.3` | `Apache-2.0` | <https://codeberg.org/wvwwvwwv/scalable-delayed-dealloc> |
| `security-framework` | `3.7.0` | `MIT OR Apache-2.0` | <https://github.com/kornelski/rust-security-framework> |
| `security-framework-sys` | `2.17.0` | `MIT OR Apache-2.0` | <https://github.com/kornelski/rust-security-framework> |
| `serde` | `1.0.229` | `MIT OR Apache-2.0` | <https://github.com/serde-rs/serde> |
| `serde_core` | `1.0.229` | `MIT OR Apache-2.0` | <https://github.com/serde-rs/serde> |
| `serde_derive` | `1.0.229` | `MIT OR Apache-2.0` | <https://github.com/serde-rs/serde> |
| `serde_json` | `1.0.154` | `MIT OR Apache-2.0` | <https://github.com/serde-rs/json> |
| `serde_spanned` | `0.6.9` | `MIT OR Apache-2.0` | <https://github.com/toml-rs/toml> |
| `serde_urlencoded` | `0.7.1` | `MIT OR Apache-2.0` | <https://github.com/nox/serde_urlencoded> |
| `sha1_smol` | `1.0.1` | `BSD-3-Clause` | <https://github.com/mitsuhiko/sha1-smol> |
| `sha2` | `0.10.9` | `MIT OR Apache-2.0` | <https://github.com/RustCrypto/hashes> |
| `signal-hook-registry` | `1.4.8` | `MIT OR Apache-2.0` | <https://github.com/vorner/signal-hook> |
| `siphasher` | `1.0.4` | `MIT OR Apache-2.0` | <https://github.com/jedisct1/rust-siphash> |
| `slab` | `0.4.12` | `MIT` | <https://github.com/tokio-rs/slab> |
| `smallvec` | `1.16.6` | `MIT OR Apache-2.0` | <https://github.com/smallvec/smallvec> |
| `socket2` | `0.5.10` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/socket2> |
| `socket2` | `0.6.5` | `MIT OR Apache-2.0` | <https://github.com/rust-lang/socket2> |
| `stable_deref_trait` | `1.2.1` | `MIT OR Apache-2.0` | <https://github.com/storyyeller/stable_deref_trait> |
| `strsim` | `0.11.1` | `MIT` | <https://github.com/rapidfuzz/strsim-rs> |
| `subtle` | `2.6.1` | `BSD-3-Clause` | <https://github.com/dalek-cryptography/subtle> |
| `syn` | `2.0.119` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/syn> |
| `syn` | `3.0.10` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/syn> |
| `sync_wrapper` | `1.0.2` | `Apache-2.0` | <https://github.com/Actyx/sync_wrapper> |
| `synstructure` | `0.14.0` | `MIT` | <https://github.com/mystor/synstructure> |
| `tempfile` | `3.27.0` | `MIT OR Apache-2.0` | <https://github.com/Stebalien/tempfile> |
| `thiserror` | `1.0.69` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/thiserror> |
| `thiserror` | `2.0.21` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/thiserror> |
| `thiserror-impl` | `1.0.69` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/thiserror> |
| `thiserror-impl` | `2.0.21` | `MIT OR Apache-2.0` | <https://github.com/dtolnay/thiserror> |
| `tiny-keccak` | `2.0.2` | `CC0-1.0` | <https://github.com/debris/tiny-keccak> |
| `tinystr` | `0.8.5` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `tinyvec` | `1.13.3` | `Zlib OR Apache-2.0 OR MIT` | <https://github.com/Lokathor/tinyvec> |
| `tokio` | `1.45.1` | `MIT` | <https://github.com/tokio-rs/tokio> |
| `tokio-macros` | `2.5.0` | `MIT` | <https://github.com/tokio-rs/tokio> |
| `tokio-rustls` | `0.26.6` | `MIT OR Apache-2.0` | <https://github.com/rustls/tokio-rustls> |
| `tokio-util` | `0.7.18` | `MIT` | <https://github.com/tokio-rs/tokio> |
| `toml` | `0.8.23` | `MIT OR Apache-2.0` | <https://github.com/toml-rs/toml> |
| `toml_datetime` | `0.6.11` | `MIT OR Apache-2.0` | <https://github.com/toml-rs/toml> |
| `toml_edit` | `0.22.27` | `MIT OR Apache-2.0` | <https://github.com/toml-rs/toml> |
| `toml_write` | `0.1.2` | `MIT OR Apache-2.0` | <https://github.com/toml-rs/toml> |
| `tower` | `0.5.3` | `MIT` | <https://github.com/tower-rs/tower> |
| `tower-http` | `0.6.11` | `MIT` | <https://github.com/tower-rs/tower-http> |
| `tower-layer` | `0.3.3` | `MIT` | <https://github.com/tower-rs/tower> |
| `tower-service` | `0.3.3` | `MIT` | <https://github.com/tower-rs/tower> |
| `tracing` | `0.1.44` | `MIT` | <https://github.com/tokio-rs/tracing> |
| `tracing-attributes` | `0.1.31` | `MIT` | <https://github.com/tokio-rs/tracing> |
| `tracing-core` | `0.1.36` | `MIT` | <https://github.com/tokio-rs/tracing> |
| `try-lock` | `0.2.5` | `MIT` | <https://github.com/seanmonstar/try-lock> |
| `typenum` | `1.20.1` | `MIT OR Apache-2.0` | <https://github.com/paholg/typenum> |
| `unicode-ident` | `1.0.27` | `(MIT OR Apache-2.0) AND Unicode-3.0` | <https://github.com/dtolnay/unicode-ident> |
| `untrusted` | `0.9.0` | `ISC` | <https://github.com/briansmith/untrusted> |
| `url` | `2.5.8` | `MIT OR Apache-2.0` | <https://github.com/servo/rust-url> |
| `utf8_iter` | `1.1.0` | `Apache-2.0 OR MIT` | <https://github.com/hsivonen/utf8_iter> |
| `utf8parse` | `0.2.2` | `Apache-2.0 OR MIT` | <https://github.com/alacritty/vte> |
| `utf_types` | `1.0.0` | `Apache-2.0 OR MIT` | <https://github.com/hsivonen/utf_types> |
| `uuid` | `1.23.5` | `Apache-2.0 OR MIT` | <https://github.com/uuid-rs/uuid> |
| `want` | `0.3.2` | `MIT` | <https://github.com/seanmonstar/want> |
| `webpki-roots` | `1.0.12` | `CDLA-Permissive-2.0` | <https://github.com/rustls/webpki-roots> |
| `widestring` | `1.2.1` | `MIT OR Apache-2.0` | <https://github.com/VoidStarKat/widestring-rs> |
| `win_uds` | `0.2.2` | `Unlicense` | <https://github.com/kouhe3/win_uds> |
| `winapi` | `0.3.9` | `MIT OR Apache-2.0` | <https://github.com/retep998/winapi-rs> |
| `winapi-util` | `0.1.11` | `Unlicense OR MIT` | <https://github.com/BurntSushi/winapi-util> |
| `windows-link` | `0.2.1` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-service` | `0.8.1` | `MIT OR Apache-2.0` | <https://github.com/mullvad/windows-service-rs> |
| `windows-sys` | `0.52.0` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-sys` | `0.61.2` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows-targets` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_aarch64_msvc` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `windows_x86_64_msvc` | `0.52.6` | `MIT OR Apache-2.0` | <https://github.com/microsoft/windows-rs> |
| `winnow` | `0.7.15` | `MIT` | <https://github.com/winnow-rs/winnow> |
| `writeable` | `0.6.4` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `yoke` | `0.8.4` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `yoke-derive` | `0.8.4` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `zerocopy` | `0.8.63` | `BSD-2-Clause OR Apache-2.0 OR MIT` | <https://github.com/google/zerocopy> |
| `zerocopy-derive` | `0.8.63` | `BSD-2-Clause OR Apache-2.0 OR MIT` | <https://github.com/google/zerocopy> |
| `zerofrom` | `0.1.8` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `zerofrom-derive` | `0.1.8` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `zeroize` | `1.9.2` | `Apache-2.0 OR MIT` | <https://github.com/RustCrypto/utils> |
| `zeroize_derive` | `1.5.0` | `Apache-2.0 OR MIT` | <https://github.com/RustCrypto/utils> |
| `zeromq` | `0.6.0` | `MIT` | <https://github.com/zeromq/zmq.rs> |
| `zerotrie` | `0.2.5` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `zerovec` | `0.11.9` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `zerovec-derive` | `0.11.7` | `Unicode-3.0` | <https://github.com/unicode-org/icu4x> |
| `zmij` | `1.0.23` | `MIT` | <https://github.com/dtolnay/zmij> |
