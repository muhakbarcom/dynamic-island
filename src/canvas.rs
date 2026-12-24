//! A transparent window's picture, drawn with Direct2D in software so no GPU driver is loaded.
use crate::island::Icon;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM, Gdi::*},
        UI::WindowsAndMessaging::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

impl Rect {
    pub fn has(&self, (x, y): (f32, f32)) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
    fn d2d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h } }
}

pub struct Canvas {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    write: IDWriteFactory,
    dc: HDC,
    bitmap: HBITMAP,
    size: SIZE,
    /// Multiplies the opacity of everything drawn.
    pub alpha: f32,
}

impl Canvas {
    pub fn new() -> Result<Canvas> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); // ClearType needs an opaque background
            Ok(Canvas {
                brush: target.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?,
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                target, dc: CreateCompatibleDC(None), bitmap: HBITMAP::default(), size: SIZE::default(), alpha: 1.0,
            })
        }
    }

    /// Text that does not fit its box ends in an ellipsis.
    pub fn font(&self, size: f32, bold: bool) -> Result<IDWriteTextFormat> { self.family(w!("Segoe UI"), size, bold) }

    /// The symbols Windows itself uses on buttons.
    pub fn symbols(&self, size: f32) -> Result<IDWriteTextFormat> { self.family(w!("Segoe MDL2 Assets"), size, false) }

    fn family(&self, name: PCWSTR, size: f32, bold: bool) -> Result<IDWriteTextFormat> {
        unsafe {
            let weight = if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            let f = self.write.CreateTextFormat(name, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-US"))?;
            let sign = self.write.CreateEllipsisTrimmingSign(&f)?;
            f.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sign)?;
            Ok(f)
        }
    }

    /// Size in pixels; drawing uses 96-dpi units times `scale`.
    pub fn resize(&mut self, w: i32, h: i32, scale: f32) -> Result<()> {
        unsafe {
            self.target.SetDpi(96.0 * scale, 96.0 * scale);
            if (self.size.cx, self.size.cy) == (w, h) { return Ok(()); }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default()
                },
                ..Default::default()
            };
            let b = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut std::ptr::null_mut(), None, 0)?;
            SelectObject(self.dc, b.into());
            let _ = DeleteObject(self.bitmap.into());
            (self.bitmap, self.size) = (b, SIZE { cx: w, cy: h });
        }
        Ok(())
    }

    pub fn begin(&self) -> Result<()> {
        unsafe {
            self.target.BindDC(self.dc, &RECT { left: 0, top: 0, right: self.size.cx, bottom: self.size.cy })?;
            self.target.BeginDraw();
            self.target.Clear(Some(&D2D1_COLOR_F::default()));
        }
        Ok(())
    }

    /// Finishes the picture and puts it on screen at `at`.
    pub fn present(&self, hwnd: HWND, at: POINT) -> Result<()> {
        unsafe {
            self.target.EndDraw(None, None)?;
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            UpdateLayeredWindow(hwnd, None, Some(&at), Some(&self.size), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA)
        }
    }

    /// One shared brush, so use it before asking for the next color.
    fn brush(&self, argb: u32) -> &ID2D1SolidColorBrush {
        let c = |shift: u32| ((argb >> shift) & 255) as f32 / 255.0;
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a: c(24) * self.alpha }) };
        &self.brush
    }

    fn layout(&self, s: &str, font: &IDWriteTextFormat, w: f32, h: f32) -> Result<(IDWriteTextLayout, DWRITE_TEXT_METRICS)> {
        unsafe {
            let l = self.write.CreateTextLayout(&s.encode_utf16().collect::<Vec<_>>(), font, w.max(0.0), h.max(0.0))?;
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m)?;
            Ok((l, m))
        }
    }

    /// Height of `s` when wrapped to `w`.
    pub fn text_height(&self, s: &str, font: &IDWriteTextFormat, w: f32) -> Result<f32> { Ok(self.layout(s, font, w, 10_000.0)?.1.height) }

    /// Text wrapped inside `r`, from its top left.
    pub fn text(&self, s: &str, font: &IDWriteTextFormat, r: Rect, argb: u32) -> Result<()> {
        let (l, _) = self.layout(s, font, r.w, r.h)?;
        unsafe { self.target.DrawTextLayout(Vector2 { X: r.x, Y: r.y }, &l, self.brush(argb), D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
        Ok(())
    }

    /// One line in the middle of `r`.
    pub fn label(&self, s: &str, font: &IDWriteTextFormat, r: Rect, argb: u32) -> Result<()> {
        let (l, m) = self.layout(s, font, 2000.0, 200.0)?;
        unsafe { self.target.DrawTextLayout(Vector2 { X: r.x + (r.w - m.width) / 2.0, Y: r.y + (r.h - m.height) / 2.0 }, &l, self.brush(argb), D2D1_DRAW_TEXT_OPTIONS_NONE) };
        Ok(())
    }

    pub fn fill(&self, r: Rect, radius: f32, argb: u32) {
        unsafe { self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, self.brush(argb)) };
    }

    /// `icon` as large as fits in the middle of `r`.
    pub fn icon(&self, icon: &Icon, r: Rect) -> Result<()> {
        let k = (r.w / icon.w as f32).min(r.h / icon.h as f32);
        let (w, h) = (icon.w as f32 * k, icon.h as f32 * k);
        let to = Rect { x: r.x + (r.w - w) / 2.0, y: r.y + (r.h - h) / 2.0, w, h };
        unsafe { self.target.DrawBitmap(&self.bitmap(icon)?, Some(&to.d2d()), self.alpha, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) };
        Ok(())
    }

    /// `picture` filling all of `r`, with what sticks out cut off and rounded corners.
    pub fn cover(&self, picture: &Icon, r: Rect, radius: f32) -> Result<()> {
        let k = (r.w / picture.w as f32).max(r.h / picture.h as f32);
        let transform = Matrix3x2 {
            M11: k, M12: 0.0, M21: 0.0, M22: k,
            M31: r.x + (r.w - picture.w as f32 * k) / 2.0, M32: r.y + (r.h - picture.h as f32 * k) / 2.0,
        };
        let look = D2D1_BITMAP_BRUSH_PROPERTIES { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR };
        unsafe {
            let brush = self.target.CreateBitmapBrush(&self.bitmap(picture)?, Some(&look), Some(&D2D1_BRUSH_PROPERTIES { opacity: self.alpha, transform }))?;
            self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, &brush);
        }
        Ok(())
    }

    fn bitmap(&self, icon: &Icon) -> Result<ID2D1Bitmap> {
        let format = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
        unsafe { self.target.CreateBitmap(D2D_SIZE_U { width: icon.w, height: icon.h }, Some(icon.pixels.as_ptr().cast()), icon.w * 4, &format) }
    }

    pub fn outline(&self, r: Rect, radius: f32, argb: u32) {
        let inner = Rect { x: r.x + 0.5, y: r.y + 0.5, w: r.w - 1.0, h: r.h - 1.0 };
        unsafe { self.target.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: inner.d2d(), radiusX: radius - 0.5, radiusY: radius - 0.5 }, self.brush(argb), 1.0, None) };
    }

    /// Runs `draw` with everything outside `r` cut off.
    pub fn clipped(&self, r: Rect, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        unsafe { self.target.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        let done = draw();
        unsafe { self.target.PopAxisAlignedClip() };
        done
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}
