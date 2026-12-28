# Bacode Studio — Project Handoff & Architecture Summary

> Purpose: Quick-start context for a new chat session or fresh machine clone so it does not need to re-read the entire codebase.

## 1. Repository & Build Workflow
- **GitHub Remote**: `https://github.com/hokpeephokpeep/Barcode-beta.git` (`main`)
- **Toolchain (`rust-toolchain.toml`)**: `stable-x86_64-pc-windows-gnu` with `components = ["llvm-tools"]` (no Visual Studio C++ Build Tools or Windows 10 SDK required).
- **Portable GNU/LLD Linker Setup (`.cargo/config.toml` + `scripts/`)**:
  - Uses relative paths (`.build-tools/gcc-lld-wrap.exe` and `.build-tools/dlltool-wrap.exe`) so the repo builds cleanly on any drive/folder.
  - `scripts/dlltool-wrap.rs` wraps `llvm-ar.exe` (invoked as `llvm-dlltool.exe`) and strips GNU `as` flags (`-f`, `--temp-prefix`).
  - `scripts/gcc-lld-wrap.rs` translates GCC driver / `@response_file` arguments to `rust-lld.exe -flavor gnu`, avoiding GNU BFD `ld` 2.44's bug where multiple `raw-dylib` short-import archives (`windows 0.62` + `windows-sys 0.61`) leave orphaned IAT entries and crash with `0xc0000005` (`STATUS_ACCESS_VIOLATION` / DEP violation).
- **Stack**: Rust (`tao` 0.38 + `wry` 0.58 WebView2, `qrcode` 0.14, `datamatrix` 0.3, `rxing` 0.9, `rqrr` 0.11, `ttf-parser` 0.25, `ab_glyph_rasterizer` 0.1, `png` 0.17, `serde`, `rfd`, `arboard`, `windows` 0.62) + single-file HTML/CSS/JS frontend (`src/ui.html`) + native TrueType/OpenType outline & WinRT OCR modules (`src/winfont.rs`, `src/screen_reader.rs`).
- **One-Step Build, Test & EXE Update**: Run `update.bat` in the repo root after any change (or on a fresh clone):
  0. Auto-compiles `.build-tools\dlltool-wrap.exe` and `.build-tools\gcc-lld-wrap.exe` from `scripts\*.rs` if missing
  1. `cargo test` (**25 unit tests** across `encoders`, `lookup`, `render`, `audit`, `winfont`, and `screen_reader`; checks `!errorlevel! neq 0` to catch negative Windows crash codes)
  2. `cargo build --release` (`build.rs` auto-provisions `WebView2Loader.dll` from Cargo cache and generates `.res` icon/version info in pure Rust when Windows SDK `rc.exe` is absent)
  3. Closes any running `bacode-studio.exe`
  4. Copies release binary and `WebView2Loader.dll` to `bacode-studio.exe` and `dist\`, and syncs `assets\logos\*.svg`, `assets\fonts\*.ttf`, and `context-menu.bat` to `dist\`
  5. Runs `.\bacode-studio.exe --self-test` (verifies all **43 symbologies**, SVG/PNG/PDF/EPS exporters, and the **9-Role Audit** with 0 blocking findings)

## 2. File Map
- `src/main.rs` — App bootstrap, WebView2 HTTP IPC (`init`, `render`, `export`, `batch-export`, `audit`, `save-preset`, `delete-preset`, `save-settings`, etc.), `--self-test`, `make_app_icon()` (reads 48×48 frame from `assets/app.ico`), `appInfo.appSvg` (reads `assets/app.svg`).
- `src/models.rs` — `BarcodeConfig`, `BarcodeGeometry` (includes `logo_box`), `PrepressReport`, and `all_symbologies()` (**43 symbologies**).
- `src/encoders/`
  - `mod.rs` — `build_geometry()`, `auto_fix_for()`, shared `gs1_fixed_ai_len()` & `validate_gs1_ai()`, and encoder unit tests.
  - `retail.rs` — EAN-13, EAN-8, UPC-A, UPC-E (with 6-digit zero-suppression validation), ISBN-13, NDC, plus check-digit calculation notices.
  - `industrial.rs` — Code 128, GS1-128, Code 39, Code 39 Full ASCII, Code 93, Code 11, Codabar, MSI/Plessey, Interleaved 2 of 5, Standard 2 of 5, ITF-14, Pharmacode, Telepen, BC412.
  - `postal.rs` — Australian Post, Japan Post, KIX, RM4SCC, USPS OneCode, USPS PLANET, USPS POSTNET.
  - `databar.rs` — GS1 DataBar (Omnidirectional, Truncated, Stacked, Stacked Omnidirectional, Limited, Expanded, Expanded Stacked).
  - `twod.rs` — QR Code (with optional center logo cutout & automatic EC Level H upgrade), Micro QR (M1–M4), Wi-Fi QR, vCard QR, EPC QR, Data Matrix, GS1 DataMatrix, Aztec, PDF417.
- `src/render.rs` & `src/svg_logo.rs` —
  - `render_svg()`: groups artwork in `<g id="barcode-artwork">` containing `<rect id="barcode-background">`, `<g id="barcode-symbol">`, and optional `<g id="barcode-logo">` (loads external `assets/logos/<brand>.svg` first, falling back to `include_str!`).
  - `render_png()` / `rasterize_rgba()`: Grayscale for pure Print K100/grayscale, sRGB/RGBA for Online RGB workflow or when a colored center logo (`logo_box`) is active; rasterizes vector/gradient/raster center logos via `src/svg_logo.rs`.
  - `render_pdf()` & `render_eps()`: Print CMYK (`0 0 0 1 k` + `/GSop` Overprint Fill, fill-only bars without strokes, opaque knockout panel drawn before overprint, knockout `/GSko` / `false setoverprint` vector Bézier + gradient/raster center logo rendering, and Windows WCS/ICC `mscms.dll` `sRGB -> USWebCoatedSWOP / CoatedFOGRA39` `33x33x33` trilinear LUT conversion via `srgb_to_cmyk_icc()` in `src/svg_logo.rs`) vs Online RGB (`rg` / `setrgbcolor`, no overprint).
  - `inspect_export()`: produces `PrepressReport` with explicit format/contrast/transparent-background warnings.
- `src/winfont.rs` — Native font engine using `ttf-parser` + `ab_glyph_rasterizer`: loads all 19 bundled `.ttf` fonts from `assets/fonts/` (embedding rounded ISO 1073-2 `OCR-B.ttf` and `ocra.ttf` via `include_bytes!`) with `GetFontData` (`FW_NORMAL`) fallback, normalizes native cap-height (`0.88 * font_size_mm`), preserves kerning/holes, and rasterizes sub-pixel anti-aliased outlines.
- `src/screen_reader.rs` — On-screen barcode/QR & WinRT `Windows.Media.Ocr` reader (`--read`), selection/clipboard grabber (`--create-clipboard`), system tray & global hotkeys (`Alt+Shift+R`, `Alt+Shift+C`), and automatic window-switch detection (`wait_for_target_window_auto`) before dimming.
- `context-menu.bat` — Installs/removes Windows Explorer right-click `Barcode Studio` (`Read` / `Create`) context menu entries.
- `src/audit.rs` — Deterministic **9-Role Audit Engine** (`run_audit`), executed in `cargo test` and `--self-test` (not exposed in the user UI).
- `build.rs` — Parses `assets/app.svg` (`viewBox`, `<rect>`, `<path>`) to generate multi-size `assets/app.ico` (16–256px) and embeds Windows icon/version resources.
- `assets/app.svg`, `assets/fonts/*.ttf`, & `assets/logos/*.svg` — App QR icon, all 19 bundled `.ttf` fonts matching the UI font selector, and Pantone-colored brand SVG logos (`google-maps`, `line`, `facebook`, `instagram`, `tiktok`, `youtube`, `x`, `whatsapp`, `threads`, `wechat`, `github`, `google`, `promptpay`, `wifi`, `hotspot`, `vcard`, `website`, `link`).
- `doc/` — Reference specs: `barcode-generator-spec-en.docx`, `Code.txt`, `Code-Agent.txt`.

## 3. Key UI Behavior (`src/ui.html`)
- **Gallery (First Page)**:
  - Category pills: `All`, `User`, `1D Retail`, `1D Industrial`, `GS1 DataBar`, `2D Codes`, `Postal` (persists selected category in `settings.galleryCategory`).
  - Main cards show a hover-only heart button (`.card-heart`) to add/remove from `User` without duplicating cards in `All`.
  - `User` tab cards keep their original category badge, show a hover `×` button (`.preset-del`), and open a centered blurred-backdrop confirm modal (`#confirm-modal`) before removal.
  - Gallery-only footer: `©tonwtch` (non-clickable, no tooltip) on the left; `Built DD-MM-YYYY` (BE year for Thai, CE year for English) on the right.
- **Topbar Hamburger Menu**:
  - Opens on hover (click opens only, does not close); no tooltip.
  - Contains segmented pill slide switches for `รูปแบบ / Theme` (`สว่าง | มืด` / `Light | Dark`) and `ภาษา / Language` (`TH | EN`), plus `ตั้งค่า / Settings` and `เกี่ยวกับ / About`.
- **Editor**:
  - Always preselects the first inspector tab (`content`, tooltip `ข้อมูล` / `Content`) when opening.
  - Right inspector hides scrollbars and keeps `Logo` as a single row (visible for QR variants, before `Notes`).
  - Output workflow selector (`Print (CMYK)` vs `Online (RGB)`) in Style/Output tab.
- **Settings Modal**:
  - Single-screen, no scrollbar, vertical left tabs (`Drag & Drop`, `Display` / `การแสดงผล`, `About` / `เกี่ยวกับ`), `Cancel` button, and click-outside/`Esc` to cancel.
  - `Default Font` includes `Default` (automatically selects recommended font per symbology: `OCR-B` for Retail/GS1/Postal, `OCR-A` for ITF-14/BC412/Code-39, `Arial` for Industrial/2D).
  - QR `ECC` slider (`L / M / Q / H`) with automatic logo lock, `Reset Default` sub-options (`UI`, `Setting`, `Preset`, `All`), and `ย้อนกลับ` / `Back` navigation from `#create-picker-modal` back to Main UI (Gallery).
