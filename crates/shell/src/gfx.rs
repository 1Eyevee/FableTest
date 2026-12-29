//! Drawing. Windows' own compositor shows and blurs everything; Direct2D paints text and icons
//! into surfaces that the compositor then moves around on the graphics card.
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::*;
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::{HMODULE, POINT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::*;
use windows::UI::Composition::*;
use windows_numerics::Matrix3x2;

/// A rectangle in units of the interface (1/96 inch).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> Rect {
        rect(
            self.x + d,
            self.y + d,
            (self.w - 2.0 * d).max(0.0),
            (self.h - 2.0 * d).max(0.0),
        )
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}

/// Red, green, blue and opacity, each 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);
impl Color {
    pub const WHITE: Color = Color(1.0, 1.0, 1.0, 1.0);
    pub const BLACK: Color = Color(0.0, 0.0, 0.0, 1.0);
    pub fn alpha(self, a: f32) -> Color {
        Color(self.0, self.1, self.2, a)
    }
    pub fn ui(self) -> windows::UI::Color {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        windows::UI::Color {
            A: q(self.3),
            R: q(self.0),
            G: q(self.1),
            B: q(self.2),
        }
    }
}

/// A picture in memory: rows from the top, four bytes a pixel (blue, green, red, opacity), colours
/// already multiplied by their opacity.
pub struct Pixels {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Gfx {
    pub compositor: Compositor,
    device: CompositionGraphicsDevice,
    dwrite: IDWriteFactory,
    /// Pictures already handed to the graphics card, by name.
    bitmaps: RefCell<HashMap<String, ID2D1Bitmap>>,
    // The compositor needs this to live as long as the thread.
    _queue: DispatcherQueueController,
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            let options = DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            };
            let queue = CreateDispatcherQueueController(options)?;
            let compositor = Compositor::new()?;
            let mut d3d = None;
            // A PC without a usable graphics card still gets a picture from Windows' software renderer.
            for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                if D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                )
                .is_ok()
                {
                    break;
                }
            }
            let d3d: ID3D11Device = d3d.ok_or_else(Error::from_thread)?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?;
            let device = compositor
                .cast::<ICompositorInterop>()?
                .CreateGraphicsDevice(&d2d)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Gfx {
                compositor,
                device,
                dwrite,
                bitmaps: RefCell::default(),
                _queue: queue,
            })
        }
    }

    fn format(&self, size: f32, weight: u16) -> Result<IDWriteTextFormat> {
        unsafe {
            self.dwrite.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                DWRITE_FONT_WEIGHT(weight as i32),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )
        }
    }
    /// How wide a line of text is.
    pub fn measure(&self, text: &str, size: f32, weight: u16) -> f32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = self
            .format(size, weight)
            .and_then(|f| unsafe { self.dwrite.CreateTextLayout(&wide, &f, 10_000.0, 100.0) });
        let mut m = DWRITE_TEXT_METRICS::default();
        match layout {
            Ok(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => {
                m.widthIncludingTrailingWhitespace.ceil()
            }
            _ => 0.0,
        }
    }
}

/// A surface the compositor shows, painted here.
pub struct Surface {
    surface: CompositionDrawingSurface,
    pub brush: CompositionSurfaceBrush,
    size: (i32, i32),
}

impl Surface {
    /// `w`×`h` in pixels.
    pub fn new(gfx: &Gfx, w: i32, h: i32) -> Result<Surface> {
        let size = Size {
            Width: w.max(1) as f32,
            Height: h.max(1) as f32,
        };
        let surface = gfx.device.CreateDrawingSurface(
            size,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        let brush = gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        // Without this the picture is centred in whatever shows it.
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        Ok(Surface {
            surface,
            brush,
            size: (w.max(1), h.max(1)),
        })
    }
    pub fn resize(&mut self, w: i32, h: i32) -> Result<()> {
        if self.size != (w.max(1), h.max(1)) {
            self.size = (w.max(1), h.max(1));
            unsafe {
                self.surface
                    .cast::<ICompositionDrawingSurfaceInterop>()?
                    .Resize(SIZE {
                        cx: self.size.0,
                        cy: self.size.1,
                    })?
            };
        }
        Ok(())
    }
    /// Wipe the surface and paint it again. `scale` is pixels per unit of the interface.
    pub fn paint(&self, gfx: &Gfx, scale: f32, f: impl FnOnce(&mut Painter)) -> Result<()> {
        unsafe {
            let interop: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut at)?;
            // The surface is a part of a larger sheet shared with others: stay inside our part.
            let part = D2D_RECT_F {
                left: at.x as f32,
                top: at.y as f32,
                right: (at.x + self.size.0) as f32,
                bottom: (at.y + self.size.1) as f32,
            };
            dc.SetTransform(&Matrix3x2::identity());
            dc.PushAxisAlignedClip(&part, D2D1_ANTIALIAS_MODE_ALIASED);
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            dc.SetTransform(
                &(Matrix3x2::scale(scale, scale)
                    * Matrix3x2::translation(at.x as f32, at.y as f32)),
            );
            f(&mut Painter {
                dc: dc.cast()?,
                gfx,
            });
            dc.PopAxisAlignedClip();
            interop.EndDraw()
        }
    }
}

/// Paints into a surface, in units of the interface.
pub struct Painter<'a> {
    dc: ID2D1RenderTarget,
    pub gfx: &'a Gfx,
}

impl Painter<'_> {
    fn brush(&self, c: Color) -> Option<ID2D1SolidColorBrush> {
        unsafe {
            self.dc
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: c.0,
                        g: c.1,
                        b: c.2,
                        a: c.3,
                    },
                    None,
                )
                .ok()
        }
    }
    /// A filled box with rounded corners.
    pub fn fill(&mut self, r: Rect, radius: f32, c: Color) {
        if let Some(b) = self.brush(c) {
            unsafe {
                self.dc.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: r.d2d(),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    &b,
                )
            };
        }
    }
    /// One line of text, centred vertically in `r`.
    pub fn text(&mut self, text: &str, r: Rect, size: f32, weight: u16, c: Color, align: Align) {
        let (Ok(f), Some(b)) = (self.gfx.format(size, weight), self.brush(c)) else {
            return;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = f.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            self.dc.DrawText(
                &wide,
                &f,
                &r.d2d(),
                &b,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    /// A picture, stretched to `r`. It is sent to the graphics card once and found by `key` afterwards.
    pub fn image(&mut self, key: &str, px: &Pixels, r: Rect, opacity: f32) {
        let mut all = self.gfx.bitmaps.borrow_mut();
        if !all.contains_key(key) {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            let size = D2D_SIZE_U {
                width: px.w,
                height: px.h,
            };
            let Ok(b) = (unsafe {
                self.dc
                    .CreateBitmap(size, Some(px.bgra.as_ptr() as _), px.w * 4, &props)
            }) else {
                return;
            };
            all.insert(key.into(), b);
        }
        unsafe {
            self.dc.DrawBitmap(
                &all[key],
                Some(&r.d2d()),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            )
        };
    }
}
