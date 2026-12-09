use std::time::Duration;

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::CGRect;
use pith_shell::{Area, Geometry, ScreenInfo, Space};

use crate::main_thread::later;

const REFRESH: Duration = Duration::from_secs(5);

fn area(rect: CGRect) -> Area {
    Area {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}

pub(crate) fn measure(marker: MainThreadMarker) -> Space {
    let screens: Vec<ScreenInfo> = NSScreen::screens(marker)
        .iter()
        .map(|screen| ScreenInfo {
            frame: area(screen.frame()),
            visible: area(screen.visibleFrame()),
            factor: screen.backingScaleFactor(),
        })
        .collect();
    Space::from_screens(&screens)
}

pub(crate) fn keep_fresh(geometry: Geometry) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(REFRESH);
            let geometry = geometry.clone();
            later(move |marker| geometry.set(measure(marker)));
        }
    });
}
