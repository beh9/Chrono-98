use egui::Vec2;

/// Apply one step of the HUD transition in AppKit points, anchored at the top right.
/// Drive the size from the same clock as the theme animation. AppKit's implicit
/// animator can silently ignore the frame change on a winit window.
#[cfg(target_os = "macos")]
pub fn resize_anchored(frame: &eframe::Frame, target_inner_size: Vec2) -> bool {
    use objc2_app_kit::NSView;
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = frame.window_handle() else {
        return false;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return false;
    };

    unsafe {
        let ns_view_ptr = appkit.ns_view.as_ptr() as *const NSView;
        if ns_view_ptr.is_null() {
            return false;
        }
        let ns_view = &*ns_view_ptr;
        let Some(window) = ns_view.window() else {
            return false;
        };

        let cur_frame = window.frame();
        let desired_content = CGRect::new(
            CGPoint::new(0.0, 0.0),
            CGSize::new(target_inner_size.x as f64, target_inner_size.y as f64),
        );
        let desired_frame_size = window.frameRectForContentRect(desired_content).size;

        // Anchor the top-right corner so PIN HUD / EXPAND stays under the pointer.
        // AppKit uses bottom-left screen coordinates, so top edge = origin.y + height.
        let mut new_x = cur_frame.origin.x + cur_frame.size.width - desired_frame_size.width;
        let mut new_y = cur_frame.origin.y + cur_frame.size.height - desired_frame_size.height;

        // Only move the anchor if the expanded window would be offscreen.
        // Preserve the top edge even if the window is taller than the display.
        if let Some(screen) = window.screen() {
            let vis = screen.visibleFrame();
            let max_x = vis.origin.x + vis.size.width - desired_frame_size.width;
            let max_y = vis.origin.y + vis.size.height - desired_frame_size.height;
            new_x = new_x.clamp(vis.origin.x, max_x.max(vis.origin.x));
            new_y = new_y.clamp(vis.origin.y.min(max_y), max_y);
        }

        let target_rect = CGRect::new(CGPoint::new(new_x, new_y), desired_frame_size);

        // eframe reads the drawable size again between update and presentation.
        // Resizing synchronously here can crop this paint, expose black strips
        // or cause WindowServer to coalesce the entire animation. Apply each
        // frame on the main run loop after eframe has presented the current one.
        if cur_frame != target_rect {
            // The block owns the retained window. It never borrows the frame
            // or its raw NSView pointer beyond the current update.
            let resize = block2::RcBlock::new(move || {
                if window.isVisible() {
                    window.setFrame_display(target_rect, false);
                }
            });
            objc2_foundation::NSRunLoop::mainRunLoop().performBlock(&resize);
        }
        true
    }
}

/// Minimizes the native macOS `NSWindow` to the Dock. Works in both expanded
/// and always-on-top pinned compact modes even with a hidden titlebar.
#[cfg(target_os = "macos")]
pub fn minimize_window(frame: &eframe::Frame) -> bool {
    use objc2_app_kit::NSView;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = frame.window_handle() else {
        return false;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return false;
    };

    unsafe {
        let ns_view_ptr = appkit.ns_view.as_ptr() as *const NSView;
        if ns_view_ptr.is_null() {
            return false;
        }
        let ns_view = &*ns_view_ptr;
        let Some(window) = ns_view.window() else {
            return false;
        };
        window.miniaturize(None);
        true
    }
}

#[cfg(not(target_os = "macos"))]
pub fn resize_anchored(_frame: &eframe::Frame, _target_inner_size: Vec2) -> bool {
    false
}

#[cfg(not(target_os = "macos"))]
pub fn minimize_window(_frame: &eframe::Frame) -> bool {
    false
}
