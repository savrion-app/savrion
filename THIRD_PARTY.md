# The work of others in Savrion

Savrion’s own code uses Apache-2.0. The package check compares declared licences with the project’s accepted list. Installed copies include third-party notices in `third-party.txt`. Artwork and trademarks need separate review.

The Windows app uses unchanged [MPL-2.0](https://www.mozilla.org/en-US/MPL/2.0/) packages. Their source remains under that licence. To obtain it, follow each package’s versioned link in `third-party.txt` and download the crate from crates.io.

## Not from a package

| What | From | Licence |
| --- | --- | --- |
| Fonts Geist and Geist Mono | [The Geist Project Authors](https://github.com/vercel/geist-font), through Fontsource | [OFL 1.1](https://openfontlicense.org). May be shipped inside the app, with the licence text. Not sold on their own. A changed font needs another name if the authors reserved theirs |
| Speech model, downloaded only when the user asks | [Parakeet Ultra](https://huggingface.co/handy-computer/parakeet-ultra-gguf) by Moondream, from NVIDIA's Parakeet TDT 0.6B v3 | CC BY 4.0 |
| Smaller speech model, downloaded only when the user asks | [Whisper small](https://huggingface.co/handy-computer/whisper-small-gguf) by OpenAI | Apache-2.0 |
| Line icons in `ui/src/kit/icons.ts` | [Lucide](https://lucide.dev), partly from Feather | ISC, and MIT for Feather. Adapted: rounder corners |
| Drawings of the agent logos, same file: Claude, the OpenAI mark (shown for Codex) and OpenCode | [Lobe Icons](https://github.com/lobehub/lobe-icons) `@lobehub/icons-static-svg` 1.107.0 | MIT, for the drawing only. See below |
| Logos of the agents in `ui/src/agent-brands.ts` | [Lobe Icons](https://github.com/lobehub/lobe-icons) `@lobehub/icons-static-svg` 1.107.0; Hermes Agent, Snowflake (for Cortex Code), Poolside, CodeBuddy and MiniMax from the Lobe Icons repository, December 2026; GitLab from [Simple Icons](https://simpleicons.org) 16.41.0; Gemini is `gemini-color` from `@lobehub/icons-static-svg` 1.107.0, the mark Google uses since 2025, with the path drawn once and reused | MIT; GitLab CC0. For the drawing only. Poolside without the fade of its outer ring. See below |
| More logos in the same file, each from its maker, December 2026 | Auggie: [ACP registry `auggie/icon.svg`](https://github.com/agentclientprotocol/registry/blob/main/auggie/icon.svg). Factory Droid: [ACP registry `factory-droid/icon.svg`](https://github.com/agentclientprotocol/registry/blob/main/factory-droid/icon.svg). crow-cli: [ACP registry `crow-cli/icon.svg`](https://github.com/agentclientprotocol/registry/blob/main/crow-cli/icon.svg). Corust Agent: [ACP registry `corust-agent/icon.svg`](https://github.com/agentclientprotocol/registry/blob/main/corust-agent/icon.svg). Stakpak: [ACP registry `stakpak/icon.svg`](https://github.com/agentclientprotocol/registry/blob/main/stakpak/icon.svg), in the teal of [its GitHub picture](https://github.com/stakpak). IBM Bob: [bob.ibm.com/icon.svg](https://bob.ibm.com/icon.svg). Kimchi: the mark of [`.github/assets/kimchi-logo.svg`](https://github.com/getkimchi/kimchi/blob/main/.github/assets/kimchi-logo.svg). VT Code: [`resources/icons/vtcode-mark.svg`](https://github.com/vinhnx/VTCode/blob/main/resources/icons/vtcode-mark.svg). Autohand: [`assets/autohand-mark.svg`](https://github.com/autohandai/code-cli/blob/main/assets/autohand-mark.svg). Harn: [`website/src/components/Logo.tsx`](https://github.com/burin-labs/harn/blob/main/website/src/components/Logo.tsx). Aider: traced from [`aider/website/assets/icons/apple-touch-icon.png`](https://github.com/Aider-AI/aider/blob/main/aider/website/assets/icons/apple-touch-icon.png). Open Interpreter: [openinterpreter.com/icon.svg](https://www.openinterpreter.com/icon.svg), a plain circle | ACP registry: Apache-2.0. Kimchi, VT Code, Autohand, Harn and Aider: Apache-2.0, the licence of their repository. Bob and Open Interpreter: no licence stated. For the drawing only; each mark stays a trademark of its owner, see below. Scaled to a 24 box. Autohand's rings are drawn a little thicker so they show at 14 px. Bob's visor fade is simplified to one colour |
| Git logo in `ui/src/computer.tsx` | [Jason Long](https://git-scm.com/community/logos) | [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/), adapted to inline SVG |
| Marks of OpenAI and ElevenLabs in `ui/src/connect-facts.tsx` | [Simple Icons](https://simpleicons.org) | CC0 1.0. The mark of OpenRouter there is from [openrouter.ai](https://openrouter.ai/brand), December 2026. Each mark stays a trademark of its owner, see below |
| Marks of services on the Plugins screen, `ui/src/brands.ts` | [Simple Icons](https://simpleicons.org) 16.41.0 | [CC0 1.0](https://github.com/simple-icons/simple-icons/blob/develop/LICENSE.md). Each mark stays a trademark of its owner, see below |
| Marks with colours of their own on the Plugins screen, `ui/src/marks.ts`, each from its maker, December 2026 | Gmail, Google Drive, Calendar, Docs, Sheets and Slides: the 2026 marks on [workspace.google.com](https://workspace.google.com/products/gmail/) (`gstatic.com/images/branding/productlogos/gmail_2026` and so on). Google Chrome and Google Maps: `fonts.gstatic.com/s/i/productlogos`. Playwright: [playwright.dev/img/playwright-logo.svg](https://playwright.dev/img/playwright-logo.svg). Figma: [its app icon](https://static.figma.com/app/icon/2/favicon.svg). Supabase: [supabase.com/favicon/favicon.svg](https://supabase.com/favicon/favicon.svg). Slack: the mark in the header of [slack.com](https://slack.com). GitLab: [press kit](https://about.gitlab.com/press/press-kit/). Hugging Face: [huggingface.co/brand](https://huggingface.co/brand). Shopify: [brand assets](https://www.shopify.com/brand-assets). Firebase: [brand guidelines](https://firebase.google.com/brand-guidelines). PostHog: [posthog.com/brand/posthog-logomark.svg](https://posthog.com/brand/posthog-logomark.svg). Obsidian: [obsidian.md/images/obsidian-logo-gradient.svg](https://obsidian.md/images/obsidian-logo-gradient.svg). Cloudflare: [cloudflare.com/logo.svg](https://www.cloudflare.com/logo.svg). Jira, Confluence and Trello: [atlassian.design](https://atlassian.design/foundations/logos). Context7: [its repository](https://github.com/upstash/context7/tree/master/public). Airtable: the Simple Icons drawing in the colours of [airtable.com/favicon.ico](https://www.airtable.com/favicon.ico) | No licence stated for most; Context7 MIT. For the drawing only; each mark stays a trademark of its owner, see below. Numbers rounded and spare parts left out |
| Inside `pdfjs-dist`, for PDFs: fonts from Foxit, character maps from Adobe, OpenJPEG, the JBIG2 decoder of PDFium, qcms and a small colour profile | [PDF.js](https://github.com/mozilla/pdf.js), which has them in `standard_fonts`, `cmaps`, `wasm` and `iccs` | Foxit, Adobe and PDFium BSD-3-Clause, OpenJPEG BSD-2-Clause, qcms MIT, the profile CC0. Its Liberation fonts (GPL with exceptions) and QuickJS are left out. The texts go along in `pdf/licences` and `third-party.txt` |
| SQLite, inside `libsqlite3-sys` | [SQLite](https://sqlite.org/copyright.html) | Public domain |
| Zstandard, inside `zstd-sys` | [Meta](https://github.com/facebook/zstd) | BSD-3-Clause |
| WebView2 loader, inside `webview2-com-sys` | [Microsoft](https://www.nuget.org/packages/Microsoft.Web.WebView2) | BSD-3-Clause |
| The installer's own code | [NSIS](https://nsis.sourceforge.io/License) | zlib. Its LZMA part is CPL 1.0, with an exception for installers |

WebView2 itself is not in the installer. Windows 11 already has it.

## Product names and logos

Savrion is independent. A licence for an icon drawing does not grant trademark permission. Review the [Claude Code terms](https://code.claude.com/docs/en/legal-and-compliance), [OpenAI brand guidelines](https://openai.com/brand/), [GitHub logos](https://github.com/logos) and [OpenCode brand assets](https://opencode.ai/brand) before distribution. The same holds for the logos of the other agents in `ui/src/brands.ts` (Google, xAI, Cursor, Alibaba Qwen, Moonshot Kimi, AWS Kiro, Cline, Goose, Mistral, Kilo Code, GitLab, JetBrains, Cognition Devin, Qoder, Amp, Meta Muse, Nous Research Hermes Agent, Poolside, Tencent CodeBuddy, MiniMax, IBM Bob, Augment Code, Factory, Snowflake, Kimchi, VT Code, Stakpak, Autohand, Corust, crow-cli, Harn, Aider, Open Interpreter). Codex shows the OpenAI mark. Cortex Code shows the Snowflake mark, as its own entry in the ACP registry does. Confirm permission for the app and its screenshots or use plain names where permission is missing.

## Package inventory

The list covers the default Rust features and the interface lockfile. The optional HEIC decoder and its extra dependencies are disabled in the beta and excluded from this list.

<!-- Made by packaging/licences.mjs. Change nothing below this line. -->

### Rust

**In the Windows app: 275**

| Package | Licence |
| --- | --- |
| [adler2](https://github.com/oyvindln/adler2) 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| [adobe-cmap-parser](https://github.com/jrmuizel/adobe-cmap-parser) 0.4.1 | MIT |
| [aes](https://github.com/RustCrypto/block-ciphers) 0.8.4 | MIT OR Apache-2.0 |
| [aho-corasick](https://github.com/BurntSushi/aho-corasick) 1.1.5 | Unlicense OR MIT |
| [alloc-no-stdlib](https://github.com/dropbox/rust-alloc-no-stdlib) 3.0.0 | BSD-3-Clause |
| [alloc-stdlib](https://github.com/dropbox/rust-alloc-no-stdlib) 0.3.0 | BSD-3-Clause |
| [anyhow](https://github.com/dtolnay/anyhow) 1.0.105 | MIT OR Apache-2.0 |
| [base64](https://github.com/marshallpierce/rust-base64) 0.23.1 | MIT OR Apache-2.0 |
| [bit-set](https://github.com/contain-rs/bit-vec) 0.11.1 | Apache-2.0 OR MIT |
| [bit-vec](https://github.com/contain-rs/bit-vec) 0.10.2 | Apache-2.0 OR MIT |
| [bitflags](https://github.com/bitflags/bitflags) 2.13.2 | MIT OR Apache-2.0 |
| [block-buffer](https://github.com/RustCrypto/utils) 0.10.4 | MIT OR Apache-2.0 |
| [block-buffer](https://github.com/RustCrypto/utils) 0.12.2 | MIT OR Apache-2.0 |
| [block-padding](https://github.com/RustCrypto/utils) 0.3.3 | MIT OR Apache-2.0 |
| [brotli](https://github.com/dropbox/rust-brotli) 9.1.5 | BSD-3-Clause AND MIT |
| [brotli-decompressor](https://github.com/dropbox/rust-brotli-decompressor) 6.4.2 | BSD-3-Clause/MIT |
| [byteorder](https://github.com/BurntSushi/byteorder) 1.5.1 | Unlicense OR MIT |
| [bytes](https://github.com/tokio-rs/bytes) 1.12.2 | MIT |
| [camino](https://github.com/camino-rs/camino) 1.2.6 | MIT OR Apache-2.0 |
| [cargo-platform](https://github.com/rust-lang/cargo) 0.3.3 | MIT OR Apache-2.0 |
| [cargo_metadata](https://github.com/oli-obk/cargo_metadata) 0.23.1 | MIT |
| [cbc](https://github.com/RustCrypto/block-modes) 0.1.2 | MIT OR Apache-2.0 |
| [cfb](https://github.com/mdsteele/rust-cfb) 0.14.0 | MIT |
| [cff-parser](https://github.com/jrmuizel/cff-parser) 0.2.0 | MIT OR Apache-2.0 |
| [cfg-if](https://github.com/rust-lang/cfg-if) 1.0.5 | MIT OR Apache-2.0 |
| [chacha20](https://github.com/RustCrypto/stream-ciphers) 0.10.2 | MIT OR Apache-2.0 |
| [cipher](https://github.com/RustCrypto/traits) 0.4.4 | MIT OR Apache-2.0 |
| [cmov](https://github.com/RustCrypto/utils) 0.5.4 | Apache-2.0 OR MIT |
| [const-oid](https://github.com/RustCrypto/formats) 0.10.3 | Apache-2.0 OR MIT |
| [cookie](https://github.com/SergioBenitez/cookie-rs) 0.18.4 | MIT OR Apache-2.0 |
| [core_detect](https://github.com/thomcc/core_detect) 1.0.0 | MIT/Apache-2.0 |
| [cpufeatures](https://github.com/RustCrypto/utils) 0.2.17 | MIT OR Apache-2.0 |
| [cpufeatures](https://github.com/RustCrypto/utils) 0.3.2 | MIT OR Apache-2.0 |
| [crc32fast](https://github.com/srijs/rust-crc32fast) 1.5.6 | MIT OR Apache-2.0 |
| [crossbeam-channel](https://github.com/crossbeam-rs/crossbeam) 0.5.17 | MIT OR Apache-2.0 |
| [crossbeam-utils](https://github.com/crossbeam-rs/crossbeam) 0.8.23 | MIT OR Apache-2.0 |
| [crypto-common](https://github.com/RustCrypto/traits) 0.1.7 | MIT OR Apache-2.0 |
| [crypto-common](https://github.com/RustCrypto/traits) 0.2.2 | MIT OR Apache-2.0 |
| [cssparser](https://github.com/servo/rust-cssparser) 0.38.0 | MPL-2.0 |
| [cssparser-macros](https://github.com/servo/rust-cssparser) 0.7.1 | MPL-2.0 |
| [ctor](https://github.com/mmastrac/linktime) 1.0.14 | Apache-2.0 OR MIT |
| [ctutils](https://github.com/RustCrypto/utils) 0.4.9 | Apache-2.0 OR MIT |
| [darling](https://github.com/TedDriggs/darling) 0.24.1 | MIT |
| [darling_core](https://github.com/TedDriggs/darling) 0.24.1 | MIT |
| [darling_macro](https://github.com/TedDriggs/darling) 0.24.1 | MIT |
| [deranged](https://github.com/jhpratt/deranged) 0.5.9 | MIT OR Apache-2.0 |
| [derive_more](https://github.com/JelteF/derive_more) 2.1.1 | MIT |
| [derive_more-impl](https://github.com/JelteF/derive_more) 2.1.1 | MIT |
| [digest](https://github.com/RustCrypto/traits) 0.10.7 | MIT OR Apache-2.0 |
| [digest](https://github.com/RustCrypto/traits) 0.11.3 | MIT OR Apache-2.0 |
| [dirs](https://codeberg.org/dirs/dirs-rs) 7.0.0 | MIT OR Apache-2.0 |
| [dirs-sys](https://github.com/dirs-dev/dirs-sys-rs) 0.5.0 | MIT OR Apache-2.0 |
| [displaydoc](https://github.com/yaahc/displaydoc) 0.2.7 | MIT OR Apache-2.0 |
| [dom_query](https://github.com/niklak/dom_query) 0.30.0 | MIT |
| [dpi](https://github.com/rust-windowing/winit) 0.1.2 | Apache-2.0 AND MIT |
| [dtoa](https://github.com/dtolnay/dtoa) 1.0.11 | MIT OR Apache-2.0 |
| [dtoa-short](https://github.com/upsuper/dtoa-short) 0.3.5 | MPL-2.0 |
| [dunce](https://gitlab.com/kornelski/dunce) 1.0.5 | CC0-1.0 OR MIT-0 OR Apache-2.0 |
| [dyn-clone](https://github.com/dtolnay/dyn-clone) 1.0.20 | MIT OR Apache-2.0 |
| [ecb](https://github.com/magic-akari/ecb) 0.1.2 | MIT |
| [encoding_rs](https://github.com/hsivonen/encoding_rs) 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| [equivalent](https://github.com/indexmap-rs/equivalent) 1.0.3 | Apache-2.0 OR MIT |
| [erased-serde](https://github.com/dtolnay/erased-serde) 0.4.11 | MIT OR Apache-2.0 |
| [euclid](https://github.com/servo/euclid) 0.20.14 | MIT / Apache-2.0 |
| [fallible-iterator](https://github.com/sfackler/rust-fallible-iterator) 0.3.0 | MIT/Apache-2.0 |
| [fallible-streaming-iterator](https://github.com/sfackler/fallible-streaming-iterator) 0.1.9 | MIT/Apache-2.0 |
| [fastrand](https://github.com/smol-rs/fastrand) 2.5.0 | Apache-2.0 OR MIT |
| [fdeflate](https://github.com/image-rs/fdeflate) 0.3.7 | MIT OR Apache-2.0 |
| [flate2](https://github.com/rust-lang/flate2-rs) 1.1.11 | MIT OR Apache-2.0 |
| [fnv](https://github.com/servo/rust-fnv) 1.0.7 | Apache-2.0 / MIT |
| [foldhash](https://github.com/orlp/foldhash) 0.2.0 | Zlib |
| [form_urlencoded](https://github.com/servo/rust-url) 1.2.3 | MIT OR Apache-2.0 |
| [generic-array](https://github.com/fizyk20/generic-array.git) 0.14.7 | MIT |
| [getrandom](https://github.com/rust-random/getrandom) 0.3.4 | MIT OR Apache-2.0 |
| [getrandom](https://github.com/rust-random/getrandom) 0.4.4 | MIT OR Apache-2.0 |
| [glob](https://github.com/rust-lang/glob) 0.3.4 | MIT OR Apache-2.0 |
| [hashbrown](https://github.com/rust-lang/hashbrown) 0.12.3 | MIT OR Apache-2.0 |
| [hashbrown](https://github.com/rust-lang/hashbrown) 0.17.2 | MIT OR Apache-2.0 |
| [hashlink](https://github.com/djc/hashlink) 0.12.3 | MIT OR Apache-2.0 |
| [heck](https://github.com/withoutboats/heck) 0.5.0 | MIT OR Apache-2.0 |
| [html5ever](https://github.com/servo/html5ever) 0.40.1 | MIT OR Apache-2.0 |
| [http](https://github.com/hyperium/http) 1.6.0 | MIT OR Apache-2.0 |
| [hybrid-array](https://github.com/RustCrypto/hybrid-array) 0.4.16 | MIT OR Apache-2.0 |
| [ico](https://github.com/mdsteele/rust-ico) 0.6.0 | MIT |
| [icu_collections](https://github.com/unicode-org/icu4x) 2.4.0 | Unicode-3.0 |
| [icu_locale_core](https://github.com/unicode-org/icu4x) 2.4.0 | Unicode-3.0 |
| [icu_normalizer](https://github.com/unicode-org/icu4x) 2.4.0 | Unicode-3.0 |
| [icu_normalizer_data](https://github.com/unicode-org/icu4x) 2.4.0 | Unicode-3.0 |
| [icu_properties](https://github.com/unicode-org/icu4x) 2.4.0 | Unicode-3.0 |
| [icu_properties_data](https://github.com/unicode-org/icu4x) 2.4.0 | Unicode-3.0 |
| [icu_provider](https://github.com/unicode-org/icu4x) 2.4.0 | Unicode-3.0 |
| [ident_case](https://github.com/TedDriggs/ident_case) 1.0.1 | MIT/Apache-2.0 |
| [idna](https://github.com/servo/rust-url/) 1.1.0 | MIT OR Apache-2.0 |
| [idna_adapter](https://github.com/hsivonen/idna_adapter) 1.2.2 | Apache-2.0 OR MIT |
| [indexmap](https://github.com/bluss/indexmap) 1.9.3 | Apache-2.0 OR MIT |
| [indexmap](https://github.com/indexmap-rs/indexmap) 2.15.0 | Apache-2.0 OR MIT |
| [infer](https://github.com/bojand/infer) 0.22.0 | MIT |
| [inout](https://github.com/RustCrypto/utils) 0.1.4 | MIT OR Apache-2.0 |
| [itoa](https://github.com/dtolnay/itoa) 1.0.19 | MIT OR Apache-2.0 |
| [json-patch](https://github.com/idubrov/json-patch) 5.0.0 | MIT/Apache-2.0 |
| [jsonptr](https://github.com/chanced/jsonptr) 0.8.2 | MIT OR Apache-2.0 |
| [keyboard-types](https://github.com/rust-windowing/keyboard-types) 0.8.3 | MIT OR Apache-2.0 |
| [libc](https://github.com/rust-lang/libc) 0.2.191 | MIT OR Apache-2.0 |
| [libsqlite3-sys](https://github.com/rusqlite/rusqlite) 0.39.1 | MIT |
| [litemap](https://github.com/unicode-org/icu4x) 0.8.3 | Unicode-3.0 |
| [lock_api](https://github.com/Amanieu/parking_lot) 0.4.14 | MIT OR Apache-2.0 |
| [log](https://github.com/rust-lang/log) 0.4.35 | MIT OR Apache-2.0 |
| [lopdf](https://github.com/J-F-Liu/lopdf.git) 0.42.0 | MIT |
| [markup5ever](https://github.com/servo/html5ever) 0.40.0 | MIT OR Apache-2.0 |
| [md-5](https://github.com/RustCrypto/hashes) 0.10.6 | MIT OR Apache-2.0 |
| [memchr](https://github.com/BurntSushi/memchr) 2.8.4 | Unlicense OR MIT |
| [mime](https://github.com/hyperium/mime) 0.3.18 | MIT OR Apache-2.0 |
| [miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) 0.8.9 | MIT OR Zlib OR Apache-2.0 |
| [miniz_oxide](https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide) 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| [mio](https://github.com/tokio-rs/mio) 1.2.6 | MIT |
| [muda](https://github.com/tauri-apps/muda) 0.22.2 | Apache-2.0 OR MIT |
| [multiversion_no_op](https://github.com/hsivonen/multiversion_no_op) 1.0.0 | Apache-2.0 OR MIT |
| [new_debug_unreachable](https://github.com/mbrubeck/rust-debug-unreachable) 1.0.6 | MIT |
| [nom](https://github.com/rust-bakery/nom) 8.0.0 | MIT |
| [num-conv](https://github.com/jhpratt/num-conv) 0.2.2 | MIT OR Apache-2.0 |
| [num-traits](https://github.com/rust-num/num-traits) 0.2.19 | MIT OR Apache-2.0 |
| [once_cell](https://github.com/matklad/once_cell) 1.21.4 | MIT OR Apache-2.0 |
| [open](https://github.com/Byron/open-rs) 5.4.5 | MIT |
| [option-ext](https://github.com/soc/option-ext.git) 0.2.0 | MPL-2.0 |
| [parking_lot](https://github.com/Amanieu/parking_lot) 0.12.5 | MIT OR Apache-2.0 |
| [parking_lot_core](https://github.com/Amanieu/parking_lot) 0.9.12 | MIT OR Apache-2.0 |
| [pdf-extract](https://github.com/jrmuizel/pdf-extract) 0.12.1 | MIT |
| [percent-encoding](https://github.com/servo/rust-url/) 2.3.2 | MIT OR Apache-2.0 |
| [phf](https://github.com/rust-phf/rust-phf) 0.14.0 | MIT |
| [phf_generator](https://github.com/rust-phf/rust-phf) 0.14.0 | MIT |
| [phf_macros](https://github.com/rust-phf/rust-phf) 0.14.0 | MIT |
| [phf_shared](https://github.com/rust-phf/rust-phf) 0.14.0 | MIT |
| [pin-project-lite](https://github.com/taiki-e/pin-project-lite) 0.2.19 | Apache-2.0 OR MIT |
| [plist](https://github.com/ebarnard/rust-plist/) 1.10.5 | MIT |
| [png](https://github.com/image-rs/image-png) 0.18.1 | MIT OR Apache-2.0 |
| [pom](https://github.com/J-F-Liu/pom.git) 1.1.0 | MIT |
| [postscript](https://github.com/bodoni/postscript) 0.14.1 | Apache-2.0/MIT |
| [potential_utf](https://github.com/unicode-org/icu4x) 0.1.6 | Unicode-3.0 |
| [powerfmt](https://github.com/jhpratt/powerfmt) 0.2.1 | MIT OR Apache-2.0 |
| [precomputed-hash](https://github.com/emilio/precomputed-hash) 0.1.1 | MIT |
| [proc-macro2](https://github.com/dtolnay/proc-macro2) 1.0.107 | MIT OR Apache-2.0 |
| [quick-xml](https://github.com/tafia/quick-xml) 0.42.0 | MIT |
| [quote](https://github.com/dtolnay/quote) 1.0.47 | MIT OR Apache-2.0 |
| [rand](https://github.com/rust-random/rand) 0.10.5 | MIT OR Apache-2.0 |
| [rand_core](https://github.com/rust-random/rand_core) 0.10.1 | MIT OR Apache-2.0 |
| [rangemap](https://github.com/jeffparsons/rangemap) 1.9.0 | MIT/Apache-2.0 |
| [raw-window-handle](https://github.com/rust-windowing/raw-window-handle) 0.6.2 | MIT OR Apache-2.0 OR Zlib |
| [regex](https://github.com/rust-lang/regex) 1.13.2 | MIT OR Apache-2.0 |
| [regex-automata](https://github.com/rust-lang/regex) 0.4.19 | MIT OR Apache-2.0 |
| [regex-syntax](https://github.com/rust-lang/regex) 0.8.12 | MIT OR Apache-2.0 |
| [rfd](https://github.com/PolyMeilex/rfd) 0.18.0 | MIT |
| [rusqlite](https://github.com/rusqlite/rusqlite) 0.41.1 | MIT |
| [rustc-hash](https://github.com/rust-lang/rustc-hash) 2.1.4 | Apache-2.0 OR MIT |
| [same-file](https://github.com/BurntSushi/same-file) 1.0.6 | Unlicense/MIT |
| [schemars](https://github.com/GREsau/schemars) 0.8.22 | MIT |
| [schemars_derive](https://github.com/GREsau/schemars) 0.8.22 | MIT |
| [scopeguard](https://github.com/bluss/scopeguard) 1.2.0 | MIT OR Apache-2.0 |
| [selectors](https://github.com/servo/stylo) 0.41.0 | MPL-2.0 |
| [semver](https://github.com/dtolnay/semver) 1.0.28 | MIT OR Apache-2.0 |
| [serde](https://github.com/serde-rs/serde) 1.0.230 | MIT OR Apache-2.0 |
| [serde-untagged](https://github.com/dtolnay/serde-untagged) 0.1.9 | MIT OR Apache-2.0 |
| [serde_core](https://github.com/serde-rs/serde) 1.0.230 | MIT OR Apache-2.0 |
| [serde_derive](https://github.com/serde-rs/serde) 1.0.230 | MIT OR Apache-2.0 |
| [serde_derive_internals](https://github.com/serde-rs/serde) 0.29.1 | MIT OR Apache-2.0 |
| [serde_json](https://github.com/serde-rs/json) 1.0.157 | MIT OR Apache-2.0 |
| [serde_repr](https://github.com/dtolnay/serde-repr) 0.1.21 | MIT OR Apache-2.0 |
| [serde_spanned](https://github.com/toml-rs/toml) 1.1.3 | MIT OR Apache-2.0 |
| [serde_with](https://github.com/jonasbb/serde_with/) 3.25.0 | MIT OR Apache-2.0 |
| [serde_with_macros](https://github.com/jonasbb/serde_with/) 3.25.0 | MIT OR Apache-2.0 |
| [serialize-to-javascript](https://github.com/chippers/serialize-to-javascript) 0.1.2 | MIT OR Apache-2.0 |
| [serialize-to-javascript-impl](https://github.com/chippers/serialize-to-javascript) 0.1.2 | MIT OR Apache-2.0 |
| [servo_arc](https://github.com/servo/stylo) 0.5.0 | MIT OR Apache-2.0 |
| [sha1](https://github.com/RustCrypto/hashes) 0.11.0 | MIT OR Apache-2.0 |
| [sha2](https://github.com/RustCrypto/hashes) 0.10.9 | MIT OR Apache-2.0 |
| [sha2](https://github.com/RustCrypto/hashes) 0.11.3 | MIT OR Apache-2.0 |
| [simd-adler32](https://github.com/mcountryman/simd-adler32) 0.3.10 | MIT |
| [simdutf8](https://github.com/rusticstuff/simdutf8) 0.1.5 | MIT OR Apache-2.0 |
| [similar](https://github.com/mitsuhiko/similar) 2.7.0 | Apache-2.0 |
| [siphasher](https://github.com/jedisct1/rust-siphash) 1.0.5 | MIT OR Apache-2.0 |
| [smallvec](https://github.com/smallvec/smallvec) 1.16.6 | MIT OR Apache-2.0 |
| [socket2](https://github.com/rust-lang/socket2) 0.6.7 | MIT OR Apache-2.0 |
| [stable_deref_trait](https://github.com/storyyeller/stable_deref_trait) 1.2.1 | MIT OR Apache-2.0 |
| [string_cache](https://github.com/servo/string-cache) 0.11.0 | MIT OR Apache-2.0 |
| [stringprep](https://github.com/sfackler/rust-stringprep) 0.1.5 | MIT/Apache-2.0 |
| [strsim](https://github.com/rapidfuzz/strsim-rs) 0.11.1 | MIT |
| [subtle](https://github.com/dalek-cryptography/subtle) 2.6.1 | BSD-3-Clause |
| [syn](https://github.com/dtolnay/syn) 2.0.119 | MIT OR Apache-2.0 |
| [syn](https://github.com/dtolnay/syn) 3.0.10 | MIT OR Apache-2.0 |
| [synstructure](https://github.com/mystor/synstructure) 0.14.0 | MIT |
| [tao](https://github.com/tauri-apps/tao) 0.38.0 | Apache-2.0 |
| [tauri](https://github.com/tauri-apps/tauri) 2.13.1 | Apache-2.0 OR MIT |
| [tauri-codegen](https://github.com/tauri-apps/tauri) 2.8.1 | Apache-2.0 OR MIT |
| [tauri-macros](https://github.com/tauri-apps/tauri) 2.8.1 | Apache-2.0 OR MIT |
| [tauri-plugin-dialog](https://github.com/tauri-apps/plugins-workspace) 2.9.0 | Apache-2.0 OR MIT |
| [tauri-plugin-fs](https://github.com/tauri-apps/plugins-workspace) 2.8.0 | Apache-2.0 OR MIT |
| [tauri-plugin-opener](https://github.com/tauri-apps/plugins-workspace) 2.7.3 | Apache-2.0 OR MIT |
| [tauri-runtime](https://github.com/tauri-apps/tauri) 2.13.1 | Apache-2.0 OR MIT |
| [tauri-runtime-wry](https://github.com/tauri-apps/tauri) 2.14.0 | Apache-2.0 OR MIT |
| [tauri-utils](https://github.com/tauri-apps/tauri) 2.11.1 | Apache-2.0 OR MIT |
| [tempfile](https://github.com/Stebalien/tempfile) 3.27.0 | MIT OR Apache-2.0 |
| [tendril](https://github.com/servo/html5ever) 0.5.1 | MIT OR Apache-2.0 |
| [termcolor](https://github.com/BurntSushi/termcolor) 1.4.1 | Unlicense OR MIT |
| [thiserror](https://github.com/dtolnay/thiserror) 2.0.21 | MIT OR Apache-2.0 |
| [thiserror-impl](https://github.com/dtolnay/thiserror) 2.0.21 | MIT OR Apache-2.0 |
| [time](https://github.com/time-rs/time) 0.3.55 | MIT OR Apache-2.0 |
| [time-core](https://github.com/time-rs/time) 0.1.9 | MIT OR Apache-2.0 |
| [time-macros](https://github.com/time-rs/time) 0.2.32 | MIT OR Apache-2.0 |
| [tinystr](https://github.com/unicode-org/icu4x) 0.8.5 | Unicode-3.0 |
| [tinyvec](https://github.com/Lokathor/tinyvec) 1.13.3 | Zlib OR Apache-2.0 OR MIT |
| [tokio](https://github.com/tokio-rs/tokio) 1.54.2 | MIT |
| [tokio-macros](https://github.com/tokio-rs/tokio) 2.7.2 | MIT |
| [toml](https://github.com/toml-rs/toml) 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_datetime](https://github.com/toml-rs/toml) 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_parser](https://github.com/toml-rs/toml) 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| [toml_writer](https://github.com/toml-rs/toml) 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 |
| [transcribe-cpp](https://github.com/handy-computer/transcribe.cpp) 0.6.0 | MIT |
| [transcribe-cpp-sys](https://github.com/handy-computer/transcribe.cpp) 0.6.0 | MIT |
| [transcribe-cpp-types](https://github.com/handy-computer/transcribe.cpp) 0.6.0 | MIT |
| [tray-icon](https://github.com/tauri-apps/tray-icon) 0.27.0 | MIT OR Apache-2.0 |
| [ts-rs](https://github.com/Aleph-Alpha/ts-rs) 12.0.1 | MIT |
| [ts-rs-macros](https://github.com/Aleph-Alpha/ts-rs) 12.0.1 | MIT |
| [ttf-parser](https://github.com/harfbuzz/ttf-parser) 0.25.1 | MIT OR Apache-2.0 |
| [type1-encoding-parser](https://github.com/jrmuizel/type1-encoding-parser) 0.1.1 | MIT |
| [typeid](https://github.com/dtolnay/typeid) 1.0.3 | MIT OR Apache-2.0 |
| [typenum](https://github.com/paholg/typenum) 1.20.1 | MIT OR Apache-2.0 |
| [unicode-bidi](https://github.com/servo/unicode-bidi) 0.3.18 | MIT OR Apache-2.0 |
| [unicode-ident](https://github.com/dtolnay/unicode-ident) 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| [unicode-normalization](https://github.com/unicode-rs/unicode-normalization) 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| [unicode-properties](https://github.com/unicode-rs/unicode-properties) 0.1.5 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| [unicode-segmentation](https://github.com/unicode-rs/unicode-segmentation) 1.14.0 | MIT OR Apache-2.0 |
| [url](https://github.com/servo/rust-url) 2.5.9 | MIT OR Apache-2.0 |
| [urlpattern](https://github.com/denoland/rust-urlpattern) 0.6.0 | MIT |
| [utf8_iter](https://github.com/hsivonen/utf8_iter) 1.1.0 | Apache-2.0 OR MIT |
| [utf_types](https://github.com/hsivonen/utf_types) 1.0.0 | Apache-2.0 OR MIT |
| [uuid](https://github.com/uuid-rs/uuid) 1.29.3 | Apache-2.0 OR MIT |
| [walkdir](https://github.com/BurntSushi/walkdir) 2.5.1 | Unlicense/MIT |
| [web-time](https://github.com/daxpedda/web-time) 1.1.0 | MIT OR Apache-2.0 |
| [web_atoms](https://github.com/servo/html5ever) 0.3.0 | MIT OR Apache-2.0 |
| [webview2-com](https://github.com/wravery/webview2-rs) 0.39.1 | MIT |
| [webview2-com-macros](https://github.com/wravery/webview2-rs) 0.8.1 | MIT |
| [webview2-com-sys](https://github.com/wravery/webview2-rs) 0.39.1 | MIT |
| [weezl](https://github.com/image-rs/weezl) 0.1.12 | MIT OR Apache-2.0 |
| [winapi-util](https://github.com/BurntSushi/winapi-util) 0.1.11 | Unlicense OR MIT |
| [window-vibrancy](https://github.com/tauri-apps/tauri-plugin-vibrancy) 0.8.1 | Apache-2.0 OR MIT |
| [windows](https://github.com/microsoft/windows-rs) 0.62.2 | MIT OR Apache-2.0 |
| [windows-collections](https://github.com/microsoft/windows-rs) 0.3.2 | MIT OR Apache-2.0 |
| [windows-core](https://github.com/microsoft/windows-rs) 0.62.2 | MIT OR Apache-2.0 |
| [windows-future](https://github.com/microsoft/windows-rs) 0.3.2 | MIT OR Apache-2.0 |
| [windows-implement](https://github.com/microsoft/windows-rs) 0.60.2 | MIT OR Apache-2.0 |
| [windows-interface](https://github.com/microsoft/windows-rs) 0.59.3 | MIT OR Apache-2.0 |
| [windows-link](https://github.com/microsoft/windows-rs) 0.101.0 | MIT OR Apache-2.0 |
| [windows-link](https://github.com/microsoft/windows-rs) 0.2.1 | MIT OR Apache-2.0 |
| [windows-numerics](https://github.com/microsoft/windows-rs) 0.3.1 | MIT OR Apache-2.0 |
| [windows-result](https://github.com/microsoft/windows-rs) 0.4.1 | MIT OR Apache-2.0 |
| [windows-strings](https://github.com/microsoft/windows-rs) 0.5.1 | MIT OR Apache-2.0 |
| [windows-sys](https://github.com/microsoft/windows-rs) 0.101.0 | MIT OR Apache-2.0 |
| [windows-sys](https://github.com/microsoft/windows-rs) 0.61.2 | MIT OR Apache-2.0 |
| [windows-threading](https://github.com/microsoft/windows-rs) 0.2.1 | MIT OR Apache-2.0 |
| [windows-version](https://github.com/microsoft/windows-rs) 0.1.7 | MIT OR Apache-2.0 |
| [winnow](https://github.com/winnow-rs/winnow) 1.0.5 | MIT |
| [writeable](https://github.com/unicode-org/icu4x) 0.6.4 | Unicode-3.0 |
| [wry](https://github.com/tauri-apps/wry) 0.58.2 | Apache-2.0 OR MIT |
| [yoke](https://github.com/unicode-org/icu4x) 0.8.4 | Unicode-3.0 |
| [yoke-derive](https://github.com/unicode-org/icu4x) 0.8.4 | Unicode-3.0 |
| [zerofrom](https://github.com/unicode-org/icu4x) 0.1.8 | Unicode-3.0 |
| [zerofrom-derive](https://github.com/unicode-org/icu4x) 0.1.8 | Unicode-3.0 |
| [zeroize](https://github.com/RustCrypto/utils) 1.9.2 | Apache-2.0 OR MIT |
| [zerotrie](https://github.com/unicode-org/icu4x) 0.2.5 | Unicode-3.0 |
| [zerovec](https://github.com/unicode-org/icu4x) 0.11.9 | Unicode-3.0 |
| [zerovec-derive](https://github.com/unicode-org/icu4x) 0.11.7 | Unicode-3.0 |
| [zlib-rs](https://github.com/trifectatechfoundation/zlib-rs) 0.6.9 | Zlib |
| [zmij](https://github.com/dtolnay/zmij) 1.0.23 | MIT |
| [zstd](https://github.com/gyscos/zstd-rs) 0.13.6 | BSD-3-Clause |
| [zstd-safe](https://github.com/gyscos/zstd-rs) 7.4.2 | BSD-3-Clause |
| [zstd-sys](https://github.com/gyscos/zstd-rs) 2.2.0+zstd.1.6.0 | BSD-3-Clause AND BSD-2-Clause |

**In the Mac and Linux app: 124**

| Package | Licence |
| --- | --- |
| [async-broadcast](https://github.com/smol-rs/async-broadcast) 0.7.2 | MIT OR Apache-2.0 |
| [async-channel](https://github.com/smol-rs/async-channel) 2.5.0 | Apache-2.0 OR MIT |
| [async-executor](https://github.com/smol-rs/async-executor) 1.14.1 | Apache-2.0 OR MIT |
| [async-io](https://github.com/smol-rs/async-io) 2.6.0 | Apache-2.0 OR MIT |
| [async-lock](https://github.com/smol-rs/async-lock) 3.5.0 | Apache-2.0 OR MIT |
| [async-process](https://github.com/smol-rs/async-process) 2.6.0 | Apache-2.0 OR MIT |
| [async-recursion](https://github.com/dcchut/async-recursion) 1.2.0 | MIT OR Apache-2.0 |
| [async-signal](https://github.com/smol-rs/async-signal) 0.2.15 | Apache-2.0 OR MIT |
| [async-task](https://github.com/smol-rs/async-task) 4.8.0 | Apache-2.0 OR MIT |
| [async-trait](https://github.com/dtolnay/async-trait) 0.1.92 | MIT OR Apache-2.0 |
| [atk](https://github.com/gtk-rs/gtk3-rs) 0.19.0 | MIT |
| [atk-sys](https://github.com/gtk-rs/gtk3-rs) 0.19.0 | MIT |
| [atomic-waker](https://github.com/smol-rs/atomic-waker) 1.1.2 | Apache-2.0 OR MIT |
| [base16ct](https://github.com/RustCrypto/formats) 1.0.0 | Apache-2.0 OR MIT |
| [base64](https://github.com/marshallpierce/rust-base64) 0.21.7 | MIT OR Apache-2.0 |
| [block2](https://github.com/madsmtm/objc2) 0.6.2 | MIT |
| [blocking](https://github.com/smol-rs/blocking) 1.7.0 | Apache-2.0 OR MIT |
| [cairo-rs](https://github.com/gtk-rs/gtk-rs-core) 0.22.11 | MIT |
| [cairo-sys-rs](https://github.com/gtk-rs/gtk-rs-core) 0.22.9 | MIT |
| [concurrent-queue](https://github.com/smol-rs/concurrent-queue) 2.5.0 | Apache-2.0 OR MIT |
| [core-foundation](https://github.com/servo/core-foundation-rs) 0.10.1 | MIT OR Apache-2.0 |
| [core-foundation-sys](https://github.com/servo/core-foundation-rs) 0.8.7 | MIT OR Apache-2.0 |
| [core-graphics](https://github.com/servo/core-foundation-rs) 0.25.0 | MIT OR Apache-2.0 |
| [core-graphics-types](https://github.com/servo/core-foundation-rs) 0.2.0 | MIT OR Apache-2.0 |
| [cpubits](https://github.com/RustCrypto/utils) 0.1.1 | MIT OR Apache-2.0 |
| [crypto-bigint](https://github.com/RustCrypto/crypto-bigint) 0.7.12 | Apache-2.0 OR MIT |
| [der](https://github.com/RustCrypto/formats) 0.8.3 | Apache-2.0 OR MIT |
| [dispatch2](https://github.com/madsmtm/objc2) 0.3.1 | Zlib OR Apache-2.0 OR MIT |
| [dlopen2](https://github.com/OpenByteDev/dlopen2) 0.8.2 | MIT |
| [dlopen2_derive](https://github.com/OpenByteDev/dlopen2) 0.4.3 | MIT |
| [ecdsa](https://github.com/RustCrypto/signatures) 0.17.1 | Apache-2.0 OR MIT |
| [elliptic-curve](https://github.com/RustCrypto/traits) 0.14.3 | Apache-2.0 OR MIT |
| [embed_plist](https://github.com/nvzqz/embed-plist-rs) 1.2.2 | MIT OR Apache-2.0 |
| [endi](https://github.com/zeenix/endi) 1.1.1 | MIT |
| [enumflags2](https://github.com/meithecatte/enumflags2) 0.7.12 | MIT OR Apache-2.0 |
| [enumflags2_derive](https://github.com/meithecatte/enumflags2) 0.7.12 | MIT OR Apache-2.0 |
| [errno](https://github.com/lambda-fairy/rust-errno) 0.3.15 | MIT OR Apache-2.0 |
| [event-listener](https://github.com/smol-rs/event-listener) 5.4.2 | Apache-2.0 OR MIT |
| [event-listener-strategy](https://github.com/smol-rs/event-listener-strategy) 0.5.4 | Apache-2.0 OR MIT |
| [ff](https://github.com/zkcrypto/ff) 0.14.0 | MIT/Apache-2.0 |
| [field-offset](https://github.com/Diggsey/rust-field-offset) 0.3.6 | MIT OR Apache-2.0 |
| [foreign-types](https://github.com/sfackler/foreign-types) 0.5.0 | MIT/Apache-2.0 |
| [foreign-types-macros](https://github.com/sfackler/foreign-types) 0.2.4 | MIT/Apache-2.0 |
| [foreign-types-shared](https://github.com/sfackler/foreign-types) 0.3.1 | MIT/Apache-2.0 |
| [futures-channel](https://github.com/rust-lang/futures-rs) 0.3.34 | MIT OR Apache-2.0 |
| [futures-core](https://github.com/rust-lang/futures-rs) 0.3.34 | MIT OR Apache-2.0 |
| [futures-executor](https://github.com/rust-lang/futures-rs) 0.3.34 | MIT OR Apache-2.0 |
| [futures-io](https://github.com/rust-lang/futures-rs) 0.3.34 | MIT OR Apache-2.0 |
| [futures-lite](https://github.com/smol-rs/futures-lite) 2.7.0 | Apache-2.0 OR MIT |
| [futures-macro](https://github.com/rust-lang/futures-rs) 0.3.34 | MIT OR Apache-2.0 |
| [futures-sink](https://github.com/rust-lang/futures-rs) 0.3.34 | MIT OR Apache-2.0 |
| [futures-task](https://github.com/rust-lang/futures-rs) 0.3.34 | MIT OR Apache-2.0 |
| [futures-util](https://github.com/rust-lang/futures-rs) 0.3.34 | MIT OR Apache-2.0 |
| [gdk](https://github.com/gtk-rs/gtk3-rs) 0.19.0 | MIT |
| [gdk-pixbuf](https://github.com/gtk-rs/gtk-rs-core) 0.22.11 | MIT |
| [gdk-pixbuf-sys](https://github.com/gtk-rs/gtk-rs-core) 0.22.9 | MIT |
| [gdk-sys](https://github.com/gtk-rs/gtk3-rs) 0.19.0 | MIT |
| [gdkwayland-sys](https://github.com/gtk-rs/gtk3-rs) 0.19.0 | MIT |
| [gio](https://github.com/gtk-rs/gtk-rs-core) 0.22.11 | MIT |
| [gio-sys](https://github.com/gtk-rs/gtk-rs-core) 0.22.11 | MIT |
| [glib](https://github.com/gtk-rs/gtk-rs-core) 0.22.11 | MIT |
| [glib-macros](https://github.com/gtk-rs/gtk-rs-core) 0.22.11 | MIT |
| [glib-sys](https://github.com/gtk-rs/gtk-rs-core) 0.22.11 | MIT |
| [gobject-sys](https://github.com/gtk-rs/gtk-rs-core) 0.22.9 | MIT |
| [group](https://github.com/zkcrypto/group) 0.14.0 | MIT/Apache-2.0 |
| [gtk](https://github.com/gtk-rs/gtk3-rs) 0.19.0 | MIT |
| [gtk-sys](https://github.com/gtk-rs/gtk3-rs) 0.19.0 | MIT |
| [gtk3-macros](https://github.com/gtk-rs/gtk3-rs) 0.19.0 | MIT |
| [hex](https://github.com/KokaKiwi/rust-hex) 0.4.3 | MIT OR Apache-2.0 |
| [hmac](https://github.com/RustCrypto/MACs) 0.13.0 | MIT OR Apache-2.0 |
| [is-docker](https://github.com/TheLarkInn/is-docker) 0.2.0 | MIT |
| [is-wsl](https://github.com/TheLarkInn/is-wsl) 0.4.0 | MIT |
| [javascriptcore-rs](https://github.com/tauri-apps/javascriptcore-rs) 2.1.0 | MIT |
| [javascriptcore-rs-sys](https://github.com/tauri-apps/javascriptcore-rs) 2.1.0 | MIT |
| [libappindicator](https://crates.io/crates/libappindicator) 0.10.0 | Apache-2.0 OR MIT |
| [libappindicator-sys](https://crates.io/crates/libappindicator-sys) 0.10.0 | Apache-2.0 OR MIT |
| [libloading](https://github.com/nagisa/rust_libloading/) 0.9.1 | ISC |
| [linux-raw-sys](https://github.com/sunfishcode/linux-raw-sys) 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [memoffset](https://github.com/Gilnaa/memoffset) 0.9.1 | MIT |
| [objc2](https://github.com/madsmtm/objc2) 0.6.5 | MIT |
| [objc2-app-kit](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-foundation](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-graphics](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-encode](https://github.com/madsmtm/objc2) 4.1.0 | MIT |
| [objc2-exception-helper](https://github.com/madsmtm/objc2) 0.1.1 | Zlib OR Apache-2.0 OR MIT |
| [objc2-foundation](https://github.com/madsmtm/objc2) 0.3.2 | MIT |
| [objc2-io-surface](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-quartz-core](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-uniform-type-identifiers](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-user-notifications](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-web-kit](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [ordered-stream](https://github.com/danieldg/ordered-stream) 0.2.0 | MIT OR Apache-2.0 |
| [p256](https://github.com/RustCrypto/elliptic-curves) 0.14.0 | Apache-2.0 OR MIT |
| [pango](https://github.com/gtk-rs/gtk-rs-core) 0.22.9 | MIT |
| [pango-sys](https://github.com/gtk-rs/gtk-rs-core) 0.22.11 | MIT |
| [parking](https://github.com/smol-rs/parking) 2.2.1 | Apache-2.0 OR MIT |
| [piper](https://github.com/smol-rs/piper) 0.2.5 | MIT OR Apache-2.0 |
| [polling](https://github.com/smol-rs/polling) 3.12.0 | Apache-2.0 OR MIT |
| [primefield](https://github.com/RustCrypto/elliptic-curves) 0.14.0 | Apache-2.0 OR MIT |
| [primeorder](https://github.com/RustCrypto/elliptic-curves) 0.14.0 | Apache-2.0 OR MIT |
| [proc-macro-crate](https://github.com/bkchr/proc-macro-crate) 3.5.0 | MIT OR Apache-2.0 |
| [rfc6979](https://github.com/RustCrypto/signatures) 0.6.0 | Apache-2.0 OR MIT |
| [rustix](https://github.com/bytecodealliance/rustix) 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [sec1](https://github.com/RustCrypto/formats) 0.8.1 | Apache-2.0 OR MIT |
| [signal-hook-registry](https://github.com/vorner/signal-hook) 1.4.9 | MIT OR Apache-2.0 |
| [signature](https://github.com/RustCrypto/traits) 3.0.0 | Apache-2.0 OR MIT |
| [slab](https://github.com/tokio-rs/slab) 0.4.12 | MIT |
| [soup3](https://gitlab.gnome.org/World/Rust/soup3-rs) 0.9.0 | MIT |
| [soup3-sys](https://gitlab.gnome.org/World/Rust/soup3-rs) 0.9.0 | MIT |
| [swift-rs](https://github.com/Brendonovich/swift-rs) 1.0.9 | MIT OR Apache-2.0 |
| [toml_edit](https://github.com/toml-rs/toml) 0.25.21+spec-1.1.0 | MIT OR Apache-2.0 |
| [tracing](https://github.com/tokio-rs/tracing) 0.1.45 | MIT |
| [tracing-attributes](https://github.com/tokio-rs/tracing) 0.1.32 | MIT |
| [tracing-core](https://github.com/tokio-rs/tracing) 0.1.37 | MIT |
| [webkit2gtk](https://github.com/tauri-apps/webkit2gtk-rs) 3.1.0 | MIT |
| [webkit2gtk-sys](https://github.com/tauri-apps/webkit2gtk-rs) 3.1.0 | MIT |
| [wnaf](https://github.com/RustCrypto/elliptic-curves) 0.14.1 | Apache-2.0 OR MIT |
| [zbus](https://github.com/z-galaxy/zbus/) 5.19.0 | MIT |
| [zbus_macros](https://github.com/z-galaxy/zbus/) 5.19.0 | MIT |
| [zbus_names](https://github.com/z-galaxy/zbus/) 4.3.5 | MIT |
| [zcheapstr](https://github.com/z-galaxy/zcheapstr/) 1.4.0 | MIT |
| [zvariant](https://github.com/z-galaxy/zbus/) 5.15.1 | MIT |
| [zvariant_derive](https://github.com/z-galaxy/zbus/) 5.15.1 | MIT |
| [zvariant_utils](https://github.com/z-galaxy/zbus/) 4.2.0 | MIT |

**Only for building and testing: 96**

| Package | Licence |
| --- | --- |
| [autocfg](https://github.com/cuviper/autocfg) 1.5.2 | Apache-2.0 OR MIT |
| [bumpalo](https://github.com/fitzgen/bumpalo) 3.20.4 | MIT OR Apache-2.0 |
| [cargo_toml](https://gitlab.com/lib.rs/cargo_toml) 1.0.1 | Apache-2.0 OR MIT |
| [cc](https://github.com/rust-lang/cc-rs) 1.14.0 | MIT OR Apache-2.0 |
| [cesu8](https://github.com/emk/cesu8-rs) 1.1.0 | Apache-2.0/MIT |
| [cfg-expr](https://github.com/EmbarkStudios/cfg-expr) 0.20.11 | MIT OR Apache-2.0 |
| [cmake](https://github.com/rust-lang/cmake-rs) 0.1.58 | MIT OR Apache-2.0 |
| [combine](https://github.com/Marwes/combine) 4.6.10 | MIT |
| [embed-resource](https://github.com/nabijaczleweli/rust-embed-resource) 3.0.12 | MIT |
| [find-msvc-tools](https://github.com/rust-lang/cc-rs) 0.1.18 | MIT OR Apache-2.0 |
| [hermit-abi](https://github.com/hermit-os/hermit-rs) 0.5.3 | MIT OR Apache-2.0 |
| [http-body](https://github.com/hyperium/http-body) 1.1.0 | MIT |
| [http-body-util](https://github.com/hyperium/http-body) 0.1.5 | MIT |
| [httparse](https://github.com/seanmonstar/httparse) 1.10.1 | MIT OR Apache-2.0 |
| [hyper](https://github.com/hyperium/hyper) 1.13.1 | MIT |
| [hyper-util](https://github.com/hyperium/hyper-util) 0.1.22 | MIT |
| [ipnet](https://github.com/krisprice/ipnet) 2.12.3 | MIT OR Apache-2.0 |
| [jni](https://github.com/jni-rs/jni-rs) 0.21.1 | MIT/Apache-2.0 |
| [jni-sys](https://github.com/jni-rs/jni-sys) 0.3.1 | MIT OR Apache-2.0 |
| [jni-sys](https://github.com/jni-rs/jni-sys) 0.4.1 | MIT OR Apache-2.0 |
| [jni-sys-macros](https://github.com/jni-rs/jni-sys) 0.4.1 | MIT OR Apache-2.0 |
| [jobserver](https://github.com/rust-lang/jobserver-rs) 0.1.35 | MIT OR Apache-2.0 |
| [js-sys](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/js-sys) 0.3.107 | MIT OR Apache-2.0 |
| [libredox](https://gitlab.redox-os.org/redox-os/libredox.git) 0.1.25 | MIT |
| [link-section](https://github.com/mmastrac/linktime) 0.19.4 | Apache-2.0 OR MIT |
| [ndk](https://github.com/rust-mobile/ndk) 0.9.0 | MIT OR Apache-2.0 |
| [ndk-context](https://github.com/rust-windowing/android-ndk-rs) 0.1.1 | MIT OR Apache-2.0 |
| [ndk-sys](https://github.com/rust-mobile/ndk) 0.6.0+11769913 | MIT OR Apache-2.0 |
| [num_enum](https://github.com/illicitonion/num_enum) 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| [num_enum_derive](https://github.com/illicitonion/num_enum) 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| [objc2-cloud-kit](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-data](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-image](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-location](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-core-text](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [objc2-ui-kit](https://github.com/madsmtm/objc2) 0.3.2 | Zlib OR Apache-2.0 OR MIT |
| [phf_codegen](https://github.com/rust-phf/rust-phf) 0.14.0 | MIT |
| [pkg-config](https://github.com/rust-lang/pkg-config-rs) 0.3.34 | MIT OR Apache-2.0 |
| [r-efi](https://github.com/r-efi/r-efi) 5.3.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| [r-efi](https://github.com/r-efi/r-efi) 7.2.0 | MIT OR Apache-2.0 OR LGPL-2.1-or-later |
| [redox_syscall](https://gitlab.redox-os.org/redox-os/syscall) 0.5.18 | MIT |
| [redox_users](https://gitlab.redox-os.org/redox-os/users) 0.5.3 | MIT |
| [reqwest](https://github.com/seanmonstar/reqwest) 0.13.5 | MIT OR Apache-2.0 |
| [rsqlite-vfs](https://github.com/Spxg/sqlite-wasm-rs) 0.2.0 | MIT |
| [rustc_version](https://github.com/djc/rustc-version-rs) 0.4.1 | MIT OR Apache-2.0 |
| [rustversion](https://github.com/dtolnay/rustversion) 1.0.23 | MIT OR Apache-2.0 |
| [shlex](https://github.com/comex/rust-shlex) 2.0.1 | MIT OR Apache-2.0 |
| [sqlite-wasm-rs](https://github.com/Spxg/sqlite-wasm-rs) 0.6.3 | MIT |
| [static_vcruntime](https://github.com/ChrisDenton/static_vcruntime) 3.0.0 | MIT OR Apache-2.0 OR Zlib |
| [string_cache_codegen](https://github.com/servo/string-cache) 0.11.2 | MIT OR Apache-2.0 |
| [sync_wrapper](https://github.com/Actyx/sync_wrapper) 1.0.3 | Apache-2.0 |
| [system-deps](https://github.com/gdesmott/system-deps) 7.0.8 | MIT OR Apache-2.0 |
| [system-deps](https://github.com/gdesmott/system-deps) 9.0.1 | MIT OR Apache-2.0 |
| [tao-macros](https://github.com/tauri-apps/tao) 0.1.4 | MIT OR Apache-2.0 |
| [target-lexicon](https://github.com/bytecodealliance/target-lexicon) 0.13.5 | Apache-2.0 WITH LLVM-exception |
| [tauri-build](https://github.com/tauri-apps/tauri) 2.8.1 | Apache-2.0 OR MIT |
| [tauri-plugin](https://github.com/tauri-apps/tauri) 2.8.1 | Apache-2.0 OR MIT |
| [tauri-winres](https://github.com/tauri-apps/winres) 0.3.7 | MIT |
| [thiserror](https://github.com/dtolnay/thiserror) 1.0.69 | MIT OR Apache-2.0 |
| [thiserror-impl](https://github.com/dtolnay/thiserror) 1.0.69 | MIT OR Apache-2.0 |
| [tokio-util](https://github.com/tokio-rs/tokio) 0.7.20 | MIT |
| [tower](https://github.com/tower-rs/tower) 0.5.3 | MIT |
| [tower-http](https://github.com/tower-rs/tower-http) 0.6.11 | MIT |
| [tower-layer](https://github.com/tower-rs/tower) 0.3.3 | MIT |
| [tower-service](https://github.com/tower-rs/tower) 0.3.3 | MIT |
| [try-lock](https://github.com/seanmonstar/try-lock) 0.2.5 | MIT |
| [uds_windows](https://github.com/haraldh/rust_uds_windows) 1.2.1 | MIT |
| [vcpkg](https://github.com/mcgoo/vcpkg-rs) 0.2.15 | MIT/Apache-2.0 |
| [version-compare](https://gitlab.com/timvisee/version-compare) 0.2.1 | MIT |
| [version_check](https://github.com/SergioBenitez/version_check) 0.9.5 | MIT/Apache-2.0 |
| [vswhom](https://github.com/nabijaczleweli/vswhom.rs) 0.1.0 | MIT |
| [vswhom-sys](https://github.com/nabijaczleweli/vswhom-sys.rs) 0.1.3 | MIT |
| [want](https://github.com/seanmonstar/want) 0.3.2 | MIT |
| [wasi](https://github.com/bytecodealliance/wasi) 0.11.1+wasi-snapshot-preview1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [wasip2](https://github.com/bytecodealliance/wasi-rs) 1.0.4+wasi-0.2.12 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| [wasm-bindgen](https://github.com/wasm-bindgen/wasm-bindgen) 0.2.130 | MIT OR Apache-2.0 |
| [wasm-bindgen-futures](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/futures) 0.4.80 | MIT OR Apache-2.0 |
| [wasm-bindgen-macro](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/macro) 0.2.130 | MIT OR Apache-2.0 |
| [wasm-bindgen-macro-support](https://github.com/wasm-bindgen/wasm-bindgen/tree/main/crates/macro-support) 0.2.130 | MIT OR Apache-2.0 |
| [wasm-bindgen-shared](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/shared) 0.2.130 | MIT OR Apache-2.0 |
| [wasm-streams](https://github.com/MattiasBuelens/wasm-streams/) 0.5.0 | MIT OR Apache-2.0 |
| [web-sys](https://github.com/wasm-bindgen/wasm-bindgen/tree/master/crates/web-sys) 0.3.107 | MIT OR Apache-2.0 |
| [winapi](https://github.com/retep998/winapi-rs) 0.3.9 | MIT/Apache-2.0 |
| [winapi-i686-pc-windows-gnu](https://github.com/retep998/winapi-rs) 0.4.0 | MIT/Apache-2.0 |
| [winapi-x86_64-pc-windows-gnu](https://github.com/retep998/winapi-rs) 0.4.0 | MIT/Apache-2.0 |
| [windows-sys](https://github.com/microsoft/windows-rs) 0.45.0 | MIT OR Apache-2.0 |
| [windows-targets](https://github.com/microsoft/windows-rs) 0.42.2 | MIT OR Apache-2.0 |
| [windows_aarch64_gnullvm](https://github.com/microsoft/windows-rs) 0.42.2 | MIT OR Apache-2.0 |
| [windows_aarch64_msvc](https://github.com/microsoft/windows-rs) 0.42.2 | MIT OR Apache-2.0 |
| [windows_i686_gnu](https://github.com/microsoft/windows-rs) 0.42.2 | MIT OR Apache-2.0 |
| [windows_i686_msvc](https://github.com/microsoft/windows-rs) 0.42.2 | MIT OR Apache-2.0 |
| [windows_x86_64_gnu](https://github.com/microsoft/windows-rs) 0.42.2 | MIT OR Apache-2.0 |
| [windows_x86_64_gnullvm](https://github.com/microsoft/windows-rs) 0.42.2 | MIT OR Apache-2.0 |
| [windows_x86_64_msvc](https://github.com/microsoft/windows-rs) 0.42.2 | MIT OR Apache-2.0 |
| [winreg](https://github.com/gentoo90/winreg-rs) 0.56.0 | MIT |
| [wit-bindgen](https://github.com/bytecodealliance/wit-bindgen) 0.57.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |

### Interface

**In the Windows app: 27**

| Package | Licence |
| --- | --- |
| [@codemirror/commands](https://www.npmjs.com/package/@codemirror/commands) 6.11.2 | MIT |
| [@codemirror/language](https://www.npmjs.com/package/@codemirror/language) 6.13.1 | MIT |
| [@codemirror/state](https://www.npmjs.com/package/@codemirror/state) 6.7.6 | MIT |
| [@codemirror/streamparser](https://www.npmjs.com/package/@codemirror/streamparser) 6.0.0 | MIT |
| [@codemirror/view](https://www.npmjs.com/package/@codemirror/view) 6.44.3 | MIT |
| [@fontsource-variable/geist](https://www.npmjs.com/package/@fontsource-variable/geist) 5.3.1 | OFL-1.1 |
| [@fontsource-variable/geist-mono](https://www.npmjs.com/package/@fontsource-variable/geist-mono) 5.3.1 | OFL-1.1 |
| [@lezer/common](https://www.npmjs.com/package/@lezer/common) 1.5.7 | MIT |
| [@lezer/highlight](https://www.npmjs.com/package/@lezer/highlight) 1.2.5 | MIT |
| [@lezer/lr](https://www.npmjs.com/package/@lezer/lr) 1.4.14 | MIT |
| [@marijn/find-cluster-break](https://www.npmjs.com/package/@marijn/find-cluster-break) 1.0.4 | MIT |
| [@tauri-apps/api](https://www.npmjs.com/package/@tauri-apps/api) 2.13.0 | Apache-2.0 OR MIT |
| [@xterm/addon-fit](https://www.npmjs.com/package/@xterm/addon-fit) 0.11.0 | MIT |
| [@xterm/addon-search](https://www.npmjs.com/package/@xterm/addon-search) 0.16.0 | MIT |
| [@xterm/addon-unicode11](https://www.npmjs.com/package/@xterm/addon-unicode11) 0.9.0 | MIT |
| [@xterm/addon-web-links](https://www.npmjs.com/package/@xterm/addon-web-links) 0.12.0 | MIT |
| [@xterm/addon-webgl](https://www.npmjs.com/package/@xterm/addon-webgl) 0.19.0 | MIT |
| [@xterm/xterm](https://www.npmjs.com/package/@xterm/xterm) 6.0.0 | MIT |
| [crelt](https://www.npmjs.com/package/crelt) 1.0.7 | MIT |
| [marked](https://www.npmjs.com/package/marked) 18.4.1 | MIT |
| [pdfjs-dist](https://www.npmjs.com/package/pdfjs-dist) 6.5.438 | Apache-2.0 |
| [react](https://www.npmjs.com/package/react) 19.3.1 | MIT |
| [react-dom](https://www.npmjs.com/package/react-dom) 19.3.1 | MIT |
| [scheduler](https://www.npmjs.com/package/scheduler) 0.28.0 | MIT |
| [style-mod](https://www.npmjs.com/package/style-mod) 4.1.5 | MIT |
| [temml](https://www.npmjs.com/package/temml) 0.14.1 | MIT |
| [w3c-keyname](https://www.npmjs.com/package/w3c-keyname) 2.2.8 | MIT |

**Only for building and testing: 80**

| Package | Licence |
| --- | --- |
| [@napi-rs/canvas](https://www.npmjs.com/package/@napi-rs/canvas) 1.2.1 | MIT |
| [@napi-rs/canvas-android-arm64](https://www.npmjs.com/package/@napi-rs/canvas-android-arm64) 1.2.1 | MIT |
| [@napi-rs/canvas-darwin-arm64](https://www.npmjs.com/package/@napi-rs/canvas-darwin-arm64) 1.2.1 | MIT |
| [@napi-rs/canvas-darwin-x64](https://www.npmjs.com/package/@napi-rs/canvas-darwin-x64) 1.2.1 | MIT |
| [@napi-rs/canvas-linux-arm-gnueabihf](https://www.npmjs.com/package/@napi-rs/canvas-linux-arm-gnueabihf) 1.2.1 | MIT |
| [@napi-rs/canvas-linux-arm64-gnu](https://www.npmjs.com/package/@napi-rs/canvas-linux-arm64-gnu) 1.2.1 | MIT |
| [@napi-rs/canvas-linux-arm64-musl](https://www.npmjs.com/package/@napi-rs/canvas-linux-arm64-musl) 1.2.1 | MIT |
| [@napi-rs/canvas-linux-riscv64-gnu](https://www.npmjs.com/package/@napi-rs/canvas-linux-riscv64-gnu) 1.2.1 | MIT |
| [@napi-rs/canvas-linux-x64-gnu](https://www.npmjs.com/package/@napi-rs/canvas-linux-x64-gnu) 1.2.1 | MIT |
| [@napi-rs/canvas-linux-x64-musl](https://www.npmjs.com/package/@napi-rs/canvas-linux-x64-musl) 1.2.1 | MIT |
| [@napi-rs/canvas-win32-arm64-msvc](https://www.npmjs.com/package/@napi-rs/canvas-win32-arm64-msvc) 1.2.1 | MIT |
| [@napi-rs/canvas-win32-x64-msvc](https://www.npmjs.com/package/@napi-rs/canvas-win32-x64-msvc) 1.2.1 | MIT |
| [@oxc-project/types](https://www.npmjs.com/package/@oxc-project/types) 0.161.0 | MIT |
| [@rolldown/binding-android-arm-eabi](https://www.npmjs.com/package/@rolldown/binding-android-arm-eabi) 1.4.0 | MIT |
| [@rolldown/binding-android-arm64](https://www.npmjs.com/package/@rolldown/binding-android-arm64) 1.4.0 | MIT |
| [@rolldown/binding-darwin-arm64](https://www.npmjs.com/package/@rolldown/binding-darwin-arm64) 1.4.0 | MIT |
| [@rolldown/binding-darwin-x64](https://www.npmjs.com/package/@rolldown/binding-darwin-x64) 1.4.0 | MIT |
| [@rolldown/binding-freebsd-x64](https://www.npmjs.com/package/@rolldown/binding-freebsd-x64) 1.4.0 | MIT |
| [@rolldown/binding-linux-arm-gnueabihf](https://www.npmjs.com/package/@rolldown/binding-linux-arm-gnueabihf) 1.4.0 | MIT |
| [@rolldown/binding-linux-arm64-gnu](https://www.npmjs.com/package/@rolldown/binding-linux-arm64-gnu) 1.4.0 | MIT |
| [@rolldown/binding-linux-arm64-musl](https://www.npmjs.com/package/@rolldown/binding-linux-arm64-musl) 1.4.0 | MIT |
| [@rolldown/binding-linux-ppc64-gnu](https://www.npmjs.com/package/@rolldown/binding-linux-ppc64-gnu) 1.4.0 | MIT |
| [@rolldown/binding-linux-s390x-gnu](https://www.npmjs.com/package/@rolldown/binding-linux-s390x-gnu) 1.4.0 | MIT |
| [@rolldown/binding-linux-x64-gnu](https://www.npmjs.com/package/@rolldown/binding-linux-x64-gnu) 1.4.0 | MIT |
| [@rolldown/binding-linux-x64-musl](https://www.npmjs.com/package/@rolldown/binding-linux-x64-musl) 1.4.0 | MIT |
| [@rolldown/binding-openharmony-arm64](https://www.npmjs.com/package/@rolldown/binding-openharmony-arm64) 1.4.0 | MIT |
| [@rolldown/binding-wasm32-wasi](https://www.npmjs.com/package/@rolldown/binding-wasm32-wasi) 1.4.0 | MIT |
| [@rolldown/binding-win32-arm64-msvc](https://www.npmjs.com/package/@rolldown/binding-win32-arm64-msvc) 1.4.0 | MIT |
| [@rolldown/binding-win32-x64-msvc](https://www.npmjs.com/package/@rolldown/binding-win32-x64-msvc) 1.4.0 | MIT |
| [@rolldown/pluginutils](https://www.npmjs.com/package/@rolldown/pluginutils) 1.1.2 | MIT |
| [@types/react](https://www.npmjs.com/package/@types/react) 19.3.4 | MIT |
| [@types/react-dom](https://www.npmjs.com/package/@types/react-dom) 19.3.0 | MIT |
| [@typescript/typescript-aix-ppc64](https://www.npmjs.com/package/@typescript/typescript-aix-ppc64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-darwin-arm64](https://www.npmjs.com/package/@typescript/typescript-darwin-arm64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-darwin-x64](https://www.npmjs.com/package/@typescript/typescript-darwin-x64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-freebsd-arm64](https://www.npmjs.com/package/@typescript/typescript-freebsd-arm64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-freebsd-x64](https://www.npmjs.com/package/@typescript/typescript-freebsd-x64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-linux-arm](https://www.npmjs.com/package/@typescript/typescript-linux-arm) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-linux-arm64](https://www.npmjs.com/package/@typescript/typescript-linux-arm64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-linux-loong64](https://www.npmjs.com/package/@typescript/typescript-linux-loong64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-linux-mips64el](https://www.npmjs.com/package/@typescript/typescript-linux-mips64el) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-linux-ppc64](https://www.npmjs.com/package/@typescript/typescript-linux-ppc64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-linux-riscv64](https://www.npmjs.com/package/@typescript/typescript-linux-riscv64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-linux-s390x](https://www.npmjs.com/package/@typescript/typescript-linux-s390x) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-linux-x64](https://www.npmjs.com/package/@typescript/typescript-linux-x64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-netbsd-arm64](https://www.npmjs.com/package/@typescript/typescript-netbsd-arm64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-netbsd-x64](https://www.npmjs.com/package/@typescript/typescript-netbsd-x64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-openbsd-arm64](https://www.npmjs.com/package/@typescript/typescript-openbsd-arm64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-openbsd-x64](https://www.npmjs.com/package/@typescript/typescript-openbsd-x64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-sunos-x64](https://www.npmjs.com/package/@typescript/typescript-sunos-x64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-win32-arm64](https://www.npmjs.com/package/@typescript/typescript-win32-arm64) 7.0.2 | Apache-2.0 |
| [@typescript/typescript-win32-x64](https://www.npmjs.com/package/@typescript/typescript-win32-x64) 7.0.2 | Apache-2.0 |
| [@vitejs/plugin-react](https://www.npmjs.com/package/@vitejs/plugin-react) 6.3.1 | MIT |
| [axe-core](https://www.npmjs.com/package/axe-core) 4.14.1 | MPL-2.0 |
| [csstype](https://www.npmjs.com/package/csstype) 3.2.4 | MIT |
| [detect-libc](https://www.npmjs.com/package/detect-libc) 2.1.2 | Apache-2.0 |
| [fdir](https://www.npmjs.com/package/fdir) 6.5.0 | MIT |
| [fsevents](https://www.npmjs.com/package/fsevents) 2.3.3 | MIT |
| [lightningcss](https://www.npmjs.com/package/lightningcss) 1.33.0 | MPL-2.0 |
| [lightningcss-android-arm64](https://www.npmjs.com/package/lightningcss-android-arm64) 1.33.0 | MPL-2.0 |
| [lightningcss-darwin-arm64](https://www.npmjs.com/package/lightningcss-darwin-arm64) 1.33.0 | MPL-2.0 |
| [lightningcss-darwin-x64](https://www.npmjs.com/package/lightningcss-darwin-x64) 1.33.0 | MPL-2.0 |
| [lightningcss-freebsd-x64](https://www.npmjs.com/package/lightningcss-freebsd-x64) 1.33.0 | MPL-2.0 |
| [lightningcss-linux-arm-gnueabihf](https://www.npmjs.com/package/lightningcss-linux-arm-gnueabihf) 1.33.0 | MPL-2.0 |
| [lightningcss-linux-arm64-gnu](https://www.npmjs.com/package/lightningcss-linux-arm64-gnu) 1.33.0 | MPL-2.0 |
| [lightningcss-linux-arm64-musl](https://www.npmjs.com/package/lightningcss-linux-arm64-musl) 1.33.0 | MPL-2.0 |
| [lightningcss-linux-x64-gnu](https://www.npmjs.com/package/lightningcss-linux-x64-gnu) 1.33.0 | MPL-2.0 |
| [lightningcss-linux-x64-musl](https://www.npmjs.com/package/lightningcss-linux-x64-musl) 1.33.0 | MPL-2.0 |
| [lightningcss-win32-arm64-msvc](https://www.npmjs.com/package/lightningcss-win32-arm64-msvc) 1.33.0 | MPL-2.0 |
| [lightningcss-win32-x64-msvc](https://www.npmjs.com/package/lightningcss-win32-x64-msvc) 1.33.0 | MPL-2.0 |
| [nanoid](https://www.npmjs.com/package/nanoid) 3.3.20 | MIT |
| [napi-windows-process-start-time](https://www.npmjs.com/package/napi-windows-process-start-time) 0.1.0 | MIT |
| [picocolors](https://www.npmjs.com/package/picocolors) 1.1.1 | ISC |
| [picomatch](https://www.npmjs.com/package/picomatch) 4.0.7 | MIT |
| [postcss](https://www.npmjs.com/package/postcss) 8.5.35 | MIT |
| [rolldown](https://www.npmjs.com/package/rolldown) 1.4.0 | MIT |
| [source-map-js](https://www.npmjs.com/package/source-map-js) 1.3.0 | BSD-3-Clause |
| [tinyglobby](https://www.npmjs.com/package/tinyglobby) 0.2.17 | MIT |
| [typescript](https://www.npmjs.com/package/typescript) 7.0.2 | Apache-2.0 |
| [vite](https://www.npmjs.com/package/vite) 8.4.3 | MIT |
