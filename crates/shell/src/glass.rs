//! One piece of liquid glass: a window showing, from the back, a soft shadow, the blurred picture
//! of whatever is behind it, a tint, the content, and a bright rim.
use crate::gfx::{rect, Color, Gfx, Painter, Rect, Surface};
use crate::win;
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

pub struct Glass {
    pub hwnd: isize,
    /// Pixels per unit of the interface.
    pub scale: f32,
    /// The window on the screen, in pixels.
    pub at: (i32, i32, i32, i32),
    shape: CompositionRoundedRectangleGeometry,
    rim: CompositionRoundedRectangleGeometry,
    shadow: Surface,
    content: Surface,
    _target: DesktopWindowTarget,
}

const FULL: Vector2 = Vector2 { X: 1.0, Y: 1.0 };

impl Glass {
    /// `live`: blur what is behind. Otherwise the glass is a plain dark panel.
    pub fn new(
        gfx: &Gfx,
        at: (i32, i32, i32, i32),
        scale: f32,
        keys: bool,
        live: bool,
    ) -> Result<Glass> {
        let hwnd = win::glass(at.0, at.1, at.2, at.3, keys)?;
        let c = &gfx.compositor;
        let target = unsafe {
            c.cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(win::hwnd(hwnd), false)?
        };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(FULL)?;
        target.SetRoot(&root)?;
        let (shadow, content) = (
            Surface::new(gfx, at.2, at.3)?,
            Surface::new(gfx, at.2, at.3)?,
        );
        let sprite = |brush: &CompositionBrush| -> Result<SpriteVisual> {
            let v = c.CreateSpriteVisual()?;
            v.SetRelativeSizeAdjustment(FULL)?;
            v.SetBrush(brush)?;
            Ok(v)
        };

        // Everything inside the body is cut to the rounded shape of the glass.
        let shape = c.CreateRoundedRectangleGeometry()?;
        let body = c.CreateContainerVisual()?;
        body.SetRelativeSizeAdjustment(FULL)?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
        let behind: CompositionBrush = match c.CreateHostBackdropBrush() {
            Ok(b) if live => b.cast()?,
            _ => c
                .CreateColorBrushWithColor(Color(0.12, 0.13, 0.18, 0.94).ui())?
                .cast()?,
        };
        // A little shade keeps white text readable over a bright window; the sheen is the light on the glass.
        let shade: CompositionBrush = c
            .CreateColorBrushWithColor(Color::BLACK.alpha(0.22).ui())?
            .cast()?;
        let sheen = gradient(c, Color::WHITE.alpha(0.24), Color::WHITE.alpha(0.05))?;
        for b in [&behind, &shade, &sheen] {
            body.Children()?.InsertAtTop(&sprite(b)?)?;
        }

        // The rim: bright where the light comes from, faint at the bottom.
        let rim = c.CreateRoundedRectangleGeometry()?;
        let line = c.CreateSpriteShapeWithGeometry(&rim)?;
        line.SetStrokeThickness(1.0)?;
        line.SetStrokeBrush(&gradient(
            c,
            Color::WHITE.alpha(0.6),
            Color::WHITE.alpha(0.12),
        )?)?;
        let edge = c.CreateShapeVisual()?;
        edge.SetRelativeSizeAdjustment(FULL)?;
        edge.Shapes()?.Append(&line)?;

        let kids = root.Children()?;
        kids.InsertAtTop(&sprite(&shadow.brush.cast()?)?)?;
        kids.InsertAtTop(&body)?;
        kids.InsertAtTop(&sprite(&content.brush.cast()?)?)?;
        kids.InsertAtTop(&edge)?;
        Ok(Glass {
            hwnd,
            scale,
            at,
            shape,
            rim,
            shadow,
            content,
            _target: target,
        })
    }

    /// Move or resize the window, in pixels.
    pub fn place(&mut self, at: (i32, i32, i32, i32)) -> Result<()> {
        if self.at != at {
            self.at = at;
            win::place(self.hwnd, at.0, at.1, at.2, at.3);
            self.shadow.resize(at.2, at.3)?;
            self.content.resize(at.2, at.3)?;
        }
        Ok(())
    }

    /// Where in the window the glass is, in units of the interface, and how round its corners are.
    pub fn shape(&self, gfx: &Gfx, r: Rect, radius: f32) -> Result<()> {
        let k = self.scale;
        let v = |x: f32, y: f32| Vector2 { X: x * k, Y: y * k };
        self.shape.SetOffset(v(r.x, r.y))?;
        self.shape.SetSize(v(r.w, r.h))?;
        self.shape.SetCornerRadius(v(radius, radius))?;
        // Half a pixel in, so that the line is sharp.
        self.rim.SetOffset(Vector2 {
            X: r.x * k + 0.5,
            Y: r.y * k + 0.5,
        })?;
        self.rim.SetSize(Vector2 {
            X: (r.w * k - 1.0).max(0.0),
            Y: (r.h * k - 1.0).max(0.0),
        })?;
        self.rim.SetCornerRadius(v(radius, radius))?;
        self.shadow.paint(gfx, k, |p| {
            // Many faint layers, each a little larger, add up to a soft shadow that falls downwards.
            for i in 1..=10 {
                let g = i as f32 * 1.6;
                p.fill(
                    rect(r.x - g, r.y - g + 4.0, r.w + 2.0 * g, r.h + 2.0 * g),
                    radius + g,
                    Color::BLACK.alpha(0.022),
                );
            }
        })
    }

    /// Paint what is on the glass. The painter works in units of the interface, from the window's corner.
    pub fn paint(&self, gfx: &Gfx, f: impl FnOnce(&mut Painter)) -> Result<()> {
        self.content.paint(gfx, self.scale, f)
    }
    /// The window's size in units of the interface.
    pub fn size(&self) -> (f32, f32) {
        (self.at.2 as f32 / self.scale, self.at.3 as f32 / self.scale)
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        win::destroy(self.hwnd);
    }
}

/// The desktop sheet: a plain full-screen window below everything else, with a painted wallpaper
/// and the content on top of it. Unlike the glass it has no rim, shade or shadow: it *is* the
/// background, so it never blurs and never takes the keyboard.
pub struct Sheet {
    pub hwnd: isize,
    /// Pixels per unit of the interface.
    pub scale: f32,
    /// The window on the screen, in pixels.
    pub at: (i32, i32, i32, i32),
    wall: SpriteVisual,
    content: Surface,
    _target: DesktopWindowTarget,
}

impl Sheet {
    pub fn new(gfx: &Gfx, at: (i32, i32, i32, i32), scale: f32) -> Result<Sheet> {
        let hwnd = win::sheet(at.0, at.1, at.2, at.3)?;
        let c = &gfx.compositor;
        let target = unsafe {
            c.cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(win::hwnd(hwnd), false)?
        };
        let root = c.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(FULL)?;
        target.SetRoot(&root)?;
        let content = Surface::new(gfx, at.2, at.3)?;
        let wall = c.CreateSpriteVisual()?;
        wall.SetRelativeSizeAdjustment(FULL)?;
        let kids = root.Children()?;
        kids.InsertAtTop(&wall)?;
        let sprite = c.CreateSpriteVisual()?;
        sprite.SetRelativeSizeAdjustment(FULL)?;
        sprite.SetBrush(&content.brush)?;
        kids.InsertAtTop(&sprite)?;
        Ok(Sheet {
            hwnd,
            scale,
            at,
            wall,
            content,
            _target: target,
        })
    }

    /// The wallpaper: a brush that runs from one colour at the top to another at the bottom.
    pub fn wallpaper(&self, gfx: &Gfx, top: Color, bottom: Color) -> Result<()> {
        let b = gradient(&gfx.compositor, top, bottom)?;
        self.wall.SetBrush(&b)
    }

    /// Move or resize the window, in pixels. It stays below everything.
    pub fn place(&mut self, _gfx: &Gfx, at: (i32, i32, i32, i32)) -> Result<()> {
        if self.at != at {
            self.at = at;
            win::place_sheet(self.hwnd, at.0, at.1, at.2, at.3);
            win::bottom(self.hwnd);
            self.content.resize(at.2, at.3)?;
        }
        Ok(())
    }

    /// Paint what is on the sheet. The painter works in units of the interface.
    pub fn paint(&self, gfx: &Gfx, f: impl FnOnce(&mut Painter)) -> Result<()> {
        self.content.paint(gfx, self.scale, f)
    }
    /// The window's size in units of the interface.
    pub fn size(&self) -> (f32, f32) {
        (self.at.2 as f32 / self.scale, self.at.3 as f32 / self.scale)
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        win::destroy(self.hwnd);
    }
}

/// A brush that runs from one colour at the top to another at the bottom.
fn gradient(c: &Compositor, top: Color, bottom: Color) -> Result<CompositionBrush> {
    let b = c.CreateLinearGradientBrush()?;
    b.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
    b.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
    for (at, col) in [(0.0, top), (1.0, bottom)] {
        b.ColorStops()?
            .Append(&c.CreateColorGradientStopWithOffsetAndColor(at, col.ui())?)?;
    }
    b.cast()
}
