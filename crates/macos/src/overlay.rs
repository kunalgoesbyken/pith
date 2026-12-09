use objc2::rc::Retained;
use objc2::{AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSImage, NSImageView, NSPanel, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGWindowLevelForKey, CGWindowLevelKey};
use objc2_foundation::{NSString, NSUserDefaults};
use pith_core::{Point, Rect, Rgb, Size};
use pith_shell::{Area, Backdrop, Canvas, Fault, Geometry, Monitor, Monitors};
use std::cell::RefCell;

use crate::bitmap::picture;
use crate::main_thread::later;

const STYLE_KEY: &str = "AppleInterfaceStyle";
const DARK_STYLE: &str = "Dark";
const DARK_BACKGROUND: Rgb = Rgb(0x1E_1E1E);

struct Panel {
    window: Retained<NSPanel>,
    image: Retained<NSImageView>,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

fn ns_rect(area: Area) -> CGRect {
    CGRect {
        origin: CGPoint {
            x: area.x,
            y: area.y,
        },
        size: CGSize {
            width: area.width,
            height: area.height,
        },
    }
}

pub(crate) fn install(marker: MainThreadMarker) {
    let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
    let window = {
        NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(marker),
            ns_rect(Area {
                x: 0.0,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            }),
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    let image = NSImageView::new(marker);
    unsafe {
        window.setReleasedWhenClosed(false);
        window.setOpaque(false);
        window.setHasShadow(false);
        window.setIgnoresMouseEvents(true);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setLevel(CGWindowLevelForKey(CGWindowLevelKey::ScreenSaverWindowLevelKey) as isize);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
    }
    window.setContentView(Some(&image));
    PANEL.with(|cell| *cell.borrow_mut() = Some(Panel { window, image }));
}

fn draw(marker: MainThreadMarker, frame: Area, size: Size, pixels: &[u32]) {
    let Some(picture) = picture(size.width as usize, size.height as usize, pixels) else {
        return;
    };
    let image = NSImage::initWithCGImage_size(
        NSImage::alloc(),
        &picture,
        CGSize {
            width: frame.width,
            height: frame.height,
        },
    );
    PANEL.with(|cell| {
        let panel = cell.borrow();
        let Some(panel) = panel.as_ref() else { return };
        panel.image.setImage(Some(&image));
        panel.window.setFrame_display(ns_rect(frame), true);
        panel.window.orderFrontRegardless();
    });
    let _ = marker;
}

pub(crate) struct MacCanvas {
    geometry: Geometry,
    visible: bool,
}

impl MacCanvas {
    pub(crate) fn new(geometry: Geometry) -> Self {
        Self {
            geometry,
            visible: false,
        }
    }
}

impl Canvas for MacCanvas {
    fn has_alpha(&self) -> bool {
        true
    }

    fn visible(&self) -> bool {
        self.visible
    }

    fn present(&mut self, at: Point, size: Size, pixels: &[u32]) -> Result<(), Fault> {
        let frame = self.geometry.get().cocoa_frame(at, size);
        let pixels = pixels.to_vec();
        self.visible = true;
        later(move |marker| draw(marker, frame, size, &pixels));
        Ok(())
    }

    fn hide(&mut self) -> Result<(), Fault> {
        if !std::mem::take(&mut self.visible) {
            return Ok(());
        }
        later(|_| {
            PANEL.with(|cell| {
                if let Some(panel) = cell.borrow().as_ref() {
                    panel.window.orderOut(None);
                }
            });
        });
        Ok(())
    }
}

pub(crate) struct MacMonitors(pub(crate) Geometry);

impl Monitors for MacMonitors {
    fn compositing(&self) -> bool {
        true
    }

    fn work_areas(&self) -> Vec<Rect> {
        self.0.get().works()
    }

    fn nearest(&self, target: Rect) -> Option<Monitor> {
        self.0.get().nearest(target)
    }
}

pub(crate) struct MacBackdrop;

impl Backdrop for MacBackdrop {
    fn sample(&self, _caret: Rect, _anchor: i32, _rtl: bool) -> Option<Rgb> {
        let dark = NSUserDefaults::standardUserDefaults()
            .stringForKey(&NSString::from_str(STYLE_KEY))
            .is_some_and(|style| style.to_string() == DARK_STYLE);
        Some(if dark { DARK_BACKGROUND } else { Rgb::WHITE })
    }
}
