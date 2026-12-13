# Research: GPUI + shared Rust core stack (verified 2026-12-12)

Method: every version and date below was read on 2026-12-12 from the crates.io API (`https://crates.io/api/v1/crates/<name>`), from shallow clones of the primary repositories, or from published `.crate` archives. Advisories come from a clone of `rustsec/advisory-db`. Commits read:

| Source | Commit / snapshot |
|---|---|
| zed-industries/gpui | `c357554399fd713224c7d63dc68bfce79c799cbf` (main, 2026-12-12) |
| longbridge/gpui-component (now gpui-kit) | `e4017e99e9bf629be9122f70dd29906b9c702b71` |
| tauri-apps/wry | `eb9c719f957bb43c5d5507647ee56ebde6d76801` |
| LaurenzV/hayro | `8057cff76d890350a9b004c455f044637983ea74` |
| mozilla/uniffi-rs | `584e99cffb10f9c2a40b61f4b50ef3ee97dba2ff` |
| rustsec/advisory-db | `9af89d8dc6de67777f9d58b78106c8add835ea2b` (last commit 2026-12-11) |

"Not verified" means I could not confirm the point from a primary source.

---

## 1. GPUI today

**Recommendation:** depend on the crates.io release `gpui = "=0.3.0"` and `gpui_platform = "=0.3.0"`, pinned exactly. Or depend on `gpui-kit` 0.13, which pins them for you. Expect breaking changes on every minor release, and track the latest stable Rust.

- **How it is published.** GPUI now lives in its own repository, https://github.com/zed-industries/gpui, and is published to crates.io:
  - `gpui` 0.3.0 was released on 2026-12-09 (https://crates.io/crates/gpui). Earlier versions: 0.2.2 (2025-10-22), 0.2.0 (2025-10-09) and 0.1.0 (2022).
  - It is split into `gpui_platform` 0.3.0 plus the backend crates `gpui_platform_macos`, `gpui_platform_windows`, `gpui_platform_linux` and `gpui_platform_web`, and the renderer crates `gpui_renderer_wgpu` and `gpui_renderer_d3d11` (workspace `Cargo.toml` in the repository).
  - `crates/gpui` no longer exists in zed-industries/zed (the GitHub API returns 404). Zed itself depends on GPUI as a git dependency: `gpui = { git = "https://github.com/zed-industries/gpui", rev = "66c3bc71…" }` (https://github.com/zed-industries/zed/blob/main/Cargo.toml, line 505).
- **Licence:** Apache-2.0 (https://github.com/zed-industries/gpui/blob/main/LICENSE-APACHE, README "License").
- **Rust version:** the README says "GPUI makes no guarantees about a minimum supported Rust version (MSRV) and tracks the latest stable release". The repository's `rust-toolchain.toml` pins channel `1.100.0`. Edition 2024.
- **Stability:** the README's "Pre-1.0 Status" says "releases can include breaking API changes". `RELEASE_NOTES.md` on main already lists several breaking changes queued after 0.3.0: crate renames, removal of screen capture, `WindowParams::bounds` becoming `window_bounds`, accesskit 0.24 to 0.25. The README also suggests optional `[patch.crates-io]` forks (calloop, khronos-egl) for Linux bugs.
- **Platforms** (website `Platforms.tsx` and `docs/src/platforms/*.md` in the repository; https://gpui.rs/docs/platforms/…):
  - **macOS:** Metal. Building needs full Xcode for the Metal shader tools, or the `runtime_shaders` feature. You must enable `font-kit` on `gpui_platform` for text.
  - **Windows:** shipped. It uses Win32 windows, Direct3D 11 graphics and DirectWrite text. `gpui_platform_windows` has `default = ["gpui/default", "d3d11"]`, and this holds in the published 0.3.0 crate too. Release builds use `fxc.exe` from the Windows SDK. The MSVC toolchain is needed; GNU is not covered.
  - **Linux:** wgpu on X11 or Wayland, through a Vulkan or OpenGL adapter. Enable `wayland` and/or `x11`. Wayland is chosen when `WAYLAND_DISPLAY` is set. Wayland needs an `xdg-shell` compositor, and native file dialogs need `xdg-desktop-portal`.
  - **Web:** wgpu in WebAssembly. **iOS:** experimental.
  - Showcased apps: Zed and Delta, plus OpenLogi on Windows and GitComet on Linux.
- **0.3.0 compared with main:** dragging files *out* of a window on Windows (#316) is in "Unreleased", so it is not in 0.3.0. Dropping files *into* a window (`ExternalPaths`, `FileDropEvent`) is in the 0.3.0 crate (`gpui-0.3.0/src/window.rs`, `interactive.rs`).

## 2. Widgets: gpui-component, now "GPUI Kit"

**Recommendation:** use `gpui-kit` 0.13 (Apache-2.0). It covers almost every widget the app needs. Build a PDF view yourself or start from `gpui-pdf`. Treat the webview as a weak point (see Q3).

- **Rename.** longbridge/gpui-component is now **GPUI Kit** (https://github.com/longbridge/gpui-kit; the old URL redirects). Crates, all 0.13.0, released 2026-12-07, Apache-2.0:
  - `gpui-kit` is the umbrella crate.
  - `gpui-component` is the styled layer.
  - `gpui-base` is the unstyled behaviour layer.
  - `gpui-webview` and `gpui-shell` (a JavaScript extension runtime) are separate.

  The README still says `gpui-kit = "0.12"` in its examples, while crates.io has 0.13.0.
- **GPUI pin.** The workspace `Cargo.toml` has `gpui = { version = "=0.3.0" }` and `gpui_platform = "=0.3.0"`. There is an optional `gpui-fast` backend: Longbridge's own GPUI fork, `gpui-fast` 0.1.22 (https://github.com/longbridge/gpui-fast).
- **Production use:** Longbridge Pro desktop (README "Showcase").
- **Coverage.** Sources: README "Features" and the module list in `crates/component/src` and `crates/base/src`.

  | Need | Status | Where |
  |---|---|---|
  | Tree | yes | `tree.rs` (base and component) |
  | Virtualised list, list with items of different heights | yes | `virtual_list.rs`, `list/` |
  | Data table with virtual scrolling and resizable columns | yes | `table/` |
  | Tabs and dock layout (resizable panels, draggable tabs, nested splits, serializable) | yes | `tab/`, `dock/` |
  | Resizable split panes | yes | `resizable.rs` |
  | Text input, textarea, code editor (Tree-sitter highlighting and LSP hooks, "200K lines"); syntect is an optional feature | yes | `input/` (`input.rs`, `textarea.rs`, `editor.rs`) |
  | Menus: app menu bar, context menu, dropdown, popup, native menu | yes | `menu/`, `native_menu/` |
  | Dialogs, alert dialogs, sheet | yes | `dialog/`, `sheet.rs` |
  | Markdown and HTML rendering | yes | `text/`, `base/src/text/markdown_ext.rs` |
  | Syntax highlighting | yes | `highlighter/` |
  | Diff view | yes | `diff/` |
  | Settings UI (pages, groups, fields) | yes | `setting/` |
  | Chat pieces: message, bubble, message scroller, attachment | yes | `message.rs`, `bubble.rs`, `message_scroller.rs`, `attachment.rs` |
  | Notifications, tooltips, title bar, sidebar, command palette | yes | various |
  | Keyboard shortcuts and keymaps | yes, from GPUI itself (actions and key bindings) | `kbd.rs` shows keys |
  | Multiple windows | yes, from GPUI (`move_entity_between_windows.rs`, `window.rs` examples) | |
  | Drag and drop of files from the OS | yes, from GPUI (`ExternalPaths`); copied files reach inputs as `ExternalPaths` | `input/input.rs`, line 533 |
  | Accessibility | AccessKit | |
  | WebAssembly | yes | |

- **Other GPUI libraries** listed by https://github.com/zed-industries/awesome-gpui (`projects/*.json`):
  - adabraka-ui, Base GPUI, Bezel, gpui-hero, gpuicn, hyuskui, guise, Liora, HIG for GPUI.
  - Single-purpose: **gpui-pdf** (https://github.com/packetThrower/zorite/tree/main/crates/gpui-pdf): page-virtualised PDF viewing on hayro, with zoom, navigation and full-text search. Also gpui-router, gpui-nav, gpui-storybook, gpui-video-player, plotters-gpui.

  None comes close to GPUI Kit's breadth. That is a judgment from the descriptions; I did not check their maturity.

## 3. Embedded web view in a GPUI app

**Recommendation:** usable on macOS and Windows. On Linux it forces the app onto X11/XWayland. Do not count on it for an embedded page over which GPUI popovers must draw, unless you adopt `gpui-fast`. If you keep it, enforce the network block as a stack: navigation handler, plus CSP on custom-protocol responses, plus a dead proxy. Treat the result as unproven until it is tested.

- **`gpui-webview` 0.13.0** (formerly `gpui-wry`; https://github.com/longbridge/gpui-kit/tree/main/crates/webview, its README) is built on `wry` 0.57.3. The latest wry is 0.58.2 (2026-11-26). The README calls it "still experimental with limited features".

  | Platform | Engine | GPUI overlays above the page |
  |---|---|---|
  | macOS | WKWebView | only with `gpui-fast` |
  | Windows | WebView2 | "Not yet; the WebView covers overlays" |
  | Linux X11 / XWayland | WebKitGTK | with `gpui-fast` |
  | Linux Wayland | none | "Not supported; run on XWayland". `WebView::build()` returns an error on a Wayland window, and the app must start with `WindowingModes::X11`. |

  On upstream GPUI (`gpui-pre`), the native view covers popovers, dialogs, menus and tooltips, and it cannot be clipped by a scroll container.
- **Linux dependencies.** It pulls `gtk` 0.18 and `gdkx11` 0.18. These are the gtk-rs GTK3 bindings, flagged unmaintained by RUSTSEC-2024-0415 (gtk), -0412 (gdk), -0417 (gdkx11), -0418 (gdk-sys), -0420 (gtk-sys) and -0413 (atk). `glib` has an unsoundness advisory, RUSTSEC-2024-0429. The advisories for gtk-rs GTK3 are informational (unmaintained); the glib one is "unsound".
- **wry builder access.** `gpui_webview::WebView::build(builder: wry::WebViewBuilder, …)` takes a full wry builder (`crates/webview/src/lib.rs`, line 199), so every wry option below is available.
- **What wry offers** (`src/lib.rs` at the commit above):
  - `with_custom_protocol` / `with_asynchronous_custom_protocol`: the handler returns a full `http::Response`, so you can set headers such as `Content-Security-Policy`. The page origin is `scheme://…` on macOS and Linux, and `http(s)://scheme.…` on Windows.
  - `with_navigation_handler(Fn(String) -> bool)`: "decide if incoming url is allowed to navigate". This covers **navigations only**.
  - `with_new_window_req_handler`, `with_download_started_handler`.
  - `with_ipc_handler`: the JavaScript-to-host bridge, called as `window.ipc.postMessage("…")`. On Linux, an iframe's request URL is replaced by the main frame URL.
  - `with_initialization_script`.
  - `with_incognito`: needs WebView2 ≥ 101.0.1210.39 on Windows.
  - `with_javascript_disabled`.
  - `with_proxy_config` (HTTP CONNECT or SOCKS5): needs macOS 14+ and the `mac-proxy` feature.
- **Network block: no general request-interception API.** WebView2's `WebResourceRequested` is used internally only with a filter on the custom scheme (`src/webview2/mod.rs`, lines 1055-1085). Nothing in wry stops a page's `fetch`, `<img>` or script loads to other origins. Possible approach (not verified end to end):
  1. Serve the untrusted HTML through a custom protocol with a strict `Content-Security-Policy` header, such as `default-src 'none'; img-src <scheme>: data:; style-src 'unsafe-inline' <scheme>:; script-src 'unsafe-inline' <scheme>:`.
  2. Refuse every navigation and new-window request.
  3. Set a proxy to a closed local port, as a second layer where it is supported.
  4. Use incognito so nothing persists.

  CSP does not cover every channel; WebRTC in particular is **not verified**. On macOS, the existing app's WebKit block (for example WKContentRuleList) is not exposed by wry. Reaching it through the raw WKWebView with objc2 is **not verified**.
- wry's own README: child webviews work on macOS, Windows and Linux (X11 only). Wayland needs `build_gtk` with a GTK container, which a GPUI window does not provide.

## 4. PDFs in Rust: pages to images, page text

**Recommendation:**
- Pure Rust, cross-platform, no binary to ship: **hayro** 0.10 (Apache-2.0 OR MIT) for rendering, and see `gpui-pdf` for a GPUI viewer on it. Get text from `pdf-extract` or `hayro-interpret`'s glyph/Unicode output.
- If you need the highest fidelity and text with positions, use **pdfium-render** and bundle a PDFium library per platform.
- Avoid `mupdf` unless AGPL is acceptable.

| Crate | Latest (date) | Licence | Native binary? | Notes |
|---|---|---|---|---|
| `hayro` (+ `hayro-interpret`, `-syntax`, `-svg`, `-write`) | 0.10.0 (2026-12-07) | Apache-2.0 OR MIT | No, pure Rust | README: "basically expect almost any PDF that renders in … Chrome (PDFium) or Firefox (pdf.js) to render correctly"; 1,600+ PDF regression suite; remaining gaps are robustness (timeouts and out-of-memory on hostile input), performance, and API churn. MSRV 1.92. Text: `hayro-interpret/examples/extract_html.rs` gets Unicode from glyphs, "still experimental". |
| `pdfium-render` | 0.9.7 (2026-12-06) on crates.io; the README already describes 0.9.8 | MIT OR Apache-2.0 | **Yes**: binds a PDFium dynamic library at run time (or links it statically) | Renders, extracts text and images, forms, annotations, links. Prebuilt PDFium from https://github.com/bblanchon/pdfium-binaries (`pdfium_latest` = 8179). Moving off `chrono` because of RUSTSEC-2026-0543. Helper: `pdfium-auto` 0.3.1 downloads the binaries. |
| `mupdf` (mupdf-rs) | 0.8.0 (2026-06-22) | **AGPL-3.0** | Builds MuPDF (C) from source | High quality; the licence is the blocker unless a commercial licence is bought from Artifex. |
| `pdf-extract` | 0.12.1 (2026-09-16) | MIT | No | Text only, on top of lopdf. |
| `lopdf` | 0.48.0 (2026-12-04) | MIT | No | Low-level read and write; no rendering. RUSTSEC-2026-0187 is fixed in ≥ 0.42.0. |
| `pdf_oxide` | 0.3.78 (2026-09-08) | MIT OR Apache-2.0 | No | Claims fast extraction; maturity not verified. |
| `oxidize-pdf` | 5.7.0 (2026-12-03) | MIT | No | Toolkit with text extraction; maturity not verified. |
| `pdf-render` | 2.0.2 (2026-12-08) | Apache-2.0 OR MIT | No | Rasteriser, 5.6k downloads; maturity not verified. |

"Knowledge of the current page" is up to the viewer component. `gpui-pdf` (page-virtualised, with search) is the nearest existing piece; I did not verify its API.

## 5. Rust and Swift shared core

**Recommendation:** use **UniFFI** with proc-macros and async exports, and callbacks via foreign traits, for the Swift app. Pin the UniFFI version that `uniffi-bindgen-cs` supports (today 0.32.x) if a C# front end is planned. A JSON-over-process boundary (the present CLI design) stays a valid simpler alternative and is what the current app already does.

- **UniFFI** (https://github.com/mozilla/uniffi-rs):
  - `uniffi` 0.33.0 (crates.io 2026-11-25; CHANGELOG "v0.33.0 – 2026-11-20"), MPL-2.0.
  - Bindings for Kotlin, Swift, Python and Ruby are built in. Third-party bindings exist for C# and Go, plus Dart, Kotlin Multiplatform, React Native and WASM (README).
  - The README says "ready for production use, but … a long way from a 1.0 release".
  - Async: `async fn` maps to Swift `async`/`await` (`docs/manual/src/futures.md`), with a `tokio` feature.
  - Callbacks: foreign traits let Swift, Kotlin and others implement Rust traits (`docs/manual/src/foreign_traits.md`).
  - 0.33 adds `uniffi_parse_rs`, which generates bindings without building the library first.
  - Tooling: `cargo swift` builds a Swift Package (README).
- **Who uses it:**
  - Mozilla: "used extensively by Mozilla in Firefox mobile and desktop browsers" (README). `mozilla/application-services/Cargo.toml` pins uniffi to a git revision ("experimental ffi based on 0.31", lines 168-171).
  - Matrix: `matrix-org/matrix-rust-sdk` workspace has `uniffi = "0.32.2"` (`Cargo.toml`, line 120), and `bindings/matrix-sdk-ffi` uses it with the `tokio` feature. Element X iOS is built on matrix-sdk-ffi; that link was inferred from the repository, not checked in Element's code.
  - Bitwarden: `bitwarden/sdk-internal` pins `uniffi = "=0.32.0"`.
- **C# / .NET:** `uniffi-bindgen-cs` by NordSecurity (https://github.com/NordSecurity/uniffi-bindgen-cs):
  - Maintained. Latest `v0.12.1+v0.32.2` (2026-12-03), meaning it targets uniffi **0.32.2**, not 0.33.
  - Needs .NET 8+ or .NET Framework 4.6.1.
  - Its CHANGELOG lists async methods, async traits, callback interfaces with `UniffiClone`, and fixes for async foreign futures.
  - Strings and lists are limited to 2^31 elements.
- **Alternatives:**
  - `swift-bridge` 0.1.59 (2026-01-06), Apache-2.0/MIT. Swift only; releases are slower.
  - `cxx` 1.0.206 (2026-12-10), for C++.
  - `cbindgen` 0.29.4 (2026-06-09), MPL-2.0, for a plain C ABI by hand.
  - The UniFFI README also names Diplomat and Interoptopus.
- **"Common recommendation in 2026":** the three large Swift-on-Rust shippers I checked (Mozilla, Matrix, Bitwarden) all use UniFFI. I found no survey, so this is an inference from those adopters.

## 6. Windows UI options (alternatives to GPUI)

**Recommendation (judgment, not a measured comparison):** reuse the **GPUI + GPUI Kit** front end on Windows.
- It is shipped and Direct3D 11 based, with Windows-specific fixes landing continuously.
- One Rust front end serves Linux and Windows.
- The weak spot is the embedded web view (WebView2 covers overlays).

Choose **WinUI 3 in C# over the Rust core via uniffi-bindgen-cs** only if a fully native Windows look (Fluent, WebView2 control and PDF viewing from the platform) matters more than one shared front end. Tauri v2 is the fallback if the UI should be web technology.

| Option | Status (evidence) | Fit for a tree / list / PDF / web view / Markdown / chat app |
|---|---|---|
| GPUI + GPUI Kit | gpui 0.3.0 Windows backend: Win32 + D3D11 + DirectWrite (Q1); Kit 0.13 | Everything except PDF is a ready widget (Q2). PDF via hayro or pdfium. Web view is experimental and covers overlays on Windows. |
| WinUI 3 from Rust | `microsoft/windows-app-rs` is **archived** (pushed 2022-08). Its README says the Windows App SDK "is too heavily tied to .NET and Visual Studio to be practically usable with other languages". `windows` crate 0.101.0 (2026-11-30) covers Win32/WinRT, not XAML app authoring. | Not practical. |
| WinUI 3 in C# + Rust core | uniffi-bindgen-cs, maintained (Q5); or a C ABI via cbindgen | Native controls and WebView2. Costs a third UI codebase (Swift, GPUI, C#). |
| Tauri v2 | `tauri` 2.13.0 (2026-11-28), Apache-2.0 OR MIT. UI is HTML in the system webview (WebView2) via wry. | Rich web ecosystem (pdf.js, Markdown). Not native-drawn. Untrusted HTML needs isolation inside a webview app. |
| Slint | 1.19.1 (2026-11-24). Licence: GPLv3, **or** Royalty-free 2.0 (proprietary desktop, mobile and web allowed at no cost, embedded excluded), **or** commercial (https://github.com/slint-ui/slint/blob/master/LICENSE.md) | Declarative and native-drawn. Widget set for document-heavy apps not verified. |
| egui / eframe | 0.38.0 (2026-12-01), MIT OR Apache-2.0 | Immediate mode. Good for tools; weaker for a polished document app (judgment). |
| Dioxus | 0.7.10 (2026-11-27), MIT OR Apache-2.0. Desktop renders in a webview via wry. | Similar to Tauri, with Rust components. |
| Iced | 0.14.0 (2025-12-07), MIT. No release for a year, but the repository was pushed 2026-12-12. | Elm architecture. Thinner widget set for this app (judgment). |

## 7. LLM agent in Rust

**Recommendation:**
- No official Rust port of pi exists.
- Use **rig** (`rig` / `rig-core` 0.47.x, MIT) for the agent loop, tools and streaming. Or use **genai** 0.7.7 (MIT OR Apache-2.0) as the multi-provider chat layer under your own agent loop and durable store, which mirrors how pi-ai and pi-durable split the work.
- Plan to write adapters for Azure AI Inference / Anthropic on Azure, LiteLLM and MLX (both are OpenAI-compatible, so a configurable OpenAI-compatible client covers them), and the durable conversation store (SQLite).

- **pi (earendil-works).** https://github.com/earendil-works/pi is TypeScript only; `packages/` holds `agent ai chord codemode coding-agent durable env evals mcp schema telemetry tui`.
  - The crates.io crates **`pi-ai`, `pi-agent` and `pi-coding-agent` 1.0.0** (2026-05-12) say "Rust port of @earendil-works/…" and set their repository field to earendil-works/pi. But their only owner is the user `nktkt`, they have one version each and roughly 100-500 downloads. They are **unofficial third-party crates**, not from earendil.
  - Other community ports exist (`pi_agent_rust`, `pi-rs`, `camus-pi`, `rpi-durable`), all third party and maturity not verified.
  - Earendil's own Rust code is adjacent only: `pi-images` (WASM image processing used by pi-durable), `dquickts` (QuickJS with durable execution and Rust bindings), and others (GitHub org repository list).
- **rig** (https://github.com/0xPlaygrounds/rig):
  - `rig-core` 0.47.2 (2026-12-12); umbrella `rig` 0.48.0-rc.1. MIT, MSRV 1.97.1, 5.4M downloads.
  - "One interface over more than 20 model providers", agents with tools, streaming, hooks, OpenTelemetry. Pre-1.0, so releases break APIs (README).
  - Providers in `rig-core/src/providers`: anthropic, azure (Azure OpenAI only: `AZURE_ENDPOINT`, `AZURE_API_VERSION`, and `AZURE_API_KEY` or `AZURE_TOKEN`), gemini, ollama, openai, openrouter, mistral, groq, deepseek, xai, llamacpp, and more. Separate crates: `rig-bedrock`, `rig-vertexai`, `rig-rmcp` (MCP), `rig-sqlite`, `rig-memory` (session persistence).
- **genai** (https://github.com/jeremychone/rust-genai):
  - 0.7.7 (2026-12-11).
  - Native protocols for OpenAI (Chat and Responses), Anthropic, Gemini, Ollama, Vertex, Bedrock, Groq, xAI, DeepSeek, Mistral and others.
  - `omlx` (an OpenAI-compatible MLX deployment via `OMLX_ENDPOINT`), and custom OpenAI-compatible endpoints `genai_{n}` via `GENAI_{n}_ENDPOINT`, which covers LiteLLM.
  - A `ServiceTargetResolver` for custom endpoints and auth.
  - **Azure is not in its provider list.**
- **Others:**
  - `async-openai` 0.43.0 (2026-11-01), MIT: an OpenAI client with an Azure config.
  - `swiftide` 0.34.1 (2026-12-01), MIT: agents and RAG pipelines.
  - `llm` (graniet) 1.3.8 (2026-04-19), MIT.
  - `async-anthropic` 0.7.0, `anthropic-ai-sdk` 0.2.27: community Anthropic clients.
  - `ollama-rs` 0.3.7.
  - **There is no official Anthropic or OpenAI Rust SDK.** `anthropics/anthropic-sdk-rust` and `openai/openai-rust` both return 404. Anthropic publishes Python, TypeScript, Go, Java, Ruby, PHP and C#.
- **Not verified:** Anthropic-on-Azure (Foundry) and Azure AI Inference support in rig or genai, beyond pointing their Anthropic or OpenAI-compatible clients at a custom base URL. MLX in rig.

## 8. Foundational crates (latest on crates.io, 2026-12-12) and RustSec status

**Recommendation:**
- serde, serde_json ≥ 1.0.157, clap 4 (or lexopt for a minimal parser), thiserror 2 / anyhow, `zip` ≥ 9.0.5 with header-consistency checks on, quick-xml ≥ 0.41 or roxmltree, reqwest 0.13 with `resolve_to_addrs` / `dns_resolver` for the SSRF guard (or ureq 3 with a custom Resolver, whose API is outside semver), sha2, **jiff** (not chrono), tokio ≥ 1.54.1, trash, walkdir, tempfile, scraper / html5ever, resvg, similar.

| Crate | Latest (date) | Licence | RustSec advisories against current or recent versions (patched in) |
|---|---|---|---|
| serde | 1.0.230 (2026-12-08) | MIT/Apache | none |
| serde_json | 1.0.157 (2026-12-07) | MIT/Apache | **RUSTSEC-2026-0649** (RawValue from Map skips validation), **-0650** (stack overflow via crafted RawValue), both patched in ≥ 1.0.157; **-0659** (bool map key, undefined behaviour), patched in ≥ 1.0.156. Use ≥ 1.0.157. |
| clap | 4.6.10 (2026-11-24), MSRV 1.85 | MIT/Apache | none |
| lexopt | 0.3.2 (2026-02-28) | MIT | none |
| pico-args | 0.5.0 (2022-06-04) | MIT | none, but no release since 2022 |
| thiserror | 2.0.21 (2026-09-23) | MIT/Apache | none |
| anyhow | 1.0.105 (2026-11-23) | MIT/Apache | RUSTSEC-2026-0190 (unsound), fixed in ≥ 1.0.103 |
| zip (zip-rs/zip2) | 9.9.0 (2026-11-28), MSRV 1.89 | MIT | RUSTSEC-2026-0367/-0368/-0369/-0429/-0545/-0546/-0547, patched in ≥ 9.0.0; **RUSTSEC-2026-0548**, patched in ≥ 9.0.5 **but the fix is opt-in**: call `enforce_header_consistency(true)` / `ZipArchive::validate_header_consistency()` when extracting untrusted archives. Also RUSTSEC-2025-0168 (≥ 2.3.0). |
| rc-zip | 5.4.1 (2025-11-19) | Apache/MIT | none |
| async_zip | 0.0.19 (2026-08-22) | MIT | none |
| quick-xml | 0.42.0 (2026-08-22) | MIT | RUSTSEC-2026-0194/-0195 (quadratic attribute checks), patched in ≥ 0.41.0 |
| roxmltree | 0.21.3 (2026-12-11) | MIT/Apache | none |
| reqwest | 0.13.5 (2026-09-08) | MIT/Apache | none on the crate. `ClientBuilder::resolve` / `resolve_to_addrs` (pin a domain to addresses) and `dns_resolver(R)` (a custom resolver that can refuse private addresses) are in `src/async_impl/client.rs`, lines 2308-2327. Redirects are controlled by `redirect::Policy`. |
| ureq | 3.6.0 (2026-12-05) | MIT/Apache | none. A pluggable `Resolver` trait exists, but it is in `ureq::unversioned` and "does not (yet) follow semver" (`src/unversioned/resolver.rs`). |
| sha2 | 0.11.3 (2026-11-30) | MIT/Apache | only RUSTSEC-2021-0100 (0.9.7), long fixed |
| time | 0.3.55 (2026-08-01) | MIT/Apache | RUSTSEC-2026-0009 (stack exhaustion, RFC 2822 parsing), patched in ≥ 0.3.47 |
| chrono | 0.4.46 (2026-12-10) | MIT/Apache | **RUSTSEC-2026-0543: "chrono is unmaintained; all versions are affected"**, recommends jiff or time. A release still shipped on 2026-12-10, after the advisory. |
| jiff | 1.1.1 (2026-12-09) | Unlicense/MIT | none |
| tokio | 1.54.2 (2026-12-11) | MIT | RUSTSEC-2026-0384 (Interval race, only on 1.54.0), patched in ≥ 1.54.1; RUSTSEC-2026-0386 (`AsyncFd` I/O safety, unsound), patched in ≥ 1.53.3 |
| trash | 5.4.0 (2026-11-17) | MIT | none |
| walkdir | **3.1.0** (2026-12-09), a new major version | Unlicense/MIT | none |
| tempfile | 3.27.0 (2026-03-11) | MIT/Apache | none |
| scraper | 0.29.0 (2026-10-21) | ISC | none |
| html5ever | 0.40.1 (2026-09-14) | MIT/Apache | none |
| tl | 0.7.8 (2024-01-29) | MIT | none, but no release since 2024 |
| image | 0.25.10 (2026-03-10) | MIT/Apache | only old ones (2019, 2020) |
| resvg | 0.51.0 (2026-12-07), MSRV 1.89 | Apache/MIT | none. SVG to PNG in pure Rust replaces `qlmanage`. |
| similar | **3.2.1** (2026-10-24), a new major version | Apache-2.0 | none |

Other numbers: `wry` 0.58.2 (no advisories); `tauri` 2.13.0 (only 2022 advisories on 1.x); `windows` 0.101.0.

---

## Not verified

1. Whether CSP on custom-protocol responses plus the navigation and new-window handlers plus a dead proxy block **all** network traffic from an embedded page in WKWebView, WebView2 and WebKitGTK, WebRTC in particular. Also whether WKContentRuleList can be reached through wry's raw handle.
2. The maturity and API of `gpui-pdf` (zorite), and of `pdf_oxide`, `oxidize-pdf` and `pdf-render`.
3. Anthropic on Azure (Foundry) and Azure AI Inference support in rig or genai. MLX in rig.
4. That Element X iOS ships matrix-sdk-ffi's UniFFI bindings (inferred from the repository).
5. Whether "UniFFI is the common recommendation in 2026": inferred from adopters, not from a survey.
6. Slint's, egui's and Iced's fitness for a document-heavy app (judgment, not tested).
7. The maturity of the community Rust ports of pi (`pi_agent_rust`, `pi-rs`, `camus-pi`, `rpi-durable`, `nktkt`'s `pi-ai`).
8. The release date of pdfium-render 0.9.8, which the README describes but crates.io does not have yet.
