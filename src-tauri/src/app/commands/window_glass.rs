//! A clipped host backdrop stays live behind a non-activating panel. DWM's
//! whole-window acrylic paints outside the window region and goes opaque on blur.
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows::{
    core::{Interface, Result},
    System::{DispatcherQueue, DispatcherQueueController},
    UI::{
        Composition::{
            Desktop::DesktopWindowTarget, CompositionColorBrush, CompositionRoundedRectangleGeometry,
            Compositor, SpriteVisual, Visual,
        },
        Color,
    },
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH},
        System::WinRT::{
            Composition::ICompositorDesktopInterop, CreateDispatcherQueueController,
            DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
        },
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::GetClientRect},
    },
};
use windows_numerics::Vector2;

// Both WebViews live on Tao's STA. Reuse its queue when one already exists.
// Keep COM calls outside RefCell borrows: they can dispatch window messages.
thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    static PANELS: RefCell<HashMap<String, Rc<Panel>>> = RefCell::new(HashMap::new());
}

struct Engine {
    compositor: Compositor,
    queue: Option<DispatcherQueueController>,
}

fn compositor() -> Result<Compositor> {
    if let Some(c) = ENGINE.with(|e| e.borrow().as_ref().map(|e| e.compositor.clone())) {
        return Ok(c);
    }
    let queue = if DispatcherQueue::GetForCurrentThread().is_ok() {
        None
    } else {
        let options = DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        Some(unsafe { CreateDispatcherQueueController(options)? })
    };
    let compositor = Compositor::new()?;
    ENGINE.with(|e| e.replace(Some(Engine { compositor: compositor.clone(), queue })));
    Ok(compositor)
}

struct Panel {
    hwnd: HWND,
    target: DesktopWindowTarget,
    root: SpriteVisual,
    clip: CompositionRoundedRectangleGeometry,
    tint: CompositionColorBrush,
}

impl Panel {
    fn new(hwnd: HWND) -> Result<Self> {
        let c = compositor()?;
        let interop: ICompositorDesktopInterop = c.cast()?;
        let root = c.CreateSpriteVisual()?;
        let clip = c.CreateRoundedRectangleGeometry()?;
        root.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;
        root.SetBrush(&c.CreateHostBackdropBrush()?)?;

        // Tint the blur under the WebView's translucent surface. Clipping the
        // parent also clips this layer, including during a resize or DPI change.
        let tint = c.CreateColorBrush()?;
        let overlay = c.CreateSpriteVisual()?;
        overlay.SetRelativeSizeAdjustment(Vector2 { X: 1., Y: 1. })?;
        overlay.SetBrush(&tint)?;
        root.Children()?.InsertAtTop(&overlay)?;
        let target = unsafe { interop.CreateDesktopWindowTarget(hwnd, false)? };
        Ok(Self { hwnd, target, root, clip, tint })
    }

    fn resize(&self) -> Result<()> {
        let mut bounds = RECT::default();
        unsafe { GetClientRect(self.hwnd, &mut bounds)? };
        let size = Vector2 { X: bounds.right as f32, Y: bounds.bottom as f32 };
        let radius = super::window_frame::corner_radius(unsafe { GetDpiForWindow(self.hwnd) }) as f32;
        self.clip.SetCornerRadius(Vector2 { X: radius, Y: radius })?;
        self.clip.SetSize(size)?;
        self.root.SetSize(size)
    }

    fn show(&self, dark: bool) -> Result<()> {
        // Match the dark Fluent surface without changing the amount of blur or tint.
        let (r, g, b) = if dark { (53, 56, 61) } else { (215, 215, 215) };
        self.tint.SetColor(Color { A: 177, R: r, G: g, B: b })?;
        self.resize()?;
        self.target.SetRoot(&self.root)
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        let _ = self.target.SetRoot(None::<&Visual>);
        let _ = self.target.Close();
    }
}

fn host_backdrop(hwnd: HWND, enable: bool) -> Result<()> {
    let value = i32::from(enable);
    unsafe {
        DwmSetWindowAttribute(
            hwnd, DWMWA_USE_HOSTBACKDROPBRUSH,
            std::ptr::from_ref(&value).cast(), std::mem::size_of_val(&value) as u32,
        )
    }
}

fn panel(label: &str, hwnd: HWND) -> Option<Rc<Panel>> {
    PANELS.with(|p| p.borrow().get(label).filter(|p| p.hwnd == hwnd).cloned())
}

pub(super) fn apply(label: &str, hwnd: HWND, enabled: bool, dark: bool) -> bool {
    if !enabled {
        release(label);
        let _ = host_backdrop(hwnd, false);
        return false;
    }
    let show = || -> Result<()> {
        if let Some(p) = panel(label, hwnd) {
            return p.show(dark);
        }
        release(label);
        host_backdrop(hwnd, true)?;
        let p = Rc::new(Panel::new(hwnd)?);
        p.show(dark)?;
        PANELS.with(|panels| panels.borrow_mut().insert(label.to_owned(), p));
        Ok(())
    };
    if show().is_ok() {
        true
    } else {
        release(label);
        let _ = host_backdrop(hwnd, false);
        false
    }
}

pub(super) fn resized(label: &str, hwnd: HWND) {
    if let Some(p) = panel(label, hwnd) {
        let _ = p.resize();
    }
}

pub(crate) fn release(label: &str) {
    drop(PANELS.with(|p| p.borrow_mut().remove(label)));
}

pub(crate) fn shutdown() {
    drop(PANELS.with(|p| p.take()));
    if let Some(engine) = ENGINE.with(|e| e.take()) {
        let _ = engine.compositor.Close();
        if let Some(queue) = engine.queue {
            let _ = queue.ShutdownQueueAsync();
        }
    }
}
