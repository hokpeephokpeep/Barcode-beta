# Bacode Studio (Rust Edition)

**Bacode Studio** — โปรแกรมสร้างบาร์โค้ดและ QR Code สำหรับงานเดสก์ท็อปและงานโรงพิมพ์ พัฒนาด้วยภาษา **Rust** (`tao` + `wry` WebView2 + pure-Rust vector/raster engine) เน้นความเบา เร็ว คมชัด และใช้งานง่าย

A clean-room, ultra-lightweight, fast **Barcode & 2D Code Desktop Studio** written in **Rust** (`tao` + `wry` native WebView2 + pure-Rust vector/raster barcode engine).

---

## Screenshots

### Main Gallery & 43 Symbologies
| User Favorites & Reader | All 43 Symbologies |
| :---: | :---: |
| ![Main Gallery](assets/screenshots/main-ui.png) | ![All 43 Symbologies](assets/screenshots/all-symbologies.png) |

### Editor, Typography & Prepress Controls
| Barcode & QR Editor (ECC, Logo, Hotfolder) | Custom Extra Labels & Create Outline |
| :---: | :---: |
| ![Barcode & QR Editor](assets/screenshots/editor-ui.png) | ![Custom Extra Labels & Typography](assets/screenshots/text-labels.png) |

| Prepress Quiet Zones & Crop Marks | Batch Generator & Label Sheet |
| :---: | :---: |
| ![Prepress Quiet Zones & Crop Marks](assets/screenshots/prepress-marks.png) | ![Batch Barcode Generator](assets/screenshots/batch-mode.png) |

### Theme & Language Settings
<p align="center">
  <img src="assets/screenshots/settings-panel.png" alt="Theme and Language Settings" width="760">
</p>

---

## จุดเด่นภาษาไทย (Thai Overview)

- **รองรับบาร์โค้ดมาตรฐานสากล 43 ชนิด:**
  - **1D Retail:** `EAN-13`, `EAN-8`, `UPC-A`, `UPC-E`, `ISBN-13` (รองรับ Add-on 2/5 หลัก), `National Drug Code (NDC)`
  - **1D Industrial:** `Code-128` (สลับชุด A/B/C อัตโนมัติ), `GS1-128` (FNC1 & Application Identifier), `Code-39`, `Code-93`, `Codabar`, `Interleaved 2 of 5`, `ITF-14` (พร้อม Bearer Bars), `Pharmacode`, `BC412`
  - **GS1 DataBar Family:** `DataBar Omnidirectional`, `DataBar Truncated`, `DataBar Stacked`, `DataBar Stacked Omnidirectional`, `DataBar Limited`, `DataBar Expanded`, `DataBar Expanded Stacked`
  - **2D Codes:** `QR Code`, `Wi-Fi QR Code`, `QR Code with vCard`, `EPC QR Code (SEPA)`, `Data Matrix (ECC 200)`, `GS1 DataMatrix`, `Aztec Code`, `PDF-417`
  - **Postal:** `Australian Post`, `Royal Mail (RM4SCC)`, `KIX Code`, `USPS OneCode (Intelligent Mail)`, `USPS Planet`, `USPS Postnet`
- **คุณภาพระดับงานโรงพิมพ์ (Prepress Ready):**
  - **K100 Overprint + Grayscale PNG** เป็นค่าเริ่มต้น: ส่งออก **PDF/EPS** เป็นสีดำ `CMYK (0/0/0/100)` พร้อม Overprint และส่งออก **PNG** เป็นโหมด Grayscale (สลับเป็น RGB อัตโนมัติเมื่อมีโลโก้สีตรงกลาง)
  - **โลโก้ QR แบบ Vector แท้ทุกฟอร์แมต + จัดการสี ICC Color Profile:** ส่งออกโลโก้ตรงกลางเป็นเส้นโค้งเวกเตอร์แท้ใน **SVG / PDF / EPS** (พร้อมสั่ง Knockout `false setoverprint` / `/GSko` เฉพาะส่วนโลโก้) และแปลงสี `sRGB → CMYK` ผ่าน **Windows Color System (`mscms.dll` + โปรไฟล์มาตรฐานโรงพิมพ์ `USWebCoatedSWOP.icc` / `CoatedFOGRA39.icc`)** ให้สีตรงกับ Adobe Illustrator ไม่เพี้ยนหม่น
  - **ความคมชัด 1:1 ระหว่าง Preview และ Export:** อ่านโครงร่างฟอนต์ TrueType/OpenType โดยตรงด้วย `ttf-parser` + `ab_glyph_rasterizer` (analytical sub-pixel coverage) พร้อมชุดฟอนต์มาตรฐาน **19 ฟอนต์** ใน `assets/fonts/` (รวม `OCR-B` โค้งมนตาม ISO 1073-2 และ `OCR-A`) ทำให้ตัวอักษรคมชัดไม่แตกไม่เบลอแม้บนเครื่องที่ไม่ได้ติดตั้งฟอนต์ไว้
  - **SVG / PDF 1.4 / EPS (`EPSF-3.0`) / PNG (`72–2400 DPI`):** หน่วยมิลลิเมตรแม่นยำ รองรับการชดเชยความหนาแท่ง (`Bar Width Adjustment`) และเส้นตัดขอบ (`Quiet Zones` & `Crop Marks`)
- **เวิร์กโฟลว์รวดเร็ว:**
  - ลากบาร์โค้ดจากหน้าจอไปวางในโปรแกรมออกแบบ (Illustrator, Word, Explorer ฯลฯ) ผ่านระบบ **Hotfolder + Windows OLE Drag & Drop (`CF_HDROP`)**
  - กด `Ctrl+C` คัดลอก PNG ความละเอียดสูงลง Clipboard ทันที
  - จำค่าล่าสุดที่สร้างสำเร็จแยกตามชนิดบาร์โค้ด, จำขนาด/ตำแหน่งหน้าต่าง, โหมดสี **Light / Dark**, และเลือกภาษาคำอธิบาย **TH / EN** ได้ในหน้าตั้งค่า (`☰`)
  - เมนูคลิกขวา Windows (`context-menu.bat`) และคีย์ลัด (`Alt+Shift+R` Read / `Alt+Shift+C` Create): **Read** รองรับทั้งการสแกนบาร์โค้ด/QR และ WinRT OCR อ่านตัวเลข/ข้อความพร้อมสลับหน้าต่างอัตโนมัติ, **Create** สโคปชนิดบาร์โค้ดจากข้อความที่เลือกหรือคลิปบอร์ด
  - สไลเดอร์ปรับระดับ **ECC (`L / M / Q / H`)** สำหรับ QR Code พร้อมล็อกอัตโนมัติเมื่อใส่โลโก้, และเมนู **Reset Default** แยกส่วน (`UI`, `Setting`, `Preset`, `All`)
  - โหมด **Batch** รันเลขหรือวางรายการจาก Excel/CSV เพื่อส่งออกทีละหลายไฟล์หรือสั่งพิมพ์ลงกระดาษ A4

---

## Highlights (English)

- **43 Symbologies Supported:** 1D Retail (`EAN-13`, `EAN-8`, `UPC-A`, `UPC-E`, `ISBN-13`, `NDC`), 1D Industrial (`Code-128`, `GS1-128`, `Code-39`, `Code-93`, `Codabar`, `I2of5`, `ITF-14`, `Pharmacode`, `BC412`), GS1 DataBar Family, 2D (`QR Code`, `Micro QR`, `Wi-Fi QR`, `vCard`, `EPC SEPA`, `Data Matrix`, `GS1 DataMatrix`, `Aztec`, `PDF-417`), and Postal codes.
- **Prepress & Print-Ready Exports:**
  - **K100 Overprint** (`CMYK 0 0 0 1` + Overprint in PDF/EPS) & **8-bit Grayscale PNG** by default (automatically upgrading PNG to RGBA when colored center logos are active)
  - **Vector QR Center Logos & ICC Color Management:** Exports all 18 bundled brand logos and custom `.svg`/`.png`/`.jpg` logos as native Bézier vector artwork in **EPS / PDF / SVG** (with `/GSko` / `false setoverprint` knockout) and converts `sRGB → CMYK` via **Windows WCS (`mscms.dll`) + `USWebCoatedSWOP.icc` / `CoatedFOGRA39.icc`** (`Relative Colorimetric + BPC` 3D LUT) matching Adobe Illustrator
  - **PNG** (`72`–`2400 DPI`) with embedded `pHYs` metadata and `ab_glyph_rasterizer` analytical sub-pixel TrueType/OpenType rendering (`ttf-parser`, 19 bundled fonts in `assets/fonts/` including rounded ISO 1073-2 `OCR-B` & `OCR-A`)
  - **SVG** millimeter-exact crisp vector, **PDF 1.4**, and **EPS (`EPSF-3.0`)**
  - **Bar Width Adjustment (BWR)** (`-0.20` to `+0.20 mm`), **Quiet Zones**, and **Corner Crop Marks**
- **Workflow:**
  - Native Windows OLE Drag & Drop from Hotfolder (`SVG`, `PNG`, `PDF`, or `EPS`)
  - Windows Right-Click Context Menu (`context-menu.bat`) & Hotkeys (`Alt+Shift+R` Read / `Alt+Shift+C` Create): on-screen barcode/QR + WinRT OCR reader with automatic window-switch detection, and clipboard/selection barcode matcher
  - `Ctrl+C` high-DPI PNG clipboard copy, QR ECC slider (`L/M/Q/H`), `Reset Default` sub-options (`UI`, `Setting`, `Preset`, `All`), reusable `Presets`, `EN / TH` UI descriptions & tooltips, `Light / Dark` theme, and Batch sequence/CSV export & print sheet

---

## การใช้งานผ่าน Command Line (CLI Mode)

```powershell
# เปิดโปรแกรม Desktop Studio GUI
.\bacode-studio.exe

# ส่งออกไฟล์จาก CLI โดยตรง
.\bacode-studio.exe -s code-128 -d "0696-S509989" -o barcode.png --dpi 600
.\bacode-studio.exe -s ean-13 -d "8857200707558" -o product.svg
.\bacode-studio.exe -s qr-code -d "https://example.org" -o qr.pdf

# รันชุดทดสอบมาตรฐานทั้ง 43 ชนิดและตัวส่งออกไฟล์
.\bacode-studio.exe --self-test
```

## การคอมไพล์จากซอร์สโค้ด (Build from Source)

รองรับการบิลด์บนเครื่อง Windows ใหม่ได้ทันทีโดย **ไม่ต้องติดตั้ง Visual Studio C++ Build Tools หรือ Windows 10 SDK**:

1. ติดตั้ง **Rust (`stable-x86_64-pc-windows-gnu`)** ผ่าน [rustup.rs](https://rustup.rs/) (ไฟล์ `rust-toolchain.toml` จะดึงคอมโพเนนต์ `llvm-tools` ให้อัตโนมัติ)
2. รันสคริปต์บิลด์และแพ็กเกจแบบขั้นตอนเดียว:

```powershell
.\update.bat
```

สคริปต์ `update.bat` และ `build.rs` จะจัดการขั้นตอนต่อไปนี้ให้อัตโนมัติ:
- คอมไพล์ตัวช่วยลิงก์แบบพกพา (`scripts/dlltool-wrap.rs` และ `scripts/gcc-lld-wrap.rs` สำหรับใช้ `rust-lld` + `llvm-dlltool` ป้องกันอาการแครช `0xc0000005` จากตาราง Short-Import ของ GNU `ld`)
- ฝังไอคอนหลายขนาด (`16–256px`) และข้อมูล `VersionInfo` ลงใน `.exe` (มีระบบสร้าง `.res` สำรองในตัวแม้ไม่มี `rc.exe`)
- คัดลอก `WebView2Loader.dll` (x64) จากแคชของ Cargo มาวางคู่กับ `bacode-studio.exe` และโฟลเดอร์ `dist\`
- รันชุดทดสอบ `cargo test` และ `.\bacode-studio.exe --self-test` เพื่อยืนยันความถูกต้องก่อนใช้งาน
- ติดตั้งเมนูคลิกขวา Windows ได้ด้วย `.\context-menu.bat add`

---

## Credits

Created by **tonwtch** · Repository: [hokpeephokpeep/Barcode-beta](https://github.com/hokpeephokpeep/Barcode-beta)
