use windows::core::{w, Result};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED,
    D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP,
    D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_CAP_STYLE_ROUND, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_QUADRATIC_BEZIER_SEGMENT,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

#[derive(Debug, Clone, Copy)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub fn to_d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_top: Rgba,
    pub bg_bottom: Rgba,
    pub rim_top: Rgba,
    pub border: Rgba,
    pub shadow: Rgba,
    pub eye: Rgba,
    pub mouth: Rgba,
    pub cheek: Rgba,
    pub text: Rgba,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            bg_top: Rgba::new(0.11, 0.19, 0.29, 0.92),
            bg_bottom: Rgba::new(0.06, 0.11, 0.18, 0.95),
            rim_top: Rgba::new(0.82, 0.92, 1.0, 0.28),
            border: Rgba::new(0.56, 0.80, 1.0, 0.26),
            shadow: Rgba::new(0.0, 0.02, 0.06, 0.36),
            eye: Rgba::new(0.46, 0.86, 1.0, 1.0),
            mouth: Rgba::new(0.76, 0.92, 1.0, 0.92),
            cheek: Rgba::new(1.0, 0.56, 0.68, 0.56),
            text: Rgba::new(0.94, 0.97, 1.0, 0.96),
        }
    }

    /// Crisp icy blue-white glass matching Tauri v4 "冰透蓝白"
    pub fn light() -> Self {
        Self {
            bg_top: Rgba::new(0.955, 0.980, 1.0, 0.96),
            bg_bottom: Rgba::new(0.905, 0.955, 1.0, 0.96),
            rim_top: Rgba::new(1.0, 1.0, 1.0, 0.94),
            border: Rgba::new(0.28, 0.57, 0.92, 0.34),
            shadow: Rgba::new(0.10, 0.25, 0.47, 0.16),
            eye: Rgba::new(0.169, 0.490, 0.914, 1.0), // #2b7de9
            mouth: Rgba::new(0.075, 0.176, 0.306, 0.92), // #132d4e
            cheek: Rgba::new(1.0, 0.52, 0.66, 0.46),
            text: Rgba::new(0.075, 0.176, 0.306, 0.96),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetMood {
    Idle,
    Happy,
    Love,
    Thinking,
}

#[derive(Debug, Clone)]
pub struct PanelNoteRow {
    pub title: String,
    pub preview: String,
    pub tag: Option<String>,
    pub pinned: bool,
    pub is_copied: bool,
}

pub struct RenderFrameState<'a> {
    pub capsule_w: f32,
    pub capsule_h: f32,
    pub capsule_top: f32,
    pub blink: f32,
    pub hover: f32,
    pub proximity: f32,
    pub cursor_lx: f32,
    pub cursor_ly: f32,
    pub eye_dx: f32,
    pub eye_dy: f32,
    pub mood: PetMood,
    pub palette: Palette,
    pub message: Option<&'a str>,
    pub text_opacity: f32,
    pub fullscreen_strip: bool,
    pub panel_opacity: f32,
    pub panel_notes: &'a [PanelNoteRow],
    pub total_notes: usize,
    pub pinned_count: usize,
    pub hovered_row: Option<usize>,
}

pub struct IslandRenderer {
    factory: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    text_format: IDWriteTextFormat,
    title_format: IDWriteTextFormat,
    small_format: IDWriteTextFormat,
    center_small: IDWriteTextFormat,
    right_small: IDWriteTextFormat,
    mem_dc: HDC,
    dib: HBITMAP,
    old_obj: HGDIOBJ,
    phys_w: i32,
    phys_h: i32,
    dpi: f32,
}

impl IslandRenderer {
    pub fn new(phys_w: i32, phys_h: i32, dpi: f32) -> Result<Self> {
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };

        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi,
            dpiY: dpi,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };

        let target = unsafe { factory.CreateDCRenderTarget(&props)? };
        unsafe {
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }

        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let make_fmt = |size: f32, weight, align| -> Result<IDWriteTextFormat> {
            unsafe {
                let fmt = dwrite.CreateTextFormat(
                    w!("Microsoft YaHei UI"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("zh-CN"),
                )?;
                let _ = fmt.SetTextAlignment(align);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                Ok(fmt)
            }
        };
        let text_format = make_fmt(13.0, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let title_format = make_fmt(
            12.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_TEXT_ALIGNMENT_LEADING,
        )?;
        let small_format = make_fmt(11.0, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_LEADING)?;
        let center_small = make_fmt(11.0, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_CENTER)?;
        let right_small = make_fmt(11.0, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_TEXT_ALIGNMENT_TRAILING)?;

        let (mem_dc, dib, old_obj) = create_dib_surface(phys_w, phys_h)?;

        Ok(Self {
            factory,
            target,
            text_format,
            title_format,
            small_format,
            center_small,
            right_small,
            mem_dc,
            dib,
            old_obj,
            phys_w,
            phys_h,
            dpi,
        })
    }

    pub fn render_and_present(
        &mut self,
        hwnd: HWND,
        win_x: i32,
        win_y: i32,
        state: &RenderFrameState<'_>,
    ) -> Result<()> {
        let scale = self.dpi / 96.0;
        let logical_w = self.phys_w as f32 / scale;

        let bind_rect = RECT {
            left: 0,
            top: 0,
            right: self.phys_w,
            bottom: self.phys_h,
        };

        unsafe {
            self.target.BindDC(self.mem_dc, &bind_rect)?;
            self.target.BeginDraw();
            self.target.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let cx = logical_w * 0.5;
            if state.fullscreen_strip {
                let sw = 116.0_f32;
                let sh = 6.0_f32;
                let sl = cx - sw * 0.5;
                let st = 2.0_f32;
                let sr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: sl,
                        top: st,
                        right: sl + sw,
                        bottom: st + sh,
                    },
                    radiusX: 3.0,
                    radiusY: 3.0,
                };
                let strip_stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: Rgba::new(0.38, 0.72, 1.0, 0.72).to_d2d(),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: Rgba::new(
                            state.palette.eye.r,
                            state.palette.eye.g,
                            state.palette.eye.b,
                            0.88,
                        )
                        .to_d2d(),
                    },
                ];
                let coll = self.target.CreateGradientStopCollection(
                    &strip_stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?;
                let brush = self.target.CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: D2D_POINT_2F { x: sl, y: st },
                        endPoint: D2D_POINT_2F {
                            x: sl + sw,
                            y: st,
                        },
                    },
                    None,
                    &coll,
                )?;
                self.target.FillRoundedRectangle(&sr, &brush);
                self.target.EndDraw(None, None)?;
                self.present(hwnd, win_x, win_y)?;
                return Ok(());
            }

            let left = cx - state.capsule_w * 0.5;
            let top = state.capsule_top;
            let right = left + state.capsule_w;
            let bottom = top + state.capsule_h;
            let radius = (state.capsule_h * 0.5).min(22.0);
            let glow_t = state.proximity.max(state.hover).clamp(0.0, 1.0);

            // 1. Lightweight feathered drop shadow (2 crisp layers = ~5x faster CPU rasterization!)
            let shadow_layers: &[(f32, f32, f32)] = if state.capsule_h > 60.0 {
                &[(2.5, 4.0, 0.32), (6.5, 8.5, 0.14)]
            } else {
                &[(1.6, 2.2, 0.34), (4.2, 5.2, 0.18), (7.2, 8.8, 0.08)]
            };
            for &(spread, y_off, alpha_mul) in shadow_layers {
                let sh_brush = self.target.CreateSolidColorBrush(
                    &Rgba::new(
                        state.palette.shadow.r,
                        state.palette.shadow.g,
                        state.palette.shadow.b,
                        state.palette.shadow.a * alpha_mul,
                    )
                    .to_d2d(),
                    None,
                )?;
                self.target.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: left - spread * 0.45,
                            top: top + y_off * 0.5 - spread * 0.2,
                            right: right + spread * 0.45,
                            bottom: bottom + y_off,
                        },
                        radiusX: radius + spread * 0.45,
                        radiusY: radius + spread * 0.45,
                    },
                    &sh_brush,
                );
            }

            // 2. Frosted glass linear gradient body (solid enough when expanded so desktop text won't bleed through)
            let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
            let focus_top = Rgba::new(0.965, 0.988, 1.0, 0.985);
            let focus_bot = Rgba::new(0.915, 0.960, 1.0, 0.975);
            let lift = if state.panel_opacity > 0.08 {
                0.78
            } else {
                glow_t * 0.35
            };
            let cur_top = Rgba::new(
                lerp(state.palette.bg_top.r, focus_top.r, lift),
                lerp(state.palette.bg_top.g, focus_top.g, lift),
                lerp(state.palette.bg_top.b, focus_top.b, lift),
                lerp(state.palette.bg_top.a, focus_top.a, lift),
            );
            let cur_bot = Rgba::new(
                lerp(state.palette.bg_bottom.r, focus_bot.r, lift),
                lerp(state.palette.bg_bottom.g, focus_bot.g, lift),
                lerp(state.palette.bg_bottom.b, focus_bot.b, lift),
                lerp(state.palette.bg_bottom.a, focus_bot.a, lift),
            );
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: cur_top.to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: cur_bot.to_d2d(),
                },
            ];
            let stop_coll = self.target.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let bg_brush = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x: cx, y: top },
                    endPoint: D2D_POINT_2F { x: cx, y: bottom },
                },
                None,
                &stop_coll,
            )?;
            let capsule_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left,
                    top,
                    right,
                    bottom,
                },
                radiusX: radius,
                radiusY: radius,
            };
            self.target.FillRoundedRectangle(&capsule_rr, &bg_brush);

            // 2b. Flashlight-style frosted glass sheen following exact cursor position (collapsed only)
            if state.panel_opacity < 0.05 && glow_t > 0.01 {
                let sheen_stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: Rgba::new(0.32, 0.68, 1.0, 0.24 * glow_t).to_d2d(),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.5,
                        color: Rgba::new(0.45, 0.76, 1.0, 0.09 * glow_t).to_d2d(),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: Rgba::new(0.45, 0.76, 1.0, 0.0).to_d2d(),
                    },
                ];
                let sheen_coll = self.target.CreateGradientStopCollection(
                    &sheen_stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?;
                let sheen_brush = self.target.CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: D2D_POINT_2F {
                            x: state.cursor_lx,
                            y: state.cursor_ly,
                        },
                        gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                        radiusX: 84.0,
                        radiusY: 70.0,
                    },
                    None,
                    &sheen_coll,
                )?;
                self.target.FillRoundedRectangle(&capsule_rr, &sheen_brush);
            }

            // 3. Inner specular rim
            let rim_brush = self
                .target
                .CreateSolidColorBrush(&state.palette.rim_top.to_d2d(), None)?;
            self.target.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: left + 1.0,
                        top: top + 1.0,
                        right: right - 1.0,
                        bottom: bottom - 1.0,
                    },
                    radiusX: (radius - 1.0).max(1.0),
                    radiusY: (radius - 1.0).max(1.0),
                },
                &rim_brush,
                0.9,
                None,
            );

            // 4. Outer subtle glass stroke
            let border_brush = self
                .target
                .CreateSolidColorBrush(&state.palette.border.to_d2d(), None)?;
            self.target
                .DrawRoundedRectangle(&capsule_rr, &border_brush, 1.0, None);

            // 4b. Localized flashlight rim highlight (collapsed only)
            if state.panel_opacity < 0.05 && glow_t > 0.01 {
                let rim_stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: Rgba::new(0.24, 0.62, 1.0, 0.92 * glow_t).to_d2d(),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.45,
                        color: Rgba::new(0.38, 0.74, 1.0, 0.48 * glow_t).to_d2d(),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: Rgba::new(0.38, 0.74, 1.0, 0.0).to_d2d(),
                    },
                ];
                let rim_coll = self.target.CreateGradientStopCollection(
                    &rim_stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?;
                let edge_glow_brush = self.target.CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: D2D_POINT_2F {
                            x: state.cursor_lx,
                            y: state.cursor_ly,
                        },
                        gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                        radiusX: 88.0,
                        radiusY: 74.0,
                    },
                    None,
                    &rim_coll,
                )?;
                self.target
                    .DrawRoundedRectangle(&capsule_rr, &edge_glow_brush, 1.65, None);
            }

            // 5. Compact Expanded Panel matching Tauri NotesCompactView (548 x 296)
            if state.panel_opacity > 0.22 {
                let pa = state.panel_opacity.clamp(0.0, 1.0);
                let header_h = 44.0_f32;
                let text_brush = self.target.CreateSolidColorBrush(
                    &Rgba::new(
                        state.palette.text.r,
                        state.palette.text.g,
                        state.palette.text.b,
                        state.palette.text.a * pa,
                    )
                    .to_d2d(),
                    None,
                )?;
                let dim_brush = self.target.CreateSolidColorBrush(
                    &Rgba::new(
                        state.palette.text.r,
                        state.palette.text.g,
                        state.palette.text.b,
                        0.62 * pa,
                    )
                    .to_d2d(),
                    None,
                )?;
                let accent_brush = self.target.CreateSolidColorBrush(
                    &Rgba::new(
                        state.palette.eye.r,
                        state.palette.eye.g,
                        state.palette.eye.b,
                        0.98 * pa,
                    )
                    .to_d2d(),
                    None,
                )?;
                let white_brush = self
                    .target
                    .CreateSolidColorBrush(&Rgba::new(1.0, 1.0, 1.0, pa).to_d2d(), None)?;
                let soft_accent = self.target.CreateSolidColorBrush(
                    &Rgba::new(
                        state.palette.eye.r,
                        state.palette.eye.g,
                        state.palette.eye.b,
                        0.13 * pa,
                    )
                    .to_d2d(),
                    None,
                )?;
                let card_border = self.target.CreateSolidColorBrush(
                    &Rgba::new(
                        state.palette.border.r,
                        state.palette.border.g,
                        state.palette.border.b,
                        0.32 * pa,
                    )
                    .to_d2d(),
                    None,
                )?;

                // Mini YoomiPet eyes in header left
                for side in [-1.0_f32, 1.0_f32] {
                    self.target.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: left + 26.0 + side * 5.2 - 2.3,
                                top: top + header_h * 0.5 - 4.0,
                                right: left + 26.0 + side * 5.2 + 2.3,
                                bottom: top + header_h * 0.5 + 3.0,
                            },
                            radiusX: 2.0,
                            radiusY: 2.0,
                        },
                        &accent_brush,
                    );
                }

                // Active pill tab: "随手记"
                let tab_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: left + 46.0,
                        top: top + 10.0,
                        right: left + 106.0,
                        bottom: top + 34.0,
                    },
                    radiusX: 12.0,
                    radiusY: 12.0,
                };
                self.target.FillRoundedRectangle(&tab_rr, &soft_accent);
                let tw_tab: Vec<u16> = "随手记".encode_utf16().collect();
                self.target.DrawText(
                    &tw_tab,
                    &self.center_small,
                    &tab_rr.rect,
                    &accent_brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    Default::default(),
                );

                // Top-right "打开目录" pill
                let dir_rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: right - 110.0,
                        top: top + 11.0,
                        right: right - 44.0,
                        bottom: top + 33.0,
                    },
                    radiusX: 11.0,
                    radiusY: 11.0,
                };
                self.target.FillRoundedRectangle(&dir_rr, &soft_accent);
                let dw: Vec<u16> = "打开目录".encode_utf16().collect();
                self.target.DrawText(
                    &dw,
                    &self.center_small,
                    &dir_rr.rect,
                    &accent_brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    Default::default(),
                );

                // Close "×" button
                let xw: Vec<u16> = "×".encode_utf16().collect();
                self.target.DrawText(
                    &xw,
                    &self.text_format,
                    &D2D_RECT_F {
                        left: right - 32.0,
                        top: top + 9.0,
                        right: right - 12.0,
                        bottom: top + header_h - 8.0,
                    },
                    &dim_brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    Default::default(),
                );

                // Subtle header divider
                self.target.DrawLine(
                    D2D_POINT_2F {
                        x: left + 16.0,
                        y: top + header_h,
                    },
                    D2D_POINT_2F {
                        x: right - 16.0,
                        y: top + header_h,
                    },
                    &card_border,
                    0.8,
                    None,
                );

                // Meta bar: "置顶 X · 共 Y 条"   <--->   "进入工作台 →"
                let meta_y = top + header_h + 6.0;
                let meta_label = if state.pinned_count > 0 {
                    format!("置顶 {} · 共 {} 条", state.pinned_count, state.total_notes)
                } else {
                    format!("最近便签 · {} 条", state.total_notes)
                };
                let mw: Vec<u16> = meta_label.encode_utf16().collect();
                self.target.DrawText(
                    &mw,
                    &self.small_format,
                    &D2D_RECT_F {
                        left: left + 18.0,
                        top: meta_y,
                        right: cx,
                        bottom: meta_y + 22.0,
                    },
                    &dim_brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    Default::default(),
                );

                let wb_w: Vec<u16> = "进入工作台 →".encode_utf16().collect();
                self.target.DrawText(
                    &wb_w,
                    &self.right_small,
                    &D2D_RECT_F {
                        left: right - 128.0,
                        top: meta_y,
                        right: right - 18.0,
                        bottom: meta_y + 22.0,
                    },
                    &accent_brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    Default::default(),
                );

                // Note cards (up to 4 pinned/recent cards, matching Tauri yn-compact-card)
                let list_top = meta_y + 28.0;
                if state.panel_notes.is_empty() {
                    let ew: Vec<u16> = "还没有灵感记录，可通过工作台或 yoomi-cli notes add 添加"
                        .encode_utf16()
                        .collect();
                    self.target.DrawText(
                        &ew,
                        &self.small_format,
                        &D2D_RECT_F {
                            left: left + 20.0,
                            top: list_top + 18.0,
                            right: right - 20.0,
                            bottom: list_top + 48.0,
                        },
                        &dim_brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        Default::default(),
                    );
                } else {
                    let card_h = 46.0_f32;
                    let card_gap = 6.0_f32;
                    for (idx, row) in state.panel_notes.iter().take(4).enumerate() {
                        let ry = list_top + idx as f32 * (card_h + card_gap);
                        let is_hov = state.hovered_row == Some(idx);
                        let card_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: left + 16.0,
                                top: ry,
                                right: right - 16.0,
                                bottom: ry + card_h,
                            },
                            radiusX: 11.0,
                            radiusY: 11.0,
                        };
                        let bg_alpha = if is_hov {
                            0.13
                        } else if row.pinned {
                            0.08
                        } else {
                            0.045
                        };
                        let card_bg = self.target.CreateSolidColorBrush(
                            &Rgba::new(
                                state.palette.eye.r,
                                state.palette.eye.g,
                                state.palette.eye.b,
                                bg_alpha * pa,
                            )
                            .to_d2d(),
                            None,
                        )?;
                        self.target.FillRoundedRectangle(&card_rr, &card_bg);
                        self.target
                            .DrawRoundedRectangle(&card_rr, &card_border, 0.85, None);

                        let title_prefix = if row.pinned { "📌 " } else { "" };
                        let title_str = format!("{title_prefix}{}", row.title);
                        let tw: Vec<u16> = title_str.encode_utf16().collect();
                        self.target.DrawText(
                            &tw,
                            &self.title_format,
                            &D2D_RECT_F {
                                left: left + 28.0,
                                top: ry + 4.0,
                                right: right - 118.0,
                                bottom: ry + 24.0,
                            },
                            &text_brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            Default::default(),
                        );

                        let preview_str = match &row.tag {
                            Some(tag) => format!("{}   #{tag}", row.preview),
                            None => row.preview.clone(),
                        };
                        let pw: Vec<u16> = preview_str.encode_utf16().collect();
                        self.target.DrawText(
                            &pw,
                            &self.small_format,
                            &D2D_RECT_F {
                                left: left + 28.0,
                                top: ry + 23.0,
                                right: right - 118.0,
                                bottom: ry + 42.0,
                            },
                            &dim_brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            Default::default(),
                        );

                        // Right action pill: "复制" (turns solid accent blue "已复制" on click!)
                        let copy_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: right - 104.0,
                                top: ry + 12.0,
                                right: right - 54.0,
                                bottom: ry + 34.0,
                            },
                            radiusX: 11.0,
                            radiusY: 11.0,
                        };
                        if row.is_copied {
                            self.target.FillRoundedRectangle(&copy_rr, &accent_brush);
                        } else {
                            self.target.FillRoundedRectangle(&copy_rr, &soft_accent);
                            self.target
                                .DrawRoundedRectangle(&copy_rr, &card_border, 0.8, None);
                        }
                        let cw: Vec<u16> = if row.is_copied { "已复制" } else { "复制" }
                            .encode_utf16()
                            .collect();
                        self.target.DrawText(
                            &cw,
                            &self.center_small,
                            &copy_rr.rect,
                            if row.is_copied {
                                &white_brush
                            } else {
                                &accent_brush
                            },
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            Default::default(),
                        );

                        // Pin toggle pill
                        let pin_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: right - 48.0,
                                top: ry + 12.0,
                                right: right - 24.0,
                                bottom: ry + 34.0,
                            },
                            radiusX: 11.0,
                            radiusY: 11.0,
                        };
                        self.target.FillRoundedRectangle(
                            &pin_rr,
                            if row.pinned { &soft_accent } else { &card_bg },
                        );
                        let pin_w: Vec<u16> = "置".encode_utf16().collect();
                        self.target.DrawText(
                            &pin_w,
                            &self.center_small,
                            &pin_rr.rect,
                            if row.pinned {
                                &accent_brush
                            } else {
                                &dim_brush
                            },
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            Default::default(),
                        );
                    }
                }
            }

            // 5b. YoomiPet (idle/hover/notification capsule face)
            let pet_fade = (1.0 - state.panel_opacity * 1.8).clamp(0.0, 1.0);
            if pet_fade > 0.02 {
                let has_msg = state.message.is_some() && state.text_opacity > 0.02;
                let pet_cx = if has_msg {
                    cx + (left + 44.0 - cx) * state.text_opacity
                } else {
                    cx
                };
                let pet_cy = top + state.capsule_h * 0.5;
                let gaze_x = state.eye_dx * 4.5;
                let gaze_y = state.eye_dy * 2.4;

                let love_t = if state.mood == PetMood::Love {
                    1.0_f32
                } else {
                    state.hover.clamp(0.0, 1.0)
                };
                let eye_alpha = (1.0 - love_t * 1.35).clamp(0.0, 1.0) * pet_fade;
                let heart_alpha = ((love_t - 0.18) / 0.65).clamp(0.0, 1.0) * pet_fade;

                if eye_alpha > 0.02 {
                    let eye_brush = self.target.CreateSolidColorBrush(
                        &Rgba::new(
                            state.palette.eye.r,
                            state.palette.eye.g,
                            state.palette.eye.b,
                            state.palette.eye.a * eye_alpha,
                        )
                        .to_d2d(),
                        None,
                    )?;
                    let eye_spacing = if has_msg { 8.4 } else { 11.2 };
                    let eye_w: f32 = if has_msg { 7.6 } else { 10.6 };
                    let open_eye_h: f32 = if has_msg { 10.8 } else { 15.2 };
                    let cur_eye_h: f32 = (open_eye_h * (1.0 - state.blink * 0.88)).max(2.0);
                    let eye_r: f32 = (eye_w * 0.44).min(cur_eye_h * 0.48);
                    let eye_cy = pet_cy - 1.8 + gaze_y;

                    for side in [-1.0_f32, 1.0_f32] {
                        let ex = pet_cx + side * eye_spacing + gaze_x;
                        let er = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: ex - eye_w * 0.5,
                                top: eye_cy - cur_eye_h * 0.5,
                                right: ex + eye_w * 0.5,
                                bottom: eye_cy + cur_eye_h * 0.5,
                            },
                            radiusX: eye_r,
                            radiusY: eye_r,
                        };
                        self.target.FillRoundedRectangle(&er, &eye_brush);
                    }
                }

                if heart_alpha > 0.02 {
                    let hs =
                        (if has_msg { 0.72_f32 } else { 1.0_f32 }) * (0.72 + 0.28 * heart_alpha);
                    let hx = pet_cx + gaze_x * 0.45;
                    let hy = pet_cy - 1.6 + gaze_y * 0.45;
                    let heart_brush = self.target.CreateSolidColorBrush(
                        &Rgba::new(0.957, 0.447, 0.600, 0.96 * heart_alpha).to_d2d(),
                        None,
                    )?;
                    let hgeom = self.factory.CreatePathGeometry()?;
                    let hsink = hgeom.Open()?;
                    hsink.BeginFigure(
                        D2D_POINT_2F {
                            x: hx,
                            y: hy + 7.2 * hs,
                        },
                        D2D1_FIGURE_BEGIN_FILLED,
                    );
                    hsink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: D2D_POINT_2F {
                            x: hx - 3.6 * hs,
                            y: hy + 3.8 * hs,
                        },
                        point2: D2D_POINT_2F {
                            x: hx - 8.8 * hs,
                            y: hy + 0.2 * hs,
                        },
                        point3: D2D_POINT_2F {
                            x: hx - 8.4 * hs,
                            y: hy - 3.8 * hs,
                        },
                    });
                    hsink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: D2D_POINT_2F {
                            x: hx - 8.0 * hs,
                            y: hy - 7.8 * hs,
                        },
                        point2: D2D_POINT_2F {
                            x: hx - 2.6 * hs,
                            y: hy - 8.6 * hs,
                        },
                        point3: D2D_POINT_2F {
                            x: hx,
                            y: hy - 4.8 * hs,
                        },
                    });
                    hsink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: D2D_POINT_2F {
                            x: hx + 2.6 * hs,
                            y: hy - 8.6 * hs,
                        },
                        point2: D2D_POINT_2F {
                            x: hx + 8.0 * hs,
                            y: hy - 7.8 * hs,
                        },
                        point3: D2D_POINT_2F {
                            x: hx + 8.4 * hs,
                            y: hy - 3.8 * hs,
                        },
                    });
                    hsink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: D2D_POINT_2F {
                            x: hx + 8.8 * hs,
                            y: hy + 0.2 * hs,
                        },
                        point2: D2D_POINT_2F {
                            x: hx + 3.6 * hs,
                            y: hy + 3.8 * hs,
                        },
                        point3: D2D_POINT_2F {
                            x: hx,
                            y: hy + 7.2 * hs,
                        },
                    });
                    hsink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    hsink.Close()?;
                    self.target.FillGeometry(&hgeom, &heart_brush, None);
                }

                let blush_alpha = match state.mood {
                    PetMood::Love => 0.88 * pet_fade,
                    _ => state.hover * 0.85 * pet_fade,
                };
                if blush_alpha > 0.04 {
                    let cheek = self.target.CreateSolidColorBrush(
                        &Rgba::new(
                            state.palette.cheek.r,
                            state.palette.cheek.g,
                            state.palette.cheek.b,
                            state.palette.cheek.a * blush_alpha,
                        )
                        .to_d2d(),
                        None,
                    )?;
                    let cx_off = if has_msg { 14.5 } else { 20.5 };
                    for side in [-1.0_f32, 1.0_f32] {
                        self.target.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F {
                                    x: pet_cx + side * cx_off + gaze_x * 0.5,
                                    y: pet_cy + 5.2 + gaze_y * 0.4,
                                },
                                radiusX: if has_msg { 3.0 } else { 4.0 },
                                radiusY: if has_msg { 1.7 } else { 2.2 },
                            },
                            &cheek,
                        );
                    }
                }

                let mouth_brush = self.target.CreateSolidColorBrush(
                    &Rgba::new(
                        state.palette.mouth.r,
                        state.palette.mouth.g,
                        state.palette.mouth.b,
                        state.palette.mouth.a * pet_fade,
                    )
                    .to_d2d(),
                    None,
                )?;
                let round_style = self.factory.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        ..Default::default()
                    },
                    None,
                )?;
                let mx = pet_cx + gaze_x * 0.55;
                let my = pet_cy + (if has_msg { 7.0 } else { 9.2 }) + gaze_y * 0.4;
                let smile_half_w = if has_msg { 2.4 } else { 3.1 };
                let smile_depth = match state.mood {
                    PetMood::Love => 3.5,
                    PetMood::Happy => 3.1,
                    _ => 2.1 + state.hover * 1.1,
                };
                let geom = self.factory.CreatePathGeometry()?;
                let sink = geom.Open()?;
                sink.BeginFigure(
                    D2D_POINT_2F {
                        x: mx - smile_half_w,
                        y: my,
                    },
                    D2D1_FIGURE_BEGIN_HOLLOW,
                );
                sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                    point1: D2D_POINT_2F {
                        x: mx,
                        y: my + smile_depth,
                    },
                    point2: D2D_POINT_2F {
                        x: mx + smile_half_w,
                        y: my,
                    },
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                self.target.DrawGeometry(
                    &geom,
                    &mouth_brush,
                    if has_msg { 1.4 } else { 1.65 },
                    &round_style,
                );

                if let Some(msg) = state.message {
                    if state.text_opacity > 0.02 {
                        let wide: Vec<u16> = msg.encode_utf16().collect();
                        let text_brush = self.target.CreateSolidColorBrush(
                            &Rgba::new(
                                state.palette.text.r,
                                state.palette.text.g,
                                state.palette.text.b,
                                state.palette.text.a * state.text_opacity,
                            )
                            .to_d2d(),
                            None,
                        )?;
                        let text_rect = D2D_RECT_F {
                            left: left + 70.0,
                            top: top + 1.0,
                            right: (right - 16.0).max(left + 76.0),
                            bottom: bottom - 1.0,
                        };
                        self.target.DrawText(
                            &wide,
                            &self.text_format,
                            &text_rect,
                            &text_brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            Default::default(),
                        );
                    }
                }
            }

            self.target.EndDraw(None, None)?;
        }

        self.present(hwnd, win_x, win_y)
    }

    fn present(&self, hwnd: HWND, win_x: i32, win_y: i32) -> Result<()> {
        let dst_pt = POINT { x: win_x, y: win_y };
        let size = SIZE {
            cx: self.phys_w,
            cy: self.phys_h,
        };
        let src_pt = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&dst_pt),
                Some(&size),
                self.mem_dc,
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }
}

impl Drop for IslandRenderer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(self.dib);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

fn create_dib_surface(phys_w: i32, phys_h: i32) -> Result<(HDC, HBITMAP, HGDIOBJ)> {
    unsafe {
        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(screen_dc);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: phys_w,
                biHeight: -phys_h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [Default::default()],
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let old_obj = SelectObject(mem_dc, dib);
        ReleaseDC(None, screen_dc);
        Ok((mem_dc, dib, old_obj))
    }
}
