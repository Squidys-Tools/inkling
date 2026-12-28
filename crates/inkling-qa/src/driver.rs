//! Free-form pure-Rust QA driver giving AI agents complete human-like control over a live
//! `rune::Runtime<InklingApp>` instance — pointer moves, hovers, clicks, right-clicks, drags,
//! real keystrokes & chords, wheel scrolling, dynamic window resizing, animation stepping,
//! hit-testing, and instant in-process live PNG rendering via `CpuPainter`.

use std::path::{Path, PathBuf};
use std::process::Command;

use image::{ImageBuffer, Rgba};
use inkling_app::state::{InklingApp, ModalKind, Route};
use inkling_app::{on_key, root_view};
use inkling_rune_kit::InklingThemeMode;
use rune::render::cpu_boot::{CpuPainter, Scene, Target};
use rune::{Env, Key, KeyEvent, Mods, PointerButton, Runtime};
use thiserror::Error;

/// Errors returned by [`QaDriver`].
#[derive(Debug, Error)]
pub enum QaError {
    #[error("element `{0}` was not found in the current frame")]
    ElementNotFound(String),
    #[error("failed to execute headless inkling-app snapshot: {0}")]
    SnapFailed(String),
    #[error("live CPU rasterization failed: {0}")]
    RasterFailed(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

/// Configuration for headless subprocess PNG/tree snapshot capture via `inkling-app --snap`.
#[derive(Debug, Clone)]
pub struct SnapOptions {
    pub scene: String,
    pub theme: InklingThemeMode,
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    pub settle: bool,
}

impl Default for SnapOptions {
    fn default() -> Self {
        Self {
            scene: "demo".to_owned(),
            theme: InklingThemeMode::Dark,
            width: 1440,
            height: 900,
            scale: 2,
            settle: true,
        }
    }
}

/// Interactive pure-Rust QA session driving `InklingApp` directly through `rune::Runtime`.
pub struct QaDriver {
    pub rt: Runtime<InklingApp>,
    pub viewport: (f32, f32),
    pub scale: f32,
}

impl std::fmt::Debug for QaDriver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("QaDriver")
            .field("viewport", &self.viewport)
            .field("scale", &self.scale)
            .field("route", &self.rt.state.route)
            .field("modal", &self.rt.state.modal)
            .finish()
    }
}

impl QaDriver {
    /// Boots a live headless `rune::Runtime<InklingApp>` at `viewport` with real global
    /// keyboard shortcuts wired in and initial frames settled.
    #[must_use]
    pub fn new(app: InklingApp, viewport: (f32, f32)) -> Self {
        let scale = 2.0;
        let env = Env {
            system_dark: app.settings.theme.is_dark(),
            scale,
        };
        let mut rt = Runtime::new(app, root_view, viewport, env);
        rt.on_key = Some(on_key);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);
        Self {
            rt,
            viewport,
            scale,
        }
    }

    /// Advances the simulation clock by `frames` at 60 Hz so springs and animations advance naturally.
    pub fn settle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.rt.state.clock_secs += 1.0 / 60.0;
            self.rt.frame(1.0 / 60.0);
        }
    }

    /// Advances the simulation clock by `seconds` across `frames.max(1)` steps.
    pub fn advance_time(&mut self, seconds: f64, frames: usize) {
        let steps = frames.max(1);
        #[allow(clippy::cast_precision_loss)]
        let dt = (seconds / (steps as f64)).max(0.0);
        for _ in 0..steps {
            self.rt.update(|s, _| s.clock_secs += dt);
            self.rt.frame(dt);
        }
    }

    /// Moves the pointer to `(x, y)` like a human hovering the mouse.
    pub fn hover(&mut self, x: f32, y: f32) {
        self.rt.pointer_move(x, y);
        self.settle(4);
    }

    /// Moves the pointer over the center of keyed element `key`.
    pub fn hover_key(&mut self, key: &str) -> Result<(f32, f32), QaError> {
        let (x, y) = self
            .rt
            .find(key)
            .ok_or_else(|| QaError::ElementNotFound(key.to_owned()))?;
        self.hover(x, y);
        Ok((x, y))
    }

    /// Clicks an arbitrary window coordinate `(x, y)`.
    pub fn click(&mut self, x: f32, y: f32) {
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.settle(8);
    }

    /// Right-clicks an arbitrary window coordinate `(x, y)`.
    pub fn right_click(&mut self, x: f32, y: f32) {
        self.rt.pointer_move(x, y);
        self.rt.button_down(x, y, PointerButton::Secondary);
        self.rt.button_up(x, y, PointerButton::Secondary);
        self.settle(6);
    }

    /// Performs a smooth pointer drag from `from` to `to` across `steps` frames.
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32), steps: usize) {
        let steps = steps.max(2);
        self.rt.pointer_move(from.0, from.1);
        self.rt.pointer_down(from.0, from.1);
        self.rt.frame(1.0 / 60.0);
        for i in 1..=steps {
            #[allow(clippy::cast_precision_loss)]
            let t = i as f32 / steps as f32;
            let x = from.0 + (to.0 - from.0) * t;
            let y = from.1 + (to.1 - from.1) * t;
            self.rt.pointer_move(x, y);
            self.rt.frame(1.0 / 60.0);
        }
        self.rt.pointer_up(to.0, to.1);
        self.settle(8);
    }

    /// Clicks the center of keyed element `key` and settles frames.
    pub fn click_key(&mut self, key: &str) -> Result<(), QaError> {
        let (x, y) = self
            .rt
            .find(key)
            .ok_or_else(|| QaError::ElementNotFound(key.to_owned()))?;
        self.click(x, y);
        Ok(())
    }

    /// Clicks an accessible control by ARIA role and exact name.
    pub fn click_role(&mut self, role: &str, name: &str) -> Result<(), QaError> {
        self.rt
            .try_click_by_role(role, name)
            .map_err(|e| QaError::ElementNotFound(format!("{role}[name={name}]: {e:?}")))?;
        self.settle(8);
        Ok(())
    }

    /// Sends a real keyboard press + release event through Rune's focus & shortcut pipeline.
    /// Translates `cmd` + single-char `Key::Text` into `Key::Command(ch)` to match Rune's OS host.
    pub fn press_key(&mut self, key: Key, mods: Mods) {
        let normalized_key = match key {
            Key::Text(ref s) if mods.cmd && s.chars().count() == 1 => {
                let ch = s.chars().next().expect("single char").to_ascii_lowercase();
                Key::Command(ch)
            }
            other => other,
        };
        let ev = KeyEvent {
            key: normalized_key,
            mods,
        };
        self.rt.key(ev.clone());
        let _ = self.rt.key_up(ev);
        self.settle(6);
    }

    /// Types arbitrary UTF-8 text into whichever text field currently holds focus.
    pub fn type_text(&mut self, text: &str) {
        for ch in text.chars() {
            let ev = KeyEvent {
                key: Key::Text(ch.to_string()),
                mods: Mods::default(),
            };
            self.rt.key(ev.clone());
            let _ = self.rt.key_up(ev);
        }
        self.settle(4);
    }

    /// Sends a mouse wheel / trackpad scroll event at `(x, y)`.
    pub fn scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
        self.rt.wheel_xy(x, y, dx, dy);
        self.settle(8);
    }

    /// Dynamically resizes the live window to `(width, height)` logical points and re-lays out.
    pub fn resize(&mut self, width: f32, height: f32) {
        self.viewport = (width, height);
        self.rt.set_viewport(self.viewport, self.scale);
        self.settle(8);
    }

    /// Mutates app state through Rune's dirty-tracking `update` hook and settles springs/frames.
    pub fn act(&mut self, f: impl FnOnce(&mut InklingApp)) {
        self.rt.update(|s, _| f(s));
        self.rt.settle_all();
        self.rt.frame(0.0);
    }

    /// Navigates to `route` and settles frames.
    pub fn navigate(&mut self, route: Route) {
        self.act(|s| s.navigate(route));
    }

    /// Opens `modal` and settles frames.
    pub fn open_modal(&mut self, modal: ModalKind) {
        self.act(|s| s.open_modal(modal));
    }

    /// Switches theme mode and settles frames.
    pub fn set_theme(&mut self, mode: InklingThemeMode) {
        self.act(|s| s.set_theme(mode));
    }

    /// Returns the live accessible tree serialized as JSON.
    #[must_use]
    pub fn a11y_json(&self) -> String {
        self.rt.a11y_json()
    }

    /// Renders the **LIVE CURRENT interactive state** of `self.rt` directly into an antialiased
    /// PNG file in-process via Rune's `CpuPainter` — works on ANY state the AI navigated, typed,
    /// resized, or mutated into, with zero display server and zero subprocesses!
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn render_live_png(&mut self, png_out: &Path) -> Result<PathBuf, QaError> {
        self.rt.settle_all();
        self.rt.frame(0.0);

        let w_px = (self.viewport.0 * self.scale).round().max(1.0) as u32;
        let h_px = (self.viewport.1 * self.scale).round().max(1.0) as u32;
        let mut bgra = vec![0_u8; (w_px as usize) * (h_px as usize) * 4];
        let scene = Scene::new(
            &self.rt.instances,
            &self.rt.text.atlas,
            &self.rt.images,
            (w_px, h_px),
            [0.0, 0.0, 0.0, 1.0],
        )
        .degraded(true);

        CpuPainter::new(4)
            .paint(&scene, &mut Target::new(&mut bgra, w_px, h_px))
            .map_err(|reason| QaError::RasterFailed(format!("{reason:?}")))?;

        // Convert premultiplied BGRA -> straight RGBA for PNG output.
        for px in bgra.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            let a = px[3];
            if a > 0 && a < 255 {
                let af = f32::from(a) / 255.0;
                px[0] = (f32::from(px[0]) / af).round().clamp(0.0, 255.0) as u8;
                px[1] = (f32::from(px[1]) / af).round().clamp(0.0, 255.0) as u8;
                px[2] = (f32::from(px[2]) / af).round().clamp(0.0, 255.0) as u8;
            }
        }

        if let Some(parent) = png_out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_raw(w_px, h_px, bgra)
            .ok_or_else(|| QaError::RasterFailed("buffer size mismatch".to_owned()))?;
        img.save(png_out)
            .map_err(|e| QaError::RasterFailed(format!("save PNG {}: {e}", png_out.display())))?;
        Ok(png_out.to_path_buf())
    }

    /// Captures a headless antialiased PNG screenshot (and optional layout tree JSON)
    /// by invoking the compiled `inkling-app` binary with `--snap`.
    pub fn capture_headless_png(
        app_binary: &Path,
        opts: &SnapOptions,
        png_out: &Path,
        tree_out: Option<&Path>,
    ) -> Result<PathBuf, QaError> {
        if let Some(parent) = png_out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let theme_flag = if opts.theme.is_dark() {
            "dark"
        } else {
            "light"
        };
        let size_arg = format!("{}x{}", opts.width, opts.height);

        let mut cmd = Command::new(app_binary);
        cmd.arg("--snap")
            .arg(png_out)
            .arg("--scene")
            .arg(&opts.scene)
            .arg("--theme")
            .arg(theme_flag)
            .arg("--size")
            .arg(size_arg)
            .arg("--scale")
            .arg(opts.scale.to_string());
        if opts.settle {
            cmd.arg("--settle");
        }
        if let Some(tree_path) = tree_out {
            cmd.arg("--tree").arg(tree_path);
        }

        let output = cmd.output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(QaError::SnapFailed(format!(
                "exit {}: {stderr} {stdout}",
                output.status
            )));
        }
        if !png_out.exists() {
            return Err(QaError::SnapFailed(format!(
                "expected PNG at {} was not written",
                png_out.display()
            )));
        }
        Ok(png_out.to_path_buf())
    }
}
