use crate::winfont::OutlineCmd;
use ab_glyph_rasterizer::{Point as RasPoint, Rasterizer};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::os::windows::ffi::OsStrExt;
use std::sync::OnceLock;

const KAPPA: f64 = 0.5522847498307936;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillRule {
    NonZero,
    EvenOdd,
}

#[derive(Debug, Clone)]
pub enum Paint {
    None,
    Solid([u8; 3]),
    Gradient(String),
}

#[derive(Debug, Clone)]
struct StyleProps {
    fill: Option<Paint>,
    stroke: Option<Paint>,
    stroke_width: Option<f64>,
    fill_rule: Option<FillRule>,
    opacity: Option<f64>,
    fill_opacity: Option<f64>,
    stroke_opacity: Option<f64>,
    display_none: bool,
}

impl Default for StyleProps {
    fn default() -> Self {
        Self {
            fill: None,
            stroke: None,
            stroke_width: None,
            fill_rule: None,
            opacity: None,
            fill_opacity: None,
            stroke_opacity: None,
            display_none: false,
        }
    }
}

impl StyleProps {
    fn apply_over(&mut self, other: &StyleProps) {
        if other.fill.is_some() {
            self.fill = other.fill.clone();
        }
        if other.stroke.is_some() {
            self.stroke = other.stroke.clone();
        }
        if other.stroke_width.is_some() {
            self.stroke_width = other.stroke_width;
        }
        if other.fill_rule.is_some() {
            self.fill_rule = other.fill_rule;
        }
        if other.opacity.is_some() {
            self.opacity = other.opacity;
        }
        if other.fill_opacity.is_some() {
            self.fill_opacity = other.fill_opacity;
        }
        if other.stroke_opacity.is_some() {
            self.stroke_opacity = other.stroke_opacity;
        }
        if other.display_none {
            self.display_none = true;
        }
    }
}

/// 2D affine matrix `[a, b, c, d, e, f]` mapping `(x, y) -> (a*x + c*y + e, b*x + d*y + f)`
#[derive(Debug, Clone, Copy)]
pub struct Affine2D {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine2D {
    pub fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    pub fn then(self, rhs: Self) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            b: self.b * rhs.a + self.d * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            d: self.b * rhs.c + self.d * rhs.d,
            e: self.a * rhs.e + self.c * rhs.f + self.e,
            f: self.b * rhs.e + self.d * rhs.f + self.f,
        }
    }

    pub fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }

    pub fn invert(self) -> Option<Self> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 {
            return None;
        }
        let inv = 1.0 / det;
        let a = self.d * inv;
        let b = -self.b * inv;
        let c = -self.c * inv;
        let d = self.a * inv;
        let e = -(a * self.e + c * self.f);
        let f = -(b * self.e + d * self.f);
        Some(Self { a, b, c, d, e, f })
    }

    pub fn avg_scale(self) -> f64 {
        let sx = (self.a * self.a + self.b * self.b).sqrt();
        let sy = (self.c * self.c + self.d * self.d).sqrt();
        0.5 * (sx + sy)
    }
}

#[derive(Debug, Clone)]
pub struct GradientStop {
    pub offset: f64,
    pub color: [u8; 3],
    pub opacity: f64,
}

#[derive(Debug, Clone)]
pub enum GradientKind {
    Linear { x1: f64, y1: f64, x2: f64, y2: f64 },
    Radial { cx: f64, cy: f64, r: f64, fx: f64, fy: f64 },
}

#[derive(Debug, Clone)]
pub struct SvgGradient {
    pub kind: GradientKind,
    pub user_space: bool,
    pub transform: Affine2D,
    pub stops: Vec<GradientStop>,
}

#[derive(Debug, Clone)]
pub struct SvgShape {
    /// Commands in SVG root viewBox coordinate space (after element/group transforms)
    pub cmds_vb: Vec<OutlineCmd>,
    pub fill: Paint,
    pub fill_rule: FillRule,
    pub fill_opacity: f64,
    pub stroke: Paint,
    pub stroke_width_vb: f64,
    pub stroke_opacity: f64,
}

#[derive(Debug, Clone)]
pub struct ParsedSvgDoc {
    pub vb_x: f64,
    pub vb_y: f64,
    pub vb_w: f64,
    pub vb_h: f64,
    pub shapes: Vec<SvgShape>,
    pub gradients: HashMap<String, SvgGradient>,
}

pub fn rounded_rect_cmds(x: f64, y: f64, w: f64, h: f64, rx_in: f64, ry_in: f64) -> Vec<OutlineCmd> {
    if w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let mut rx = rx_in.max(0.0);
    let mut ry = ry_in.max(0.0);
    if rx > 0.0 && ry == 0.0 {
        ry = rx;
    } else if ry > 0.0 && rx == 0.0 {
        rx = ry;
    }
    rx = rx.min(w * 0.5);
    ry = ry.min(h * 0.5);

    if rx <= 1e-6 || ry <= 1e-6 {
        return vec![
            OutlineCmd::Move(x, y),
            OutlineCmd::Line(x + w, y),
            OutlineCmd::Line(x + w, y + h),
            OutlineCmd::Line(x, y + h),
            OutlineCmd::Close,
        ];
    }

    let kx = rx * KAPPA;
    let ky = ry * KAPPA;
    vec![
        OutlineCmd::Move(x + rx, y),
        OutlineCmd::Line(x + w - rx, y),
        OutlineCmd::Cubic(x + w - rx + kx, y, x + w, y + ry - ky, x + w, y + ry),
        OutlineCmd::Line(x + w, y + h - ry),
        OutlineCmd::Cubic(x + w, y + h - ry + ky, x + w - rx + kx, y + h, x + w - rx, y + h),
        OutlineCmd::Line(x + rx, y + h),
        OutlineCmd::Cubic(x + rx - kx, y + h, x, y + h - ry + ky, x, y + h - ry),
        OutlineCmd::Line(x, y + ry),
        OutlineCmd::Cubic(x, y + ry - ky, x + rx - kx, y, x + rx, y),
        OutlineCmd::Close,
    ]
}

fn ellipse_cmds(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<OutlineCmd> {
    if rx <= 0.0 || ry <= 0.0 {
        return Vec::new();
    }
    let kx = rx * KAPPA;
    let ky = ry * KAPPA;
    vec![
        OutlineCmd::Move(cx + rx, cy),
        OutlineCmd::Cubic(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry),
        OutlineCmd::Cubic(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy),
        OutlineCmd::Cubic(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry),
        OutlineCmd::Cubic(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy),
        OutlineCmd::Close,
    ]
}

fn transform_cmds(cmds: &[OutlineCmd], m: Affine2D) -> Vec<OutlineCmd> {
    cmds.iter()
        .map(|&cmd| match cmd {
            OutlineCmd::Move(x, y) => {
                let (nx, ny) = m.apply(x, y);
                OutlineCmd::Move(nx, ny)
            }
            OutlineCmd::Line(x, y) => {
                let (nx, ny) = m.apply(x, y);
                OutlineCmd::Line(nx, ny)
            }
            OutlineCmd::Quad(qx, qy, x, y) => {
                let (nqx, nqy) = m.apply(qx, qy);
                let (nx, ny) = m.apply(x, y);
                OutlineCmd::Quad(nqx, nqy, nx, ny)
            }
            OutlineCmd::Cubic(x1, y1, x2, y2, x, y) => {
                let (nx1, ny1) = m.apply(x1, y1);
                let (nx2, ny2) = m.apply(x2, y2);
                let (nx, ny) = m.apply(x, y);
                OutlineCmd::Cubic(nx1, ny1, nx2, ny2, nx, ny)
            }
            OutlineCmd::Close => OutlineCmd::Close,
        })
        .collect()
}

fn parse_css_color(raw: &str) -> Option<[u8; 3]> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let h = hex.trim();
        if h.len() == 3 {
            let r = u8::from_str_radix(&h[0..1], 16).ok()? * 17;
            let g = u8::from_str_radix(&h[1..2], 16).ok()? * 17;
            let b = u8::from_str_radix(&h[2..3], 16).ok()? * 17;
            return Some([r, g, b]);
        } else if h.len() >= 6 {
            let r = u8::from_str_radix(&h[0..2], 16).ok()?;
            let g = u8::from_str_radix(&h[2..4], 16).ok()?;
            let b = u8::from_str_radix(&h[4..6], 16).ok()?;
            return Some([r, g, b]);
        }
    }
    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(|c| c == ',' || c == ' ').filter(|p| !p.is_empty()).collect();
        if parts.len() >= 3 {
            let parse_ch = |p: &str| -> Option<u8> {
                if let Some(pct) = p.strip_suffix('%') {
                    let v: f64 = pct.trim().parse().ok()?;
                    Some((v * 2.55).round().clamp(0.0, 255.0) as u8)
                } else {
                    let v: f64 = p.trim().parse().ok()?;
                    Some(v.round().clamp(0.0, 255.0) as u8)
                }
            };
            return Some([parse_ch(parts[0])?, parse_ch(parts[1])?, parse_ch(parts[2])?]);
        }
    }
    match lower.as_str() {
        "black" => Some([0, 0, 0]),
        "white" => Some([255, 255, 255]),
        "red" => Some([255, 0, 0]),
        "green" => Some([0, 128, 0]),
        "lime" => Some([0, 255, 0]),
        "blue" => Some([0, 0, 255]),
        "yellow" => Some([255, 255, 0]),
        "cyan" | "aqua" => Some([0, 255, 255]),
        "magenta" | "fuchsia" => Some([255, 0, 255]),
        "orange" => Some([255, 165, 0]),
        "purple" => Some([128, 0, 128]),
        "gray" | "grey" => Some([128, 128, 128]),
        "navy" => Some([0, 0, 128]),
        "teal" => Some([0, 128, 128]),
        _ => None,
    }
}

fn parse_paint(raw: &str) -> Option<Paint> {
    let s = raw.trim();
    if s.eq_ignore_ascii_case("none") || s.eq_ignore_ascii_case("transparent") {
        return Some(Paint::None);
    }
    if let Some(rest) = s.strip_prefix("url(").and_then(|v| v.strip_suffix(')')) {
        let id = rest.trim().trim_matches(|c| c == '"' || c == '\'');
        if let Some(id_clean) = id.strip_prefix('#') {
            return Some(Paint::Gradient(id_clean.to_string()));
        }
    }
    parse_css_color(s).map(Paint::Solid)
}

fn parse_num_unit(raw: &str) -> Option<f64> {
    let s = raw.trim();
    if let Some(pct) = s.strip_suffix('%') {
        return pct.trim().parse::<f64>().ok().map(|v| v / 100.0);
    }
    let end = s
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != '+' && c != 'e' && c != 'E')
        .unwrap_or(s.len());
    if end == 0 {
        None
    } else {
        s[..end].parse::<f64>().ok()
    }
}

fn parse_style_decls(decls: &str) -> StyleProps {
    let mut sp = StyleProps::default();
    for item in decls.split(';') {
        let Some((k_raw, v_raw)) = item.split_once(':') else { continue };
        let k = k_raw.trim().to_ascii_lowercase();
        let v = v_raw.trim().trim_end_matches("!important").trim();
        apply_style_kv(&mut sp, &k, v);
    }
    sp
}

fn apply_style_kv(sp: &mut StyleProps, k: &str, v: &str) {
    match k {
        "fill" => {
            if let Some(p) = parse_paint(v) {
                sp.fill = Some(p);
            }
        }
        "stroke" => {
            if let Some(p) = parse_paint(v) {
                sp.stroke = Some(p);
            }
        }
        "stroke-width" => {
            if let Some(w) = parse_num_unit(v) {
                sp.stroke_width = Some(w.max(0.0));
            }
        }
        "fill-rule" => {
            if v.eq_ignore_ascii_case("evenodd") {
                sp.fill_rule = Some(FillRule::EvenOdd);
            } else if v.eq_ignore_ascii_case("nonzero") {
                sp.fill_rule = Some(FillRule::NonZero);
            }
        }
        "opacity" => {
            if let Some(o) = parse_num_unit(v) {
                sp.opacity = Some(o.clamp(0.0, 1.0));
            }
        }
        "fill-opacity" => {
            if let Some(o) = parse_num_unit(v) {
                sp.fill_opacity = Some(o.clamp(0.0, 1.0));
            }
        }
        "stroke-opacity" => {
            if let Some(o) = parse_num_unit(v) {
                sp.stroke_opacity = Some(o.clamp(0.0, 1.0));
            }
        }
        "display" => {
            if v.eq_ignore_ascii_case("none") {
                sp.display_none = true;
            }
        }
        _ => {}
    }
}

fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(idx) = rest.find("/*") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 2..];
        if let Some(end) = after.find("*/") {
            rest = &after[end + 2..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn parse_css_classes(svg: &str) -> HashMap<String, StyleProps> {
    let mut map: HashMap<String, StyleProps> = HashMap::new();
    let mut pos = 0;
    while let Some(s_rel) = svg[pos..].find("<style") {
        let s_idx = pos + s_rel;
        let Some(gt_rel) = svg[s_idx..].find('>') else { break };
        let body_start = s_idx + gt_rel + 1;
        let Some(end_rel) = svg[body_start..].find("</style>") else { break };
        let css_raw = &svg[body_start..body_start + end_rel];
        pos = body_start + end_rel + 8;

        let css = strip_css_comments(css_raw);
        for block in css.split('}') {
            let Some((sels, decls)) = block.split_once('{') else { continue };
            let props = parse_style_decls(decls);
            for sel in sels.split(',') {
                let s = sel.trim();
                if let Some(cls) = s.strip_prefix('.') {
                    let entry = map.entry(cls.trim().to_string()).or_default();
                    entry.apply_over(&props);
                }
            }
        }
    }
    map
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut i = 0;
    // Skip `<tagName`
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' || bytes[i] == b'/' {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = &tag[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let val_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let val = &tag[val_start..i];
                if i < bytes.len() {
                    i += 1;
                }
                if name.eq_ignore_ascii_case(attr) {
                    return Some(val.to_string());
                }
            } else {
                let val_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                let val = &tag[val_start..i];
                if name.eq_ignore_ascii_case(attr) {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn parse_numbers_list(s: &str) -> Vec<f64> {
    let mut nums = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if let Some((v, next_i)) = read_svg_number(bytes, i) {
            nums.push(v);
            i = next_i;
        } else {
            i += 1;
        }
    }
    nums
}

fn parse_transform(raw: &str) -> Affine2D {
    let mut cur = Affine2D::identity();
    let mut rest = raw.trim();
    while let Some(open) = rest.find('(') {
        let fn_name = rest[..open].trim().to_ascii_lowercase();
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find(')') else { break };
        let nums = parse_numbers_list(&after_open[..close]);
        rest = after_open[close + 1..].trim_start_matches(|c: char| c.is_whitespace() || c == ',');

        let m = match fn_name.as_str() {
            "translate" => {
                let tx = nums.first().copied().unwrap_or(0.0);
                let ty = nums.get(1).copied().unwrap_or(0.0);
                Affine2D { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: tx, f: ty }
            }
            "scale" => {
                let sx = nums.first().copied().unwrap_or(1.0);
                let sy = nums.get(1).copied().unwrap_or(sx);
                Affine2D { a: sx, b: 0.0, c: 0.0, d: sy, e: 0.0, f: 0.0 }
            }
            "rotate" => {
                let deg = nums.first().copied().unwrap_or(0.0);
                let rad = deg.to_radians();
                let (sin_a, cos_a) = rad.sin_cos();
                let rot = Affine2D { a: cos_a, b: sin_a, c: -sin_a, d: cos_a, e: 0.0, f: 0.0 };
                if nums.len() >= 3 {
                    let cx = nums[1];
                    let cy = nums[2];
                    let t1 = Affine2D { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: cx, f: cy };
                    let t2 = Affine2D { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: -cx, f: -cy };
                    t1.then(rot).then(t2)
                } else {
                    rot
                }
            }
            "matrix" if nums.len() >= 6 => Affine2D {
                a: nums[0],
                b: nums[1],
                c: nums[2],
                d: nums[3],
                e: nums[4],
                f: nums[5],
            },
            _ => Affine2D::identity(),
        };
        cur = cur.then(m);
    }
    cur
}

fn read_svg_number(bytes: &[u8], start: usize) -> Option<(f64, usize)> {
    let mut i = start;
    if i >= bytes.len() {
        return None;
    }
    if bytes[i] == b'+' || bytes[i] == b'-' {
        i += 1;
    }
    let mut has_digits = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        has_digits = true;
        i += 1;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            has_digits = true;
            i += 1;
        }
    }
    if !has_digits {
        return None;
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let exp_start = i;
        i += 1;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
            i += 1;
        }
        let mut exp_digits = false;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            exp_digits = true;
            i += 1;
        }
        if !exp_digits {
            i = exp_start;
        }
    }
    let s = std::str::from_utf8(&bytes[start..i]).ok()?;
    let val = s.parse::<f64>().ok()?;
    Some((val, i))
}

fn skip_ws_comma(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
        i += 1;
    }
    i
}

fn arc_to_cubics(
    cmds: &mut Vec<OutlineCmd>,
    x1: f64,
    y1: f64,
    mut rx: f64,
    mut ry: f64,
    phi_deg: f64,
    large_arc: bool,
    sweep: bool,
    x2: f64,
    y2: f64,
) {
    if (x1 - x2).abs() < 1e-9 && (y1 - y2).abs() < 1e-9 {
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-9 || ry < 1e-9 {
        cmds.push(OutlineCmd::Line(x2, y2));
        return;
    }

    let phi = phi_deg.to_radians();
    let (sin_phi, cos_phi) = phi.sin_cos();
    let dx2 = (x1 - x2) * 0.5;
    let dy2 = (y1 - y2) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let mut rx_sq = rx * rx;
    let mut ry_sq = ry * ry;
    let x1p_sq = x1p * x1p;
    let y1p_sq = y1p * y1p;

    let lambda = x1p_sq / rx_sq + y1p_sq / ry_sq;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx_sq = rx * rx;
        ry_sq = ry * ry;
    }

    let num = (rx_sq * ry_sq - rx_sq * y1p_sq - ry_sq * x1p_sq).max(0.0);
    let den = (rx_sq * y1p_sq + ry_sq * x1p_sq).max(1e-18);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);

    let cx = cos_phi * cxp - sin_phi * cyp + (x1 + x2) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (y1 + y2) * 0.5;

    let angle_between = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let det = ux * vy - uy * vx;
        det.atan2(dot)
    };

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = angle_between(1.0, 0.0, ux, uy);
    let mut dtheta = angle_between(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= std::f64::consts::TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += std::f64::consts::TAU;
    }

    let segs = ((dtheta.abs() / (std::f64::consts::FRAC_PI_2 + 0.001)).ceil() as usize).max(1);
    let step = dtheta / segs as f64;
    let alpha = (4.0 / 3.0) * (step * 0.25).tan();

    let map_unit = |px: f64, py: f64| -> (f64, f64) {
        let sx = px * rx;
        let sy = py * ry;
        (
            cos_phi * sx - sin_phi * sy + cx,
            sin_phi * sx + cos_phi * sy + cy,
        )
    };

    let mut t = theta1;
    for _ in 0..segs {
        let t_next = t + step;
        let (sin1, cos1) = t.sin_cos();
        let (sin2, cos2) = t_next.sin_cos();

        let (c1x, c1y) = map_unit(cos1 - alpha * sin1, sin1 + alpha * cos1);
        let (c2x, c2y) = map_unit(cos2 + alpha * sin2, sin2 - alpha * cos2);
        let (ex, ey) = map_unit(cos2, sin2);
        cmds.push(OutlineCmd::Cubic(c1x, c1y, c2x, c2y, ex, ey));
        t = t_next;
    }
}

pub fn parse_svg_path(d: &str) -> Vec<OutlineCmd> {
    let mut cmds = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0;
    let mut cmd_ch: u8 = 0;
    let mut prev_cmd: u8 = 0;

    let mut cur_x = 0.0_f64;
    let mut cur_y = 0.0_f64;
    let mut sub_x = 0.0_f64;
    let mut sub_y = 0.0_f64;
    let mut last_c_ctrl: Option<(f64, f64)> = None;
    let mut last_q_ctrl: Option<(f64, f64)> = None;

    let next_num = |idx: &mut usize| -> Option<f64> {
        *idx = skip_ws_comma(bytes, *idx);
        let (v, ni) = read_svg_number(bytes, *idx)?;
        *idx = ni;
        Some(v)
    };

    let next_flag = |idx: &mut usize| -> Option<bool> {
        *idx = skip_ws_comma(bytes, *idx);
        if *idx < bytes.len() && (bytes[*idx] == b'0' || bytes[*idx] == b'1') {
            let f = bytes[*idx] == b'1';
            *idx += 1;
            Some(f)
        } else {
            None
        }
    };

    while i < bytes.len() {
        i = skip_ws_comma(bytes, i);
        if i >= bytes.len() {
            break;
        }
        let b = bytes[i];
        if b.is_ascii_alphabetic() {
            cmd_ch = b;
            i += 1;
        } else if cmd_ch == 0 {
            i += 1;
            continue;
        }

        match cmd_ch {
            b'M' | b'm' => {
                let rel = cmd_ch == b'm';
                let (Some(x), Some(y)) = (next_num(&mut i), next_num(&mut i)) else { break };
                let nx = if rel { cur_x + x } else { x };
                let ny = if rel { cur_y + y } else { y };
                cmds.push(OutlineCmd::Move(nx, ny));
                cur_x = nx;
                cur_y = ny;
                sub_x = nx;
                sub_y = ny;
                last_c_ctrl = None;
                last_q_ctrl = None;
                prev_cmd = cmd_ch;
                cmd_ch = if rel { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let rel = cmd_ch == b'l';
                let (Some(x), Some(y)) = (next_num(&mut i), next_num(&mut i)) else { break };
                let nx = if rel { cur_x + x } else { x };
                let ny = if rel { cur_y + y } else { y };
                cmds.push(OutlineCmd::Line(nx, ny));
                cur_x = nx;
                cur_y = ny;
                last_c_ctrl = None;
                last_q_ctrl = None;
                prev_cmd = cmd_ch;
            }
            b'H' | b'h' => {
                let rel = cmd_ch == b'h';
                let Some(x) = next_num(&mut i) else { break };
                let nx = if rel { cur_x + x } else { x };
                cmds.push(OutlineCmd::Line(nx, cur_y));
                cur_x = nx;
                last_c_ctrl = None;
                last_q_ctrl = None;
                prev_cmd = cmd_ch;
            }
            b'V' | b'v' => {
                let rel = cmd_ch == b'v';
                let Some(y) = next_num(&mut i) else { break };
                let ny = if rel { cur_y + y } else { y };
                cmds.push(OutlineCmd::Line(cur_x, ny));
                cur_y = ny;
                last_c_ctrl = None;
                last_q_ctrl = None;
                prev_cmd = cmd_ch;
            }
            b'C' | b'c' => {
                let rel = cmd_ch == b'c';
                let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                ) else {
                    break;
                };
                let (ox, oy) = if rel { (cur_x, cur_y) } else { (0.0, 0.0) };
                let (nx1, ny1) = (ox + x1, oy + y1);
                let (nx2, ny2) = (ox + x2, oy + y2);
                let (nx, ny) = (ox + x, oy + y);
                cmds.push(OutlineCmd::Cubic(nx1, ny1, nx2, ny2, nx, ny));
                cur_x = nx;
                cur_y = ny;
                last_c_ctrl = Some((nx2, ny2));
                last_q_ctrl = None;
                prev_cmd = cmd_ch;
            }
            b'S' | b's' => {
                let rel = cmd_ch == b's';
                let (Some(x2), Some(y2), Some(x), Some(y)) = (
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                ) else {
                    break;
                };
                let (nx1, ny1) = if matches!(prev_cmd, b'C' | b'c' | b'S' | b's') {
                    if let Some((lx, ly)) = last_c_ctrl {
                        (2.0 * cur_x - lx, 2.0 * cur_y - ly)
                    } else {
                        (cur_x, cur_y)
                    }
                } else {
                    (cur_x, cur_y)
                };
                let (ox, oy) = if rel { (cur_x, cur_y) } else { (0.0, 0.0) };
                let (nx2, ny2) = (ox + x2, oy + y2);
                let (nx, ny) = (ox + x, oy + y);
                cmds.push(OutlineCmd::Cubic(nx1, ny1, nx2, ny2, nx, ny));
                cur_x = nx;
                cur_y = ny;
                last_c_ctrl = Some((nx2, ny2));
                last_q_ctrl = None;
                prev_cmd = cmd_ch;
            }
            b'Q' | b'q' => {
                let rel = cmd_ch == b'q';
                let (Some(qx), Some(qy), Some(x), Some(y)) = (
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                ) else {
                    break;
                };
                let (ox, oy) = if rel { (cur_x, cur_y) } else { (0.0, 0.0) };
                let (nqx, nqy) = (ox + qx, oy + qy);
                let (nx, ny) = (ox + x, oy + y);
                cmds.push(OutlineCmd::Quad(nqx, nqy, nx, ny));
                cur_x = nx;
                cur_y = ny;
                last_q_ctrl = Some((nqx, nqy));
                last_c_ctrl = None;
                prev_cmd = cmd_ch;
            }
            b'T' | b't' => {
                let rel = cmd_ch == b't';
                let (Some(x), Some(y)) = (next_num(&mut i), next_num(&mut i)) else { break };
                let (nqx, nqy) = if matches!(prev_cmd, b'Q' | b'q' | b'T' | b't') {
                    if let Some((lx, ly)) = last_q_ctrl {
                        (2.0 * cur_x - lx, 2.0 * cur_y - ly)
                    } else {
                        (cur_x, cur_y)
                    }
                } else {
                    (cur_x, cur_y)
                };
                let (ox, oy) = if rel { (cur_x, cur_y) } else { (0.0, 0.0) };
                let (nx, ny) = (ox + x, oy + y);
                cmds.push(OutlineCmd::Quad(nqx, nqy, nx, ny));
                cur_x = nx;
                cur_y = ny;
                last_q_ctrl = Some((nqx, nqy));
                last_c_ctrl = None;
                prev_cmd = cmd_ch;
            }
            b'A' | b'a' => {
                let rel = cmd_ch == b'a';
                let (Some(rx), Some(ry), Some(rot), Some(la), Some(sw), Some(x), Some(y)) = (
                    next_num(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                    next_flag(&mut i),
                    next_flag(&mut i),
                    next_num(&mut i),
                    next_num(&mut i),
                ) else {
                    break;
                };
                let nx = if rel { cur_x + x } else { x };
                let ny = if rel { cur_y + y } else { y };
                arc_to_cubics(&mut cmds, cur_x, cur_y, rx, ry, rot, la, sw, nx, ny);
                cur_x = nx;
                cur_y = ny;
                last_c_ctrl = None;
                last_q_ctrl = None;
                prev_cmd = cmd_ch;
            }
            b'Z' | b'z' => {
                cmds.push(OutlineCmd::Close);
                cur_x = sub_x;
                cur_y = sub_y;
                last_c_ctrl = None;
                last_q_ctrl = None;
                prev_cmd = cmd_ch;
                cmd_ch = 0;
            }
            _ => {
                break;
            }
        }
    }
    cmds
}

fn parse_element_style(tag: &str, css_classes: &HashMap<String, StyleProps>, parent: &StyleProps) -> StyleProps {
    let mut sp = parent.clone();
    // element-level opacity is not inherited multiplicatively through StyleProps directly unless merged
    sp.opacity = None;

    for key in [
        "fill",
        "stroke",
        "stroke-width",
        "fill-rule",
        "opacity",
        "fill-opacity",
        "stroke-opacity",
        "display",
    ] {
        if let Some(val) = extract_attr(tag, key) {
            apply_style_kv(&mut sp, key, &val);
        }
    }
    if let Some(cls_attr) = extract_attr(tag, "class") {
        for cls in cls_attr.split_whitespace() {
            if let Some(c_props) = css_classes.get(cls) {
                sp.apply_over(c_props);
            }
        }
    }
    if let Some(inline) = extract_attr(tag, "style") {
        let i_props = parse_style_decls(&inline);
        sp.apply_over(&i_props);
    }
    if let Some(op) = sp.opacity {
        let parent_op = parent.opacity.unwrap_or(1.0);
        sp.opacity = Some((parent_op * op).clamp(0.0, 1.0));
    } else {
        sp.opacity = parent.opacity;
    }
    sp
}

fn parse_gradients(svg: &str) -> HashMap<String, SvgGradient> {
    let mut map = HashMap::new();
    let mut pos = 0;
    while let Some(rel) = svg[pos..].find('<') {
        let start = pos + rel;
        if svg[start..].starts_with("<!--") {
            if let Some(end_c) = svg[start + 4..].find("-->") {
                pos = start + 4 + end_c + 3;
                continue;
            } else {
                break;
            }
        }
        let Some(gt_rel) = svg[start..].find('>') else { break };
        let tag = &svg[start..start + gt_rel + 1];
        pos = start + gt_rel + 1;

        let is_radial = tag.starts_with("<radialGradient");
        let is_linear = tag.starts_with("<linearGradient");
        if !is_radial && !is_linear {
            continue;
        }
        let Some(id) = extract_attr(tag, "id") else { continue };
        let self_closing = tag.ends_with("/>");
        let end_tag = if is_radial { "</radialGradient>" } else { "</linearGradient>" };
        let body = if self_closing {
            ""
        } else if let Some(end_rel) = svg[pos..].find(end_tag) {
            let b = &svg[pos..pos + end_rel];
            pos += end_rel + end_tag.len();
            b
        } else {
            ""
        };

        let user_space = extract_attr(tag, "gradientUnits")
            .map(|u| u == "userSpaceOnUse")
            .unwrap_or(false);
        let transform = extract_attr(tag, "gradientTransform")
            .map(|t| parse_transform(&t))
            .unwrap_or_else(Affine2D::identity);

        let kind = if is_radial {
            let def_c = if user_space { 12.0 } else { 0.5 };
            let cx = extract_attr(tag, "cx").and_then(|v| parse_num_unit(&v)).unwrap_or(def_c);
            let cy = extract_attr(tag, "cy").and_then(|v| parse_num_unit(&v)).unwrap_or(def_c);
            let r = extract_attr(tag, "r").and_then(|v| parse_num_unit(&v)).unwrap_or(def_c);
            let fx = extract_attr(tag, "fx").and_then(|v| parse_num_unit(&v)).unwrap_or(cx);
            let fy = extract_attr(tag, "fy").and_then(|v| parse_num_unit(&v)).unwrap_or(cy);
            GradientKind::Radial { cx, cy, r, fx, fy }
        } else {
            let x1 = extract_attr(tag, "x1").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
            let y1 = extract_attr(tag, "y1").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
            let x2 = extract_attr(tag, "x2")
                .and_then(|v| parse_num_unit(&v))
                .unwrap_or(if user_space { 24.0 } else { 1.0 });
            let y2 = extract_attr(tag, "y2").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
            GradientKind::Linear { x1, y1, x2, y2 }
        };

        let mut stops = Vec::new();
        let mut bpos = 0;
        while let Some(s_rel) = body[bpos..].find("<stop") {
            let s_start = bpos + s_rel;
            let Some(s_gt) = body[s_start..].find('>') else { break };
            let stag = &body[s_start..s_start + s_gt + 1];
            bpos = s_start + s_gt + 1;

            let offset = extract_attr(stag, "offset")
                .and_then(|v| parse_num_unit(&v))
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            let mut color = extract_attr(stag, "stop-color")
                .and_then(|v| parse_css_color(&v))
                .unwrap_or([0, 0, 0]);
            let mut opacity = extract_attr(stag, "stop-opacity")
                .and_then(|v| parse_num_unit(&v))
                .unwrap_or(1.0)
                .clamp(0.0, 1.0);

            if let Some(inline) = extract_attr(stag, "style") {
                for item in inline.split(';') {
                    if let Some((k, v)) = item.split_once(':') {
                        let k = k.trim().to_ascii_lowercase();
                        let v = v.trim();
                        if k == "stop-color" {
                            if let Some(c) = parse_css_color(v) {
                                color = c;
                            }
                        } else if k == "stop-opacity" {
                            if let Some(o) = parse_num_unit(v) {
                                opacity = o.clamp(0.0, 1.0);
                            }
                        }
                    }
                }
            }
            stops.push(GradientStop { offset, color, opacity });
        }
        stops.sort_by(|a, b| a.offset.partial_cmp(&b.offset).unwrap_or(std::cmp::Ordering::Equal));
        if !stops.is_empty() {
            map.insert(
                id,
                SvgGradient {
                    kind,
                    user_space,
                    transform,
                    stops,
                },
            );
        }
    }
    map
}

pub fn parse_svg_logo_doc(raw: &str) -> Option<ParsedSvgDoc> {
    let svg_idx = raw.find("<svg")?;
    let svg_gt = raw[svg_idx..].find('>')?;
    let root_tag = &raw[svg_idx..svg_idx + svg_gt + 1];

    let (vb_x, vb_y, vb_w, vb_h) = if let Some(vb) = extract_attr(root_tag, "viewBox") {
        let nums = parse_numbers_list(&vb);
        if nums.len() >= 4 && nums[2] > 0.0 && nums[3] > 0.0 {
            (nums[0], nums[1], nums[2], nums[3])
        } else {
            (0.0, 0.0, 24.0, 24.0)
        }
    } else {
        let w = extract_attr(root_tag, "width").and_then(|v| parse_num_unit(&v)).unwrap_or(24.0);
        let h = extract_attr(root_tag, "height").and_then(|v| parse_num_unit(&v)).unwrap_or(24.0);
        (0.0, 0.0, w.max(1.0), h.max(1.0))
    };

    let css_classes = parse_css_classes(raw);
    let gradients = parse_gradients(raw);

    let default_root = StyleProps {
        fill: Some(Paint::Solid([0, 0, 0])),
        stroke: Some(Paint::None),
        stroke_width: Some(1.0),
        fill_rule: Some(FillRule::NonZero),
        opacity: Some(1.0),
        fill_opacity: Some(1.0),
        stroke_opacity: Some(1.0),
        display_none: false,
    };
    let root_style = parse_element_style(root_tag, &css_classes, &default_root);

    let mut stack: Vec<(StyleProps, Affine2D)> = vec![(root_style, Affine2D::identity())];
    let mut shapes = Vec::new();
    let mut pos = svg_idx + svg_gt + 1;
    let mut skip_depth: usize = 0;

    while let Some(rel) = raw[pos..].find('<') {
        let start = pos + rel;
        if raw[start..].starts_with("<!--") {
            if let Some(end_c) = raw[start + 4..].find("-->") {
                pos = start + 4 + end_c + 3;
                continue;
            } else {
                break;
            }
        }
        if raw[start..].starts_with("<![CDATA[") {
            if let Some(end_cd) = raw[start + 9..].find("]]>") {
                pos = start + 9 + end_cd + 3;
                continue;
            } else {
                break;
            }
        }
        let Some(gt_rel) = raw[start..].find('>') else { break };
        let tag = &raw[start..start + gt_rel + 1];
        pos = start + gt_rel + 1;

        if tag.starts_with("<?") || tag.starts_with("<!") {
            continue;
        }
        if tag.starts_with("</") {
            let close_name = tag[2..tag.len() - 1].trim();
            if close_name.eq_ignore_ascii_case("svg") {
                break;
            }
            if matches!(
                close_name.to_ascii_lowercase().as_str(),
                "defs" | "style" | "clippath" | "mask" | "symbol" | "lineargradient" | "radialgradient"
            ) {
                skip_depth = skip_depth.saturating_sub(1);
                continue;
            }
            if skip_depth == 0 && close_name.eq_ignore_ascii_case("g") && stack.len() > 1 {
                stack.pop();
            }
            continue;
        }

        let self_closing = tag.ends_with("/>");
        let name_end = tag[1..]
            .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
            .map(|idx| idx + 1)
            .unwrap_or(tag.len() - 1);
        let tag_name = tag[1..name_end].to_ascii_lowercase();

        if matches!(
            tag_name.as_str(),
            "defs" | "style" | "clippath" | "mask" | "symbol" | "lineargradient" | "radialgradient"
        ) {
            if !self_closing {
                skip_depth += 1;
            }
            continue;
        }
        if skip_depth > 0 {
            continue;
        }

        let (parent_style, parent_xf) = stack.last().cloned().unwrap();
        let cur_style = parse_element_style(tag, &css_classes, &parent_style);
        let local_xf = extract_attr(tag, "transform")
            .map(|t| parse_transform(&t))
            .unwrap_or_else(Affine2D::identity);
        let cur_xf = parent_xf.then(local_xf);

        if tag_name == "g" {
            if !self_closing {
                stack.push((cur_style, cur_xf));
            }
            continue;
        }

        if cur_style.display_none {
            continue;
        }

        let local_cmds = match tag_name.as_str() {
            "path" => extract_attr(tag, "d").map(|d| parse_svg_path(&d)).unwrap_or_default(),
            "rect" => {
                let x = extract_attr(tag, "x").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let y = extract_attr(tag, "y").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let w = extract_attr(tag, "width").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let h = extract_attr(tag, "height").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let rx = extract_attr(tag, "rx").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let ry = extract_attr(tag, "ry").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                rounded_rect_cmds(x, y, w, h, rx, ry)
            }
            "circle" => {
                let cx = extract_attr(tag, "cx").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let cy = extract_attr(tag, "cy").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let r = extract_attr(tag, "r").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                ellipse_cmds(cx, cy, r, r)
            }
            "ellipse" => {
                let cx = extract_attr(tag, "cx").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let cy = extract_attr(tag, "cy").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let rx = extract_attr(tag, "rx").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let ry = extract_attr(tag, "ry").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                ellipse_cmds(cx, cy, rx, ry)
            }
            "polygon" | "polyline" => {
                let pts = extract_attr(tag, "points").map(|p| parse_numbers_list(&p)).unwrap_or_default();
                let mut c = Vec::new();
                for (idx, pair) in pts.chunks_exact(2).enumerate() {
                    if idx == 0 {
                        c.push(OutlineCmd::Move(pair[0], pair[1]));
                    } else {
                        c.push(OutlineCmd::Line(pair[0], pair[1]));
                    }
                }
                if tag_name == "polygon" && !c.is_empty() {
                    c.push(OutlineCmd::Close);
                }
                c
            }
            "line" => {
                let x1 = extract_attr(tag, "x1").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let y1 = extract_attr(tag, "y1").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let x2 = extract_attr(tag, "x2").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                let y2 = extract_attr(tag, "y2").and_then(|v| parse_num_unit(&v)).unwrap_or(0.0);
                vec![OutlineCmd::Move(x1, y1), OutlineCmd::Line(x2, y2)]
            }
            _ => Vec::new(),
        };

        if local_cmds.is_empty() {
            continue;
        }

        let cmds_vb = transform_cmds(&local_cmds, cur_xf);
        let op = cur_style.opacity.unwrap_or(1.0);
        let fill = cur_style.fill.unwrap_or(Paint::Solid([0, 0, 0]));
        let stroke = cur_style.stroke.unwrap_or(Paint::None);
        let fill_rule = cur_style.fill_rule.unwrap_or(FillRule::NonZero);
        let fill_opacity = (op * cur_style.fill_opacity.unwrap_or(1.0)).clamp(0.0, 1.0);
        let stroke_opacity = (op * cur_style.stroke_opacity.unwrap_or(1.0)).clamp(0.0, 1.0);
        let stroke_width_vb = cur_style.stroke_width.unwrap_or(1.0) * cur_xf.avg_scale();

        if matches!(fill, Paint::None) && (matches!(stroke, Paint::None) || stroke_width_vb <= 0.0) {
            continue;
        }

        shapes.push(SvgShape {
            cmds_vb,
            fill,
            fill_rule,
            fill_opacity,
            stroke,
            stroke_width_vb,
            stroke_opacity,
        });
    }

    Some(ParsedSvgDoc {
        vb_x,
        vb_y,
        vb_w,
        vb_h,
        shapes,
        gradients,
    })
}

/// Computes the transform mapping SVG `viewBox` coordinates `(u, v)` into barcode millimeter space `(x_mm, y_mm)`
pub fn viewbox_to_mm_transform(
    doc: &ParsedSvgDoc,
    ix_mm: f64,
    iy_mm: f64,
    box_w_mm: f64,
    box_h_mm: f64,
) -> Affine2D {
    let scale = (box_w_mm / doc.vb_w).min(box_h_mm / doc.vb_h);
    let tx = ix_mm + (box_w_mm - doc.vb_w * scale) * 0.5 - doc.vb_x * scale;
    let ty = iy_mm + (box_h_mm - doc.vb_h * scale) * 0.5 - doc.vb_y * scale;
    Affine2D {
        a: scale,
        b: 0.0,
        c: 0.0,
        d: scale,
        e: tx,
        f: ty,
    }
}

fn cmds_bbox(cmds: &[OutlineCmd]) -> Option<(f64, f64, f64, f64)> {
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    let mut any = false;
    let mut add = |x: f64, y: f64| {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
        any = true;
    };
    for &c in cmds {
        match c {
            OutlineCmd::Move(x, y) | OutlineCmd::Line(x, y) => add(x, y),
            OutlineCmd::Quad(x1, y1, x, y) => {
                add(x1, y1);
                add(x, y);
            }
            OutlineCmd::Cubic(x1, y1, x2, y2, x, y) => {
                add(x1, y1);
                add(x2, y2);
                add(x, y);
            }
            OutlineCmd::Close => {}
        }
    }
    if any && max_x >= min_x && max_y >= min_y {
        Some((min_x, min_y, max_x, max_y))
    } else {
        None
    }
}

fn sample_gradient(grad: &SvgGradient, u_vb: f64, v_vb: f64, shape_bbox_vb: (f64, f64, f64, f64)) -> ([u8; 3], f64) {
    if grad.stops.is_empty() {
        return ([0, 0, 0], 0.0);
    }
    let ( mut gx, mut gy ) = if grad.user_space {
        (u_vb, v_vb)
    } else {
        let bw = (shape_bbox_vb.2 - shape_bbox_vb.0).max(1e-6);
        let bh = (shape_bbox_vb.3 - shape_bbox_vb.1).max(1e-6);
        ((u_vb - shape_bbox_vb.0) / bw, (v_vb - shape_bbox_vb.1) / bh)
    };
    if let Some(inv) = grad.transform.invert() {
        let p = inv.apply(gx, gy);
        gx = p.0;
        gy = p.1;
    }

    let t = match grad.kind {
        GradientKind::Linear { x1, y1, x2, y2 } => {
            let dx = x2 - x1;
            let dy = y2 - y1;
            let len_sq = dx * dx + dy * dy;
            if len_sq <= 1e-12 {
                0.0
            } else {
                (((gx - x1) * dx + (gy - y1) * dy) / len_sq).clamp(0.0, 1.0)
            }
        }
        GradientKind::Radial { cx, cy, r, fx, fy } => {
            let _ = (fx, fy);
            if r <= 1e-12 {
                1.0
            } else {
                (((gx - cx).hypot(gy - cy)) / r).clamp(0.0, 1.0)
            }
        }
    };

    if t <= grad.stops[0].offset {
        return (grad.stops[0].color, grad.stops[0].opacity);
    }
    let last = grad.stops.last().unwrap();
    if t >= last.offset {
        return (last.color, last.opacity);
    }
    for win in grad.stops.windows(2) {
        let a = &win[0];
        let b = &win[1];
        if t >= a.offset && t <= b.offset {
            let span = (b.offset - a.offset).max(1e-9);
            let f = ((t - a.offset) / span).clamp(0.0, 1.0);
            let r = (a.color[0] as f64 * (1.0 - f) + b.color[0] as f64 * f).round().clamp(0.0, 255.0) as u8;
            let g = (a.color[1] as f64 * (1.0 - f) + b.color[1] as f64 * f).round().clamp(0.0, 255.0) as u8;
            let bl = (a.color[2] as f64 * (1.0 - f) + b.color[2] as f64 * f).round().clamp(0.0, 255.0) as u8;
            let op = a.opacity * (1.0 - f) + b.opacity * f;
            return ([r, g, bl], op);
        }
    }
    (last.color, last.opacity)
}

/// Flattens `OutlineCmd` contours into closed polygon edge lists `Vec<(x0, y0, x1, y1)>` for scanline/even-odd & stroke tests
fn flatten_to_edges(cmds: &[OutlineCmd], close_subpaths: bool) -> Vec<(f64, f64, f64, f64)> {
    let mut edges = Vec::new();
    let mut sub_x = 0.0_f64;
    let mut sub_y = 0.0_f64;
    let mut cur_x = 0.0_f64;
    let mut cur_y = 0.0_f64;
    let mut in_sub = false;

    for &cmd in cmds {
        match cmd {
            OutlineCmd::Move(x, y) => {
                if close_subpaths && in_sub && ((cur_x - sub_x).abs() > 1e-7 || (cur_y - sub_y).abs() > 1e-7) {
                    edges.push((cur_x, cur_y, sub_x, sub_y));
                }
                sub_x = x;
                sub_y = y;
                cur_x = x;
                cur_y = y;
                in_sub = true;
            }
            OutlineCmd::Line(x, y) => {
                edges.push((cur_x, cur_y, x, y));
                cur_x = x;
                cur_y = y;
            }
            OutlineCmd::Quad(qx, qy, x, y) => {
                let steps = 12usize;
                let (x0, y0) = (cur_x, cur_y);
                for s in 1..=steps {
                    let t = s as f64 / steps as f64;
                    let mt = 1.0 - t;
                    let nx = mt * mt * x0 + 2.0 * mt * t * qx + t * t * x;
                    let ny = mt * mt * y0 + 2.0 * mt * t * qy + t * t * y;
                    edges.push((cur_x, cur_y, nx, ny));
                    cur_x = nx;
                    cur_y = ny;
                }
            }
            OutlineCmd::Cubic(x1, y1, x2, y2, x, y) => {
                let steps = 16usize;
                let (x0, y0) = (cur_x, cur_y);
                for s in 1..=steps {
                    let t = s as f64 / steps as f64;
                    let mt = 1.0 - t;
                    let nx = mt * mt * mt * x0
                        + 3.0 * mt * mt * t * x1
                        + 3.0 * mt * t * t * x2
                        + t * t * t * x;
                    let ny = mt * mt * mt * y0
                        + 3.0 * mt * mt * t * y1
                        + 3.0 * mt * t * t * y2
                        + t * t * t * y;
                    edges.push((cur_x, cur_y, nx, ny));
                    cur_x = nx;
                    cur_y = ny;
                }
            }
            OutlineCmd::Close => {
                if in_sub && ((cur_x - sub_x).abs() > 1e-7 || (cur_y - sub_y).abs() > 1e-7) {
                    edges.push((cur_x, cur_y, sub_x, sub_y));
                }
                cur_x = sub_x;
                cur_y = sub_y;
                in_sub = false;
            }
        }
    }
    if close_subpaths && in_sub && ((cur_x - sub_x).abs() > 1e-7 || (cur_y - sub_y).abs() > 1e-7) {
        edges.push((cur_x, cur_y, sub_x, sub_y));
    }
    edges
}

fn point_in_edges(px: f64, py: f64, edges: &[(f64, f64, f64, f64)], rule: FillRule) -> bool {
    let mut winding: i32 = 0;
    let mut crossings: u32 = 0;
    for &(x0, y0, x1, y1) in edges {
        if (y0 <= py && y1 > py) || (y1 <= py && y0 > py) {
            let t = (py - y0) / (y1 - y0);
            let ix = x0 + t * (x1 - x0);
            if px < ix {
                crossings += 1;
                if y1 > y0 {
                    winding += 1;
                } else {
                    winding -= 1;
                }
            }
        }
    }
    match rule {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => (crossings & 1) == 1,
    }
}

fn blend_rgba_over(buf: &mut [u8], width: u32, height: u32, x: u32, y: u32, rgb: [u8; 3], alpha: f64) {
    if x >= width || y >= height || alpha <= 0.0 {
        return;
    }
    let idx = ((y * width + x) * 4) as usize;
    let a_fg = alpha.clamp(0.0, 1.0);
    let dst_a = buf[idx + 3] as f64 / 255.0;
    let out_a = a_fg + dst_a * (1.0 - a_fg);
    if out_a > 1e-5 {
        for c in 0..3 {
            let src_c = rgb[c] as f64 / 255.0;
            let dst_c = buf[idx + c] as f64 / 255.0;
            let out_c = (src_c * a_fg + dst_c * dst_a * (1.0 - a_fg)) / out_a;
            buf[idx + c] = (out_c * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

/// Rasterizes filled `OutlineCmd` (in mm) onto `rgba` supporting both `NonZero` and `EvenOdd` fill rules
pub fn rasterize_filled_cmds_rgba(
    rgba: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    cmds_mm: &[OutlineCmd],
    px_per_mm: f64,
    rgb: [u8; 3],
    opacity: f64,
    rule: FillRule,
) {
    if cmds_mm.is_empty() || buf_w == 0 || buf_h == 0 || opacity <= 0.0 {
        return;
    }
    let Some((min_x_mm, min_y_mm, max_x_mm, max_y_mm)) = cmds_bbox(cmds_mm) else {
        return;
    };
    let bx0 = ((min_x_mm * px_per_mm).floor() as i32 - 1).max(0) as u32;
    let by0 = ((min_y_mm * px_per_mm).floor() as i32 - 1).max(0) as u32;
    let bx1 = ((max_x_mm * px_per_mm).ceil() as i32 + 1).min(buf_w as i32 - 1).max(0) as u32;
    let by1 = ((max_y_mm * px_per_mm).ceil() as i32 + 1).min(buf_h as i32 - 1).max(0) as u32;
    if bx0 > bx1 || by0 > by1 {
        return;
    }

    if rule == FillRule::NonZero {
        let rw = (bx1 - bx0 + 1) as usize;
        let rh = (by1 - by0 + 1) as usize;
        let ox = bx0 as f64;
        let oy = by0 as f64;
        let mut ras = Rasterizer::new(rw, rh);
        let to_pt = |x_mm: f64, y_mm: f64| -> RasPoint {
            RasPoint {
                x: (x_mm * px_per_mm - ox) as f32,
                y: (y_mm * px_per_mm - oy) as f32,
            }
        };
        let mut start = RasPoint { x: 0.0, y: 0.0 };
        let mut cur = start;
        let mut in_sub = false;
        for &cmd in cmds_mm {
            match cmd {
                OutlineCmd::Move(x, y) => {
                    if in_sub && (cur.x != start.x || cur.y != start.y) {
                        ras.draw_line(cur, start);
                    }
                    start = to_pt(x, y);
                    cur = start;
                    in_sub = true;
                }
                OutlineCmd::Line(x, y) => {
                    let p = to_pt(x, y);
                    ras.draw_line(cur, p);
                    cur = p;
                }
                OutlineCmd::Quad(x1, y1, x, y) => {
                    let c = to_pt(x1, y1);
                    let p = to_pt(x, y);
                    ras.draw_quad(cur, c, p);
                    cur = p;
                }
                OutlineCmd::Cubic(x1, y1, x2, y2, x, y) => {
                    let c1 = to_pt(x1, y1);
                    let c2 = to_pt(x2, y2);
                    let p = to_pt(x, y);
                    ras.draw_cubic(cur, c1, c2, p);
                    cur = p;
                }
                OutlineCmd::Close => {
                    if in_sub && (cur.x != start.x || cur.y != start.y) {
                        ras.draw_line(cur, start);
                    }
                    cur = start;
                    in_sub = false;
                }
            }
        }
        if in_sub && (cur.x != start.x || cur.y != start.y) {
            ras.draw_line(cur, start);
        }
        ras.for_each_pixel_2d(|rx, ry, cov| {
            let a = (cov as f64) * opacity;
            if a > 0.0 {
                blend_rgba_over(rgba, buf_w, buf_h, bx0 + rx, by0 + ry, rgb, a);
            }
        });
    } else {
        // 4x4 supersampled EvenOdd scanline fill
        let px_xf = Affine2D {
            a: px_per_mm,
            b: 0.0,
            c: 0.0,
            d: px_per_mm,
            e: 0.0,
            f: 0.0,
        };
        let cmds_px = transform_cmds(cmds_mm, px_xf);
        let edges = flatten_to_edges(&cmds_px, true);
        let ss = 4;
        let inv_ss = 1.0 / (ss * ss) as f64;
        for py in by0..=by1 {
            for px in bx0..=bx1 {
                let mut hits = 0usize;
                for sy in 0..ss {
                    let sample_y = py as f64 + (sy as f64 + 0.5) / ss as f64;
                    for sx in 0..ss {
                        let sample_x = px as f64 + (sx as f64 + 0.5) / ss as f64;
                        if point_in_edges(sample_x, sample_y, &edges, FillRule::EvenOdd) {
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    blend_rgba_over(rgba, buf_w, buf_h, px, py, rgb, (hits as f64 * inv_ss) * opacity);
                }
            }
        }
    }
}

fn dist_sq_seg(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let l2 = dx * dx + dy * dy;
    let t = if l2 <= 1e-12 {
        0.0
    } else {
        (((px - x0) * dx + (py - y0) * dy) / l2).clamp(0.0, 1.0)
    };
    let cx = x0 + t * dx;
    let cy = y0 + t * dy;
    (px - cx) * (px - cx) + (py - cy) * (py - cy)
}

fn rasterize_stroked_cmds_rgba(
    rgba: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    cmds_mm: &[OutlineCmd],
    px_per_mm: f64,
    stroke_w_mm: f64,
    rgb: [u8; 3],
    opacity: f64,
) {
    if cmds_mm.is_empty() || stroke_w_mm <= 0.0 || opacity <= 0.0 {
        return;
    }
    let px_xf = Affine2D {
        a: px_per_mm,
        b: 0.0,
        c: 0.0,
        d: px_per_mm,
        e: 0.0,
        f: 0.0,
    };
    let cmds_px = transform_cmds(cmds_mm, px_xf);
    let edges = flatten_to_edges(&cmds_px, false);
    if edges.is_empty() {
        return;
    }
    let half_w = (stroke_w_mm * px_per_mm * 0.5).max(0.35);
    let Some((min_x, min_y, max_x, max_y)) = cmds_bbox(&cmds_px) else { return };
    let bx0 = ((min_x - half_w - 1.5).floor() as i32).max(0) as u32;
    let by0 = ((min_y - half_w - 1.5).floor() as i32).max(0) as u32;
    let bx1 = ((max_x + half_w + 1.5).ceil() as i32).min(buf_w as i32 - 1).max(0) as u32;
    let by1 = ((max_y + half_w + 1.5).ceil() as i32).min(buf_h as i32 - 1).max(0) as u32;

    for py in by0..=by1 {
        let cy = py as f64 + 0.5;
        for px in bx0..=bx1 {
            let cx = px as f64 + 0.5;
            let mut min_d2 = f64::MAX;
            for &(x0, y0, x1, y1) in &edges {
                let d2 = dist_sq_seg(cx, cy, x0, y0, x1, y1);
                if d2 < min_d2 {
                    min_d2 = d2;
                }
            }
            let cov = (half_w + 0.5 - min_d2.sqrt()).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_rgba_over(rgba, buf_w, buf_h, px, py, rgb, cov * opacity);
            }
        }
    }
}

/// Rasterizes a parsed SVG logo (including white rounded badge, solid shapes, gradients, and strokes) onto `rgba`
pub fn rasterize_svg_logo_rgba(
    rgba: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    px_per_mm: f64,
    badge_box: (f64, f64, f64, f64, f64), // (bx, by, bw, bh, rx)
    logo_box: (f64, f64, f64, f64),       // (ix, iy, svg_w, svg_h)
    doc: &ParsedSvgDoc,
) {
    let badge_cmds = rounded_rect_cmds(badge_box.0, badge_box.1, badge_box.2, badge_box.3, badge_box.4, badge_box.4);
    rasterize_filled_cmds_rgba(rgba, buf_w, buf_h, &badge_cmds, px_per_mm, [255, 255, 255], 1.0, FillRule::NonZero);

    let xf = viewbox_to_mm_transform(doc, logo_box.0, logo_box.1, logo_box.2, logo_box.3);
    let inv_xf = xf.invert();
    let mm_scale = xf.avg_scale();

    for shape in &doc.shapes {
        let cmds_mm = transform_cmds(&shape.cmds_vb, xf);
        match &shape.fill {
            Paint::None => {}
            Paint::Solid(rgb) => {
                rasterize_filled_cmds_rgba(
                    rgba,
                    buf_w,
                    buf_h,
                    &cmds_mm,
                    px_per_mm,
                    *rgb,
                    shape.fill_opacity,
                    shape.fill_rule,
                );
            }
            Paint::Gradient(gid) => {
                if let (Some(grad), Some(inv_m), Some(vb_bbox), Some((min_x_mm, min_y_mm, max_x_mm, max_y_mm))) = (
                    doc.gradients.get(gid),
                    inv_xf,
                    cmds_bbox(&shape.cmds_vb),
                    cmds_bbox(&cmds_mm),
                ) {
                    let px_xf = Affine2D {
                        a: px_per_mm,
                        b: 0.0,
                        c: 0.0,
                        d: px_per_mm,
                        e: 0.0,
                        f: 0.0,
                    };
                    let cmds_px = transform_cmds(&cmds_mm, px_xf);
                    let edges = flatten_to_edges(&cmds_px, true);
                    let bx0 = ((min_x_mm * px_per_mm).floor() as i32 - 1).max(0) as u32;
                    let by0 = ((min_y_mm * px_per_mm).floor() as i32 - 1).max(0) as u32;
                    let bx1 = ((max_x_mm * px_per_mm).ceil() as i32 + 1).min(buf_w as i32 - 1).max(0) as u32;
                    let by1 = ((max_y_mm * px_per_mm).ceil() as i32 + 1).min(buf_h as i32 - 1).max(0) as u32;
                    let ss = 2;
                    let inv_ss = 1.0 / (ss * ss) as f64;
                    for py in by0..=by1 {
                        for px in bx0..=bx1 {
                            let mut hits = 0usize;
                            for sy in 0..ss {
                                let sy_p = py as f64 + (sy as f64 + 0.5) / ss as f64;
                                for sx in 0..ss {
                                    let sx_p = px as f64 + (sx as f64 + 0.5) / ss as f64;
                                    if point_in_edges(sx_p, sy_p, &edges, shape.fill_rule) {
                                        hits += 1;
                                    }
                                }
                            }
                            if hits > 0 {
                                let x_mm = (px as f64 + 0.5) / px_per_mm;
                                let y_mm = (py as f64 + 0.5) / px_per_mm;
                                let (u_vb, v_vb) = inv_m.apply(x_mm, y_mm);
                                let (rgb, stop_op) = sample_gradient(grad, u_vb, v_vb, vb_bbox);
                                let cov = (hits as f64 * inv_ss) * stop_op * shape.fill_opacity;
                                blend_rgba_over(rgba, buf_w, buf_h, px, py, rgb, cov);
                            }
                        }
                    }
                }
            }
        }

        if let Paint::Solid(s_rgb) = shape.stroke {
            rasterize_stroked_cmds_rgba(
                rgba,
                buf_w,
                buf_h,
                &cmds_mm,
                px_per_mm,
                shape.stroke_width_vb * mm_scale,
                s_rgb,
                shape.stroke_opacity,
            );
        }
    }
}

/// Decodes a custom `.png`, `.jpg`, or `.jpeg` file into `(rgba_bytes, width, height)`
pub fn decode_raster_image_file(path: &std::path::Path) -> Option<(Vec<u8>, u32, u32)> {
    let ext = path.extension().and_then(|e| e.to_str())?.to_ascii_lowercase();
    if ext == "png" {
        let file = std::fs::File::open(path).ok()?;
        let mut decoder = png::Decoder::new(file);
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).ok()?;
        buf.truncate(info.buffer_size());
        let w = info.width;
        let h = info.height;
        let rgba = match info.color_type {
            png::ColorType::Rgba => buf,
            png::ColorType::Rgb => {
                let mut out = Vec::with_capacity((w * h * 4) as usize);
                for c in buf.chunks_exact(3) {
                    out.extend_from_slice(&[c[0], c[1], c[2], 255]);
                }
                out
            }
            png::ColorType::GrayscaleAlpha => {
                let mut out = Vec::with_capacity((w * h * 4) as usize);
                for c in buf.chunks_exact(2) {
                    out.extend_from_slice(&[c[0], c[0], c[0], c[1]]);
                }
                out
            }
            png::ColorType::Grayscale => {
                let mut out = Vec::with_capacity((w * h * 4) as usize);
                for &g in &buf {
                    out.extend_from_slice(&[g, g, g, 255]);
                }
                out
            }
            png::ColorType::Indexed => return None,
        };
        return Some((rgba, w, h));
    }

    if matches!(ext.as_str(), "jpg" | "jpeg") {
        use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform};
        use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

        let bytes = std::fs::read(path).ok()?;
        let stream = InMemoryRandomAccessStream::new().ok()?;
        let writer = DataWriter::CreateDataWriter(&stream).ok()?;
        writer.WriteBytes(&bytes).ok()?;
        writer.StoreAsync().ok()?.join().ok()?;
        writer.FlushAsync().ok()?.join().ok()?;
        let _ = writer.DetachStream();
        stream.Seek(0).ok()?;

        let decoder = BitmapDecoder::CreateAsync(&stream).ok()?.join().ok()?;
        let w = decoder.OrientedPixelWidth().ok()?;
        let h = decoder.OrientedPixelHeight().ok()?;
        let xf = BitmapTransform::new().ok()?;
        let pixel_data = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Rgba8,
                BitmapAlphaMode::Straight,
                &xf,
                windows::Graphics::Imaging::ExifOrientationMode::RespectExifOrientation,
                windows::Graphics::Imaging::ColorManagementMode::DoNotColorManage,
            )
            .ok()?
            .join()
            .ok()?;
        let raw = pixel_data.DetachPixelData().ok()?;
        if raw.len() == (w as usize) * (h as usize) * 4 {
            return Some((raw.to_vec(), w, h));
        }
    }
    None
}

/// Blits a decoded RGBA raster logo onto `rgba` inside `logo_box` with white rounded badge
pub fn blit_raster_logo_rgba(
    rgba: &mut [u8],
    buf_w: u32,
    buf_h: u32,
    px_per_mm: f64,
    badge_box: (f64, f64, f64, f64, f64),
    logo_box: (f64, f64, f64, f64),
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
) {
    if src_w == 0 || src_h == 0 {
        return;
    }
    let badge_cmds = rounded_rect_cmds(badge_box.0, badge_box.1, badge_box.2, badge_box.3, badge_box.4, badge_box.4);
    rasterize_filled_cmds_rgba(rgba, buf_w, buf_h, &badge_cmds, px_per_mm, [255, 255, 255], 1.0, FillRule::NonZero);

    let scale = (logo_box.2 / src_w as f64).min(logo_box.3 / src_h as f64);
    let dw_mm = src_w as f64 * scale;
    let dh_mm = src_h as f64 * scale;
    let dx_mm = logo_box.0 + (logo_box.2 - dw_mm) * 0.5;
    let dy_mm = logo_box.1 + (logo_box.3 - dh_mm) * 0.5;

    let x0 = ((dx_mm * px_per_mm).floor() as i32).max(0) as u32;
    let y0 = ((dy_mm * px_per_mm).floor() as i32).max(0) as u32;
    let x1 = (((dx_mm + dw_mm) * px_per_mm).ceil() as i32).min(buf_w as i32 - 1).max(0) as u32;
    let y1 = (((dy_mm + dh_mm) * px_per_mm).ceil() as i32).min(buf_h as i32 - 1).max(0) as u32;

    for py in y0..=y1 {
        let v = (((py as f64 + 0.5) / px_per_mm - dy_mm) / dh_mm) * src_h as f64 - 0.5;
        if v < -0.5 || v >= src_h as f64 - 0.5 + 1.0 {
            continue;
        }
        let sy = v.round().clamp(0.0, (src_h - 1) as f64) as u32;
        for px in x0..=x1 {
            let u = (((px as f64 + 0.5) / px_per_mm - dx_mm) / dw_mm) * src_w as f64 - 0.5;
            if u < -0.5 || u >= src_w as f64 - 0.5 + 1.0 {
                continue;
            }
            let sx = u.round().clamp(0.0, (src_w - 1) as f64) as u32;
            let si = ((sy * src_w + sx) * 4) as usize;
            let a = src_rgba[si + 3] as f64 / 255.0;
            if a > 0.0 {
                blend_rgba_over(
                    rgba,
                    buf_w,
                    buf_h,
                    px,
                    py,
                    [src_rgba[si], src_rgba[si + 1], src_rgba[si + 2]],
                    a,
                );
            }
        }
    }
}

const LUT_N: usize = 33;
const LUT_TOTAL: usize = LUT_N * LUT_N * LUT_N;

#[repr(C)]
struct WcsProfile {
    dw_type: u32,
    p_profile_data: *const u16,
    cb_data_size: u32,
}

#[link(name = "mscms", kind = "raw-dylib")]
extern "system" {
    fn OpenColorProfileW(
        profile: *const WcsProfile,
        desired_access: u32,
        share_mode: u32,
        creation_mode: u32,
    ) -> isize;
    fn CloseColorProfile(h: isize) -> i32;
    fn CreateMultiProfileTransform(
        profiles: *const isize,
        n_profiles: u32,
        intents: *const u32,
        n_intents: u32,
        flags: u32,
        index_preferred_cmm: u32,
    ) -> isize;
    fn DeleteColorTransform(hxform: isize) -> i32;
    fn TranslateBitmapBits(
        hxform: isize,
        p_src: *const u8,
        bm_input: u32,
        dw_width: u32,
        dw_height: u32,
        dw_input_stride: u32,
        p_dest: *mut u8,
        bm_output: u32,
        dw_output_stride: u32,
        pfn: usize,
        ul_param: usize,
    ) -> i32;
}

fn open_system_icc_profile(file_name: &str) -> isize {
    let full = format!(r"C:\Windows\System32\spool\drivers\color\{}", file_name);
    if !std::path::Path::new(&full).exists() {
        return 0;
    }
    let wide: Vec<u16> = OsStr::new(&full).encode_wide().chain(std::iter::once(0)).collect();
    let prof = WcsProfile {
        dw_type: 1, // PROFILE_FILENAME
        p_profile_data: wide.as_ptr(),
        cb_data_size: (wide.len() * 2) as u32,
    };
    // PROFILE_READ = 1, FILE_SHARE_READ = 1, OPEN_EXISTING = 3
    unsafe { OpenColorProfileW(&prof, 1, 1, 3) }
}

fn build_icc_cmyk_lut() -> Option<Vec<[f32; 4]>> {
    let srgb = open_system_icc_profile("sRGB Color Space Profile.icm");
    if srgb == 0 {
        return None;
    }
    let mut cmyk = 0isize;
    for candidate in [
        "USWebCoatedSWOP.icc",
        "CoatedFOGRA39.icc",
        "JapanColor2001Coated.icc",
        "CoatedGRACoL2006.icc",
        "RSWOP.icm",
    ] {
        cmyk = open_system_icc_profile(candidate);
        if cmyk != 0 {
            break;
        }
    }
    if cmyk == 0 {
        unsafe {
            CloseColorProfile(srgb);
        }
        return None;
    }

    // INTENT_RELATIVE_COLORIMETRIC (1) with BEST_MODE (0x0002) + Black Point Compensation (0x00020000)
    // matches Adobe Illustrator's default sRGB -> CMYK color conversion.
    let profs = [srgb, cmyk];
    let intent: u32 = 1;
    let flags: u32 = 0x0002 | 0x00020000;
    let xform = unsafe { CreateMultiProfileTransform(profs.as_ptr(), 2, &intent, 1, flags, 0) };
    if xform == 0 {
        unsafe {
            CloseColorProfile(cmyk);
            CloseColorProfile(srgb);
        }
        return None;
    }

    let mut src_quads = vec![0u8; LUT_TOTAL * 4];
    for ir in 0..LUT_N {
        let r = ((ir * 255 + (LUT_N - 1) / 2) / (LUT_N - 1)) as u8;
        for ig in 0..LUT_N {
            let g = ((ig * 255 + (LUT_N - 1) / 2) / (LUT_N - 1)) as u8;
            for ib in 0..LUT_N {
                let b = ((ib * 255 + (LUT_N - 1) / 2) / (LUT_N - 1)) as u8;
                let idx = ((ir * LUT_N + ig) * LUT_N + ib) * 4;
                // BM_xRGBQUADS (0x0008) on little-endian x64 stores [B, G, R, 0]
                src_quads[idx] = b;
                src_quads[idx + 1] = g;
                src_quads[idx + 2] = r;
                src_quads[idx + 3] = 0;
            }
        }
    }

    let mut dst_quads = vec![0u8; LUT_TOTAL * 4];
    let ok = unsafe {
        TranslateBitmapBits(
            xform,
            src_quads.as_ptr(),
            0x0008, // BM_xRGBQUADS
            LUT_TOTAL as u32,
            1,
            (LUT_TOTAL * 4) as u32,
            dst_quads.as_mut_ptr(),
            0x0020, // BM_CMYKQUADS (little-endian DWORD 0xCCMMYYKK -> bytes [K, Y, M, C])
            (LUT_TOTAL * 4) as u32,
            0,
            0,
        )
    };

    unsafe {
        DeleteColorTransform(xform);
        CloseColorProfile(cmyk);
        CloseColorProfile(srgb);
    }

    if ok == 0 {
        return None;
    }

    let mut lut = Vec::with_capacity(LUT_TOTAL);
    for q in dst_quads.chunks_exact(4) {
        let c = q[3] as f32 / 255.0;
        let m = q[2] as f32 / 255.0;
        let y = q[1] as f32 / 255.0;
        let k = q[0] as f32 / 255.0;
        lut.push([c, m, y, k]);
    }
    Some(lut)
}

fn fallback_rgb_to_cmyk(rgb: [u8; 3]) -> (f64, f64, f64, f64) {
    if rgb[0] == rgb[1] && rgb[1] == rgb[2] {
        return (0.0, 0.0, 0.0, 1.0 - (rgb[0] as f64 / 255.0));
    }
    let r = rgb[0] as f64 / 255.0;
    let g = rgb[1] as f64 / 255.0;
    let b = rgb[2] as f64 / 255.0;
    let k = 1.0 - r.max(g).max(b);
    if k >= 1.0 - 1e-6 {
        return (0.0, 0.0, 0.0, 1.0);
    }
    let denom = 1.0 - k;
    ((1.0 - r - k) / denom, (1.0 - g - k) / denom, (1.0 - b - k) / denom, k)
}

/// Converts sRGB `[r, g, b]` to print CMYK `(c, m, y, k)` using Windows WCS/ICC Color Management
/// (`sRGB` -> `USWebCoatedSWOP` / `CoatedFOGRA39` / `JapanColor2001Coated` / `RSWOP.icm`)
/// via a cached `33x33x33` trilinear LUT so colors match Adobe Illustrator's CMYK conversion.
pub fn srgb_to_cmyk_icc(rgb: [u8; 3]) -> (f64, f64, f64, f64) {
    if rgb == [255, 255, 255] {
        return (0.0, 0.0, 0.0, 0.0);
    }
    static ICC_LUT: OnceLock<Option<Vec<[f32; 4]>>> = OnceLock::new();
    let Some(lut) = ICC_LUT.get_or_init(build_icc_cmyk_lut).as_ref() else {
        return fallback_rgb_to_cmyk(rgb);
    };

    let scale = (LUT_N - 1) as f64 / 255.0;
    let rf = rgb[0] as f64 * scale;
    let gf = rgb[1] as f64 * scale;
    let bf = rgb[2] as f64 * scale;

    let r0 = (rf.floor() as usize).min(LUT_N - 1);
    let g0 = (gf.floor() as usize).min(LUT_N - 1);
    let b0 = (bf.floor() as usize).min(LUT_N - 1);
    let r1 = (r0 + 1).min(LUT_N - 1);
    let g1 = (g0 + 1).min(LUT_N - 1);
    let b1 = (b0 + 1).min(LUT_N - 1);

    let dr = (rf - r0 as f64) as f32;
    let dg = (gf - g0 as f64) as f32;
    let db = (bf - b0 as f64) as f32;

    let at = |ir: usize, ig: usize, ib: usize| -> [f32; 4] {
        lut[(ir * LUT_N + ig) * LUT_N + ib]
    };

    let c000 = at(r0, g0, b0);
    let c001 = at(r0, g0, b1);
    let c010 = at(r0, g1, b0);
    let c011 = at(r0, g1, b1);
    let c100 = at(r1, g0, b0);
    let c101 = at(r1, g0, b1);
    let c110 = at(r1, g1, b0);
    let c111 = at(r1, g1, b1);

    let mut out = [0.0f64; 4];
    for ch in 0..4 {
        let c00 = c000[ch] * (1.0 - db) + c001[ch] * db;
        let c01 = c010[ch] * (1.0 - db) + c011[ch] * db;
        let c10 = c100[ch] * (1.0 - db) + c101[ch] * db;
        let c11 = c110[ch] * (1.0 - db) + c111[ch] * db;
        let c0 = c00 * (1.0 - dg) + c01 * dg;
        let c1 = c10 * (1.0 - dg) + c11 * dg;
        out[ch] = ((c0 * (1.0 - dr) + c1 * dr) as f64).clamp(0.0, 1.0);
    }
    (out[0], out[1], out[2], out[3])
}

fn rgb_to_cmyk(rgb: [u8; 3]) -> (f64, f64, f64, f64) {
    srgb_to_cmyk_icc(rgb)
}

fn write_eps_color(eps: &mut String, rgb: [u8; 3], online: bool, stroke: bool) {
    let _ = stroke;
    if online {
        let _ = writeln!(
            eps,
            "{:.4} {:.4} {:.4} setrgbcolor",
            rgb[0] as f64 / 255.0,
            rgb[1] as f64 / 255.0,
            rgb[2] as f64 / 255.0
        );
    } else {
        let (c, m, y, k) = rgb_to_cmyk(rgb);
        let _ = writeln!(eps, "{:.4} {:.4} {:.4} {:.4} setcmykcolor", c, m, y, k);
    }
}

fn write_eps_path(eps: &mut String, cmds_mm: &[OutlineCmd], height_mm: f64, mm_to_pt: f64, close_unclosed: bool) {
    let _ = writeln!(eps, "newpath");
    let mut cur_x = 0.0;
    let mut cur_y = 0.0;
    let mut in_sub = false;
    for &cmd in cmds_mm {
        match cmd {
            OutlineCmd::Move(x, y) => {
                if close_unclosed && in_sub {
                    let _ = writeln!(eps, "closepath");
                }
                cur_x = x;
                cur_y = y;
                in_sub = true;
                let _ = writeln!(eps, "{:.4} {:.4} moveto", x * mm_to_pt, (height_mm - y) * mm_to_pt);
            }
            OutlineCmd::Line(x, y) => {
                cur_x = x;
                cur_y = y;
                let _ = writeln!(eps, "{:.4} {:.4} lineto", x * mm_to_pt, (height_mm - y) * mm_to_pt);
            }
            OutlineCmd::Quad(qx, qy, x, y) => {
                let c1x = cur_x + (2.0 / 3.0) * (qx - cur_x);
                let c1y = cur_y + (2.0 / 3.0) * (qy - cur_y);
                let c2x = x + (2.0 / 3.0) * (qx - x);
                let c2y = y + (2.0 / 3.0) * (qy - y);
                cur_x = x;
                cur_y = y;
                let _ = writeln!(
                    eps,
                    "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} curveto",
                    c1x * mm_to_pt,
                    (height_mm - c1y) * mm_to_pt,
                    c2x * mm_to_pt,
                    (height_mm - c2y) * mm_to_pt,
                    x * mm_to_pt,
                    (height_mm - y) * mm_to_pt
                );
            }
            OutlineCmd::Cubic(x1, y1, x2, y2, x, y) => {
                cur_x = x;
                cur_y = y;
                let _ = writeln!(
                    eps,
                    "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} curveto",
                    x1 * mm_to_pt,
                    (height_mm - y1) * mm_to_pt,
                    x2 * mm_to_pt,
                    (height_mm - y2) * mm_to_pt,
                    x * mm_to_pt,
                    (height_mm - y) * mm_to_pt
                );
            }
            OutlineCmd::Close => {
                let _ = writeln!(eps, "closepath");
                in_sub = false;
            }
        }
    }
    if close_unclosed && in_sub {
        let _ = writeln!(eps, "closepath");
    }
}

fn write_eps_raster_box(
    eps: &mut String,
    rgba: &[u8],
    rw: u32,
    rh: u32,
    x_pt: f64,
    y_bottom_pt: f64,
    w_pt: f64,
    h_pt: f64,
    online: bool,
) {
    if rw == 0 || rh == 0 || w_pt <= 0.0 || h_pt <= 0.0 {
        return;
    }
    let _ = writeln!(eps, "gsave");
    let _ = writeln!(eps, "{:.4} {:.4} translate {:.4} {:.4} scale", x_pt, y_bottom_pt, w_pt, h_pt);
    // Image rows are top-to-bottom (row 0 = top), so matrix maps [0,1]x[0,1] -> [0..rw] x [rh..0]
    if online {
        let _ = writeln!(
            eps,
            "{} {} 8 [{} 0 0 -{} 0 {}] currentfile /ASCIIHexDecode filter false 3 colorimage",
            rw, rh, rw, rh, rh
        );
        let mut col = 0usize;
        for px in rgba.chunks_exact(4) {
            let a = px[3] as f64 / 255.0;
            let r = (px[0] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let g = (px[1] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let b = (px[2] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let _ = write!(eps, "{:02X}{:02X}{:02X}", r, g, b);
            col += 6;
            if col >= 72 {
                eps.push('\n');
                col = 0;
            }
        }
    } else {
        let _ = writeln!(
            eps,
            "{} {} 8 [{} 0 0 -{} 0 {}] currentfile /ASCIIHexDecode filter false 4 colorimage",
            rw, rh, rw, rh, rh
        );
        let mut col = 0usize;
        for px in rgba.chunks_exact(4) {
            let a = px[3] as f64 / 255.0;
            let r = (px[0] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let g = (px[1] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let b = (px[2] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let (c, m, y, k) = rgb_to_cmyk([r, g, b]);
            let cb = (c * 255.0).round().clamp(0.0, 255.0) as u8;
            let mb = (m * 255.0).round().clamp(0.0, 255.0) as u8;
            let yb = (y * 255.0).round().clamp(0.0, 255.0) as u8;
            let kb = (k * 255.0).round().clamp(0.0, 255.0) as u8;
            let _ = write!(eps, "{:02X}{:02X}{:02X}{:02X}", cb, mb, yb, kb);
            col += 8;
            if col >= 72 {
                eps.push('\n');
                col = 0;
            }
        }
    }
    let _ = writeln!(eps, ">");
    let _ = writeln!(eps, "grestore");
}

fn bake_gradient_group_rgba(
    doc: &ParsedSvgDoc,
    shapes: &[SvgShape],
    vb_bbox: (f64, f64, f64, f64),
    res: u32,
) -> Vec<u8> {
    let mut buf = vec![255u8; (res * res * 4) as usize];
    let bw = (vb_bbox.2 - vb_bbox.0).max(1e-6);
    let bh = (vb_bbox.3 - vb_bbox.1).max(1e-6);
    for sh in shapes {
        if let Paint::Gradient(ref gid) = sh.fill {
            if let Some(grad) = doc.gradients.get(gid) {
                for py in 0..res {
                    let v_vb = vb_bbox.1 + ((py as f64 + 0.5) / res as f64) * bh;
                    for px in 0..res {
                        let u_vb = vb_bbox.0 + ((px as f64 + 0.5) / res as f64) * bw;
                        let (rgb, stop_op) = sample_gradient(grad, u_vb, v_vb, vb_bbox);
                        let a = (stop_op * sh.fill_opacity).clamp(0.0, 1.0);
                        blend_rgba_over(&mut buf, res, res, px, py, rgb, a);
                    }
                }
            }
        }
    }
    buf
}

/// Emits pure-vector PostScript commands (with gradient clip-image support) for an SVG logo into `eps`
pub fn render_svg_logo_eps(
    eps: &mut String,
    height_mm: f64,
    mm_to_pt: f64,
    online: bool,
    badge_box: (f64, f64, f64, f64, f64),
    logo_box: (f64, f64, f64, f64),
    doc: &ParsedSvgDoc,
) {
    let _ = writeln!(eps, "gsave");
    if !online {
        let _ = writeln!(eps, "false setoverprint");
    }

    // White rounded backing badge
    let badge_cmds = rounded_rect_cmds(badge_box.0, badge_box.1, badge_box.2, badge_box.3, badge_box.4, badge_box.4);
    write_eps_color(eps, [255, 255, 255], online, false);
    write_eps_path(eps, &badge_cmds, height_mm, mm_to_pt, true);
    let _ = writeln!(eps, "fill");

    let xf = viewbox_to_mm_transform(doc, logo_box.0, logo_box.1, logo_box.2, logo_box.3);
    let mm_scale = xf.avg_scale();

    let mut idx = 0;
    while idx < doc.shapes.len() {
        let shape = &doc.shapes[idx];
        // Group consecutive gradient layers sharing a bounding box (e.g., instagram.svg's 4 radial layers)
        if matches!(shape.fill, Paint::Gradient(_)) {
            let mut end_g = idx + 1;
            while end_g < doc.shapes.len() && matches!(doc.shapes[end_g].fill, Paint::Gradient(_)) {
                end_g += 1;
            }
            if let Some(vb_bbox) = cmds_bbox(&shape.cmds_vb) {
                let cmds_mm = transform_cmds(&shape.cmds_vb, xf);
                if let Some((x0_mm, y0_mm, x1_mm, y1_mm)) = cmds_bbox(&cmds_mm) {
                    let baked = bake_gradient_group_rgba(doc, &doc.shapes[idx..end_g], vb_bbox, 192);
                    let _ = writeln!(eps, "gsave");
                    write_eps_path(eps, &cmds_mm, height_mm, mm_to_pt, true);
                    if shape.fill_rule == FillRule::EvenOdd {
                        let _ = writeln!(eps, "eoclip");
                    } else {
                        let _ = writeln!(eps, "clip");
                    }
                    let x_pt = x0_mm * mm_to_pt;
                    let y_bottom_pt = (height_mm - y1_mm) * mm_to_pt;
                    let w_pt = (x1_mm - x0_mm) * mm_to_pt;
                    let h_pt = (y1_mm - y0_mm) * mm_to_pt;
                    write_eps_raster_box(eps, &baked, 192, 192, x_pt, y_bottom_pt, w_pt, h_pt, online);
                    let _ = writeln!(eps, "grestore");
                }
            }
            idx = end_g;
            continue;
        }

        let cmds_mm = transform_cmds(&shape.cmds_vb, xf);
        if let Paint::Solid(rgb) = shape.fill {
            if shape.fill_opacity > 0.0 {
                write_eps_color(eps, rgb, online, false);
                write_eps_path(eps, &cmds_mm, height_mm, mm_to_pt, true);
                if shape.fill_rule == FillRule::EvenOdd {
                    let _ = writeln!(eps, "eofill");
                } else {
                    let _ = writeln!(eps, "fill");
                }
            }
        }
        if let Paint::Solid(s_rgb) = shape.stroke {
            let sw_pt = shape.stroke_width_vb * mm_scale * mm_to_pt;
            if sw_pt > 0.0 && shape.stroke_opacity > 0.0 {
                write_eps_color(eps, s_rgb, online, true);
                let _ = writeln!(eps, "{:.4} setlinewidth 1 setlinecap 1 setlinejoin", sw_pt);
                write_eps_path(eps, &cmds_mm, height_mm, mm_to_pt, false);
                let _ = writeln!(eps, "stroke");
            }
        }
        idx += 1;
    }

    let _ = writeln!(eps, "grestore");
}

pub fn render_raster_logo_eps(
    eps: &mut String,
    height_mm: f64,
    mm_to_pt: f64,
    online: bool,
    badge_box: (f64, f64, f64, f64, f64),
    logo_box: (f64, f64, f64, f64),
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
) {
    if src_w == 0 || src_h == 0 {
        return;
    }
    let _ = writeln!(eps, "gsave");
    if !online {
        let _ = writeln!(eps, "false setoverprint");
    }
    let badge_cmds = rounded_rect_cmds(badge_box.0, badge_box.1, badge_box.2, badge_box.3, badge_box.4, badge_box.4);
    write_eps_color(eps, [255, 255, 255], online, false);
    write_eps_path(eps, &badge_cmds, height_mm, mm_to_pt, true);
    let _ = writeln!(eps, "fill");

    let scale = (logo_box.2 / src_w as f64).min(logo_box.3 / src_h as f64);
    let dw_mm = src_w as f64 * scale;
    let dh_mm = src_h as f64 * scale;
    let dx_mm = logo_box.0 + (logo_box.2 - dw_mm) * 0.5;
    let dy_mm = logo_box.1 + (logo_box.3 - dh_mm) * 0.5;

    write_eps_raster_box(
        eps,
        src_rgba,
        src_w,
        src_h,
        dx_mm * mm_to_pt,
        (height_mm - (dy_mm + dh_mm)) * mm_to_pt,
        dw_mm * mm_to_pt,
        dh_mm * mm_to_pt,
        online,
    );
    let _ = writeln!(eps, "grestore");
}

fn write_pdf_color(stream: &mut String, rgb: [u8; 3], online: bool, stroke: bool) {
    if online {
        let op = if stroke { "RG" } else { "rg" };
        let _ = writeln!(
            stream,
            "{:.4} {:.4} {:.4} {}",
            rgb[0] as f64 / 255.0,
            rgb[1] as f64 / 255.0,
            rgb[2] as f64 / 255.0,
            op
        );
    } else {
        let (c, m, y, k) = rgb_to_cmyk(rgb);
        let op = if stroke { "K" } else { "k" };
        let _ = writeln!(stream, "{:.4} {:.4} {:.4} {:.4} {}", c, m, y, k, op);
    }
}

fn write_pdf_path(stream: &mut String, cmds_mm: &[OutlineCmd], height_mm: f64, mm_to_pt: f64, close_unclosed: bool) {
    let mut cur_x = 0.0;
    let mut cur_y = 0.0;
    let mut in_sub = false;
    for &cmd in cmds_mm {
        match cmd {
            OutlineCmd::Move(x, y) => {
                if close_unclosed && in_sub {
                    let _ = writeln!(stream, "h");
                }
                cur_x = x;
                cur_y = y;
                in_sub = true;
                let _ = writeln!(stream, "{:.4} {:.4} m", x * mm_to_pt, (height_mm - y) * mm_to_pt);
            }
            OutlineCmd::Line(x, y) => {
                cur_x = x;
                cur_y = y;
                let _ = writeln!(stream, "{:.4} {:.4} l", x * mm_to_pt, (height_mm - y) * mm_to_pt);
            }
            OutlineCmd::Quad(qx, qy, x, y) => {
                let c1x = cur_x + (2.0 / 3.0) * (qx - cur_x);
                let c1y = cur_y + (2.0 / 3.0) * (qy - cur_y);
                let c2x = x + (2.0 / 3.0) * (qx - x);
                let c2y = y + (2.0 / 3.0) * (qy - y);
                cur_x = x;
                cur_y = y;
                let _ = writeln!(
                    stream,
                    "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} c",
                    c1x * mm_to_pt,
                    (height_mm - c1y) * mm_to_pt,
                    c2x * mm_to_pt,
                    (height_mm - c2y) * mm_to_pt,
                    x * mm_to_pt,
                    (height_mm - y) * mm_to_pt
                );
            }
            OutlineCmd::Cubic(x1, y1, x2, y2, x, y) => {
                cur_x = x;
                cur_y = y;
                let _ = writeln!(
                    stream,
                    "{:.4} {:.4} {:.4} {:.4} {:.4} {:.4} c",
                    x1 * mm_to_pt,
                    (height_mm - y1) * mm_to_pt,
                    x2 * mm_to_pt,
                    (height_mm - y2) * mm_to_pt,
                    x * mm_to_pt,
                    (height_mm - y) * mm_to_pt
                );
            }
            OutlineCmd::Close => {
                let _ = writeln!(stream, "h");
                in_sub = false;
            }
        }
    }
    if close_unclosed && in_sub {
        let _ = writeln!(stream, "h");
    }
}

fn write_pdf_inline_image(
    stream: &mut String,
    rgba: &[u8],
    rw: u32,
    rh: u32,
    x_pt: f64,
    y_bottom_pt: f64,
    w_pt: f64,
    h_pt: f64,
    online: bool,
) {
    if rw == 0 || rh == 0 || w_pt <= 0.0 || h_pt <= 0.0 {
        return;
    }
    let _ = writeln!(stream, "q");
    let _ = writeln!(stream, "{:.4} 0 0 {:.4} {:.4} {:.4} cm", w_pt, h_pt, x_pt, y_bottom_pt);
    if online {
        let _ = writeln!(stream, "BI /W {} /H {} /CS /RGB /BPC 8 /F /AHx ID", rw, rh);
        let mut col = 0usize;
        for px in rgba.chunks_exact(4) {
            let a = px[3] as f64 / 255.0;
            let r = (px[0] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let g = (px[1] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let b = (px[2] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let _ = write!(stream, "{:02X}{:02X}{:02X}", r, g, b);
            col += 6;
            if col >= 72 {
                stream.push('\n');
                col = 0;
            }
        }
    } else {
        let _ = writeln!(stream, "BI /W {} /H {} /CS /CMYK /BPC 8 /F /AHx ID", rw, rh);
        let mut col = 0usize;
        for px in rgba.chunks_exact(4) {
            let a = px[3] as f64 / 255.0;
            let r = (px[0] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let g = (px[1] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let b = (px[2] as f64 * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            let (c, m, y, k) = rgb_to_cmyk([r, g, b]);
            let cb = (c * 255.0).round().clamp(0.0, 255.0) as u8;
            let mb = (m * 255.0).round().clamp(0.0, 255.0) as u8;
            let yb = (y * 255.0).round().clamp(0.0, 255.0) as u8;
            let kb = (k * 255.0).round().clamp(0.0, 255.0) as u8;
            let _ = write!(stream, "{:02X}{:02X}{:02X}{:02X}", cb, mb, yb, kb);
            col += 8;
            if col >= 72 {
                stream.push('\n');
                col = 0;
            }
        }
    }
    let _ = writeln!(stream, ">\nEI");
    let _ = writeln!(stream, "Q");
}

/// Emits pure-vector PDF 1.4 commands (with gradient clip-image support) for an SVG logo into `stream`
pub fn render_svg_logo_pdf(
    stream: &mut String,
    height_mm: f64,
    mm_to_pt: f64,
    online: bool,
    reset_overprint: bool,
    badge_box: (f64, f64, f64, f64, f64),
    logo_box: (f64, f64, f64, f64),
    doc: &ParsedSvgDoc,
) {
    let _ = writeln!(stream, "q");
    if reset_overprint {
        let _ = writeln!(stream, "/GSko gs");
    }

    let badge_cmds = rounded_rect_cmds(badge_box.0, badge_box.1, badge_box.2, badge_box.3, badge_box.4, badge_box.4);
    write_pdf_color(stream, [255, 255, 255], online, false);
    write_pdf_path(stream, &badge_cmds, height_mm, mm_to_pt, true);
    let _ = writeln!(stream, "f");

    let xf = viewbox_to_mm_transform(doc, logo_box.0, logo_box.1, logo_box.2, logo_box.3);
    let mm_scale = xf.avg_scale();

    let mut idx = 0;
    while idx < doc.shapes.len() {
        let shape = &doc.shapes[idx];
        if matches!(shape.fill, Paint::Gradient(_)) {
            let mut end_g = idx + 1;
            while end_g < doc.shapes.len() && matches!(doc.shapes[end_g].fill, Paint::Gradient(_)) {
                end_g += 1;
            }
            if let Some(vb_bbox) = cmds_bbox(&shape.cmds_vb) {
                let cmds_mm = transform_cmds(&shape.cmds_vb, xf);
                if let Some((x0_mm, y0_mm, x1_mm, y1_mm)) = cmds_bbox(&cmds_mm) {
                    let baked = bake_gradient_group_rgba(doc, &doc.shapes[idx..end_g], vb_bbox, 160);
                    let _ = writeln!(stream, "q");
                    write_pdf_path(stream, &cmds_mm, height_mm, mm_to_pt, true);
                    if shape.fill_rule == FillRule::EvenOdd {
                        let _ = writeln!(stream, "W* n");
                    } else {
                        let _ = writeln!(stream, "W n");
                    }
                    let x_pt = x0_mm * mm_to_pt;
                    let y_bottom_pt = (height_mm - y1_mm) * mm_to_pt;
                    let w_pt = (x1_mm - x0_mm) * mm_to_pt;
                    let h_pt = (y1_mm - y0_mm) * mm_to_pt;
                    write_pdf_inline_image(stream, &baked, 160, 160, x_pt, y_bottom_pt, w_pt, h_pt, online);
                    let _ = writeln!(stream, "Q");
                }
            }
            idx = end_g;
            continue;
        }

        let cmds_mm = transform_cmds(&shape.cmds_vb, xf);
        if let Paint::Solid(rgb) = shape.fill {
            if shape.fill_opacity > 0.0 {
                write_pdf_color(stream, rgb, online, false);
                write_pdf_path(stream, &cmds_mm, height_mm, mm_to_pt, true);
                if shape.fill_rule == FillRule::EvenOdd {
                    let _ = writeln!(stream, "f*");
                } else {
                    let _ = writeln!(stream, "f");
                }
            }
        }
        if let Paint::Solid(s_rgb) = shape.stroke {
            let sw_pt = shape.stroke_width_vb * mm_scale * mm_to_pt;
            if sw_pt > 0.0 && shape.stroke_opacity > 0.0 {
                write_pdf_color(stream, s_rgb, online, true);
                let _ = writeln!(stream, "{:.4} w 1 J 1 j", sw_pt);
                write_pdf_path(stream, &cmds_mm, height_mm, mm_to_pt, false);
                let _ = writeln!(stream, "S");
            }
        }
        idx += 1;
    }

    let _ = writeln!(stream, "Q");
}

pub fn render_raster_logo_pdf(
    stream: &mut String,
    height_mm: f64,
    mm_to_pt: f64,
    online: bool,
    reset_overprint: bool,
    badge_box: (f64, f64, f64, f64, f64),
    logo_box: (f64, f64, f64, f64),
    src_rgba: &[u8],
    src_w: u32,
    src_h: u32,
) {
    if src_w == 0 || src_h == 0 {
        return;
    }
    let _ = writeln!(stream, "q");
    if reset_overprint {
        let _ = writeln!(stream, "/GSko gs");
    }
    let badge_cmds = rounded_rect_cmds(badge_box.0, badge_box.1, badge_box.2, badge_box.3, badge_box.4, badge_box.4);
    write_pdf_color(stream, [255, 255, 255], online, false);
    write_pdf_path(stream, &badge_cmds, height_mm, mm_to_pt, true);
    let _ = writeln!(stream, "f");

    let scale = (logo_box.2 / src_w as f64).min(logo_box.3 / src_h as f64);
    let dw_mm = src_w as f64 * scale;
    let dh_mm = src_h as f64 * scale;
    let dx_mm = logo_box.0 + (logo_box.2 - dw_mm) * 0.5;
    let dy_mm = logo_box.1 + (logo_box.3 - dh_mm) * 0.5;

    write_pdf_inline_image(
        stream,
        src_rgba,
        src_w,
        src_h,
        dx_mm * mm_to_pt,
        (height_mm - (dy_mm + dh_mm)) * mm_to_pt,
        dw_mm * mm_to_pt,
        dh_mm * mm_to_pt,
        online,
    );
    let _ = writeln!(stream, "Q");
}
