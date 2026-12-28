//! A flat strip from one side of the screen to the other, behind everything else on it.
use crate::effect::Effect;
use crate::gfx::Gfx;
use crate::glass::{fade, ui_color, Backdrop};
use smooth_shapes::color::Color;
use smooth_shapes::Rect;
use std::cell::Cell;
use std::time::Duration;
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What is behind the colour of a strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Behind {
    /// The screen as it is.
    Clear,
    /// The screen, blurred.
    Blur,
    /// Blurred, with colours a little stronger.
    Acrylic,
}

/// Everything to be seen of a strip.
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub behind: Behind,
    pub tint: Color,
    /// Stands in for the blur where there is none.
    pub solid: Color,
    /// The colour of the line along one side, and whether that is the upper one.
    pub line: Option<(Color, bool)>,
}

pub struct Band {
    pub visual: ContainerVisual,
    back: SpriteVisual,
    tint: SpriteVisual,
    line: SpriteVisual,
    shown: Cell<bool>,
}

impl Band {
    pub fn new(gfx: &Gfx) -> Result<Band> {
        let c = &gfx.compositor;
        let visual = c.CreateContainerVisual()?;
        visual.SetClip(&c.CreateInsetClip()?)?;
        visual.SetOpacity(0.0)?;
        let [back, tint, line] = [c.CreateSpriteVisual()?, c.CreateSpriteVisual()?, c.CreateSpriteVisual()?];
        for v in [&back, &tint, &line] {
            visual.Children()?.InsertAtTop(v)?;
        }
        Ok(Band { visual, back, tint, line, shown: Cell::new(false) })
    }

    /// `area` and `screen` are physical pixels of the overlay.
    pub fn paint(&self, gfx: &Gfx, area: Rect, screen: (f32, f32), backdrop: &Backdrop, p: Paint) -> Result<()> {
        let Paint { behind, tint, solid, line } = p;
        let c = &gfx.compositor;
        let plain = |col: Color| c.CreateColorBrushWithColor(ui_color(col));
        let size = Vector2 { X: area.w, Y: area.h };
        self.visual.SetOffset(Vector3 { X: area.x, Y: area.y, Z: 0.0 })?;
        self.visual.SetSize(size)?;
        self.back.SetIsVisible(behind != Behind::Clear)?;
        self.back.SetOffset(Vector3::default())?;
        self.back.SetSize(size)?;
        match backdrop {
            _ if behind == Behind::Clear => self.back.SetBrush(None)?,
            Backdrop::Live => match c.CreateHostBackdropBrush() {
                Ok(b) if behind == Behind::Acrylic => {
                    let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                    let brush = c.CreateEffectFactory(&Effect::saturation(src.cast::<IGraphicsEffectSource>()?, 1.25))?.CreateBrush()?;
                    brush.SetSourceParameter(h!("behind"), &b)?;
                    self.back.SetBrush(&brush)?;
                }
                Ok(b) => self.back.SetBrush(&b)?,
                Err(_) => self.back.SetBrush(&plain(solid)?)?,
            },
            // Drawn as if the sprite were the whole screen; the strip cuts its part out.
            Backdrop::Wallpaper(b) => {
                self.back.SetOffset(Vector3 { X: -area.x, Y: -area.y, Z: 0.0 })?;
                self.back.SetSize(Vector2 { X: screen.0, Y: screen.1 })?;
                self.back.SetBrush(b)?;
            }
            Backdrop::Solid => self.back.SetBrush(&plain(solid)?)?,
        }
        self.tint.SetSize(size)?;
        self.tint.SetBrush(&plain(tint)?)?;
        self.line.SetIsVisible(line.is_some())?;
        if let Some((col, top)) = line {
            self.line.SetOffset(Vector3 { X: 0.0, Y: if top { 0.0 } else { area.h - 1.0 }, Z: 0.0 })?;
            self.line.SetSize(Vector2 { X: area.w, Y: 1.0 })?;
            self.line.SetBrush(&plain(col)?)?;
        }
        Ok(())
    }

    pub fn show(&self, on: bool, time: Duration) -> Result<()> {
        if self.shown.replace(on) == on {
            return Ok(());
        }
        fade(&self.visual, None, if on { 1.0 } else { 0.0 }, time, Duration::ZERO)
    }
}
