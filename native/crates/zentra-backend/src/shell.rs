//! What the Windows shell shows of a window: the layouts over its maximize button, and progress
//! on its taskbar button. Everything here runs on the thread the window was made on.

#[cfg(not(windows))]
pub fn offer_layouts(_window: isize, _button: f32, _height: f32) {}

#[cfg(not(windows))]
pub fn set_progress(_window: isize, _percent: Option<u32>) {}

/// Pointers the system does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pointer {
    Grab,
    Grabbing,
    Column,
    Row,
    ZoomIn,
}

#[cfg(not(windows))]
pub fn show_pointer(_window: isize, _shape: Option<Pointer>) {}

#[cfg(windows)]
pub use windows::{offer_layouts, set_progress, show_pointer};

#[cfg(windows)]
mod windows {
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::sync::OnceLock;

    use super::Pointer;

    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::ScreenToClient,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent},
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateIconFromResourceEx, HCURSOR, LR_DEFAULTSIZE, SetCursor, WM_SETCURSOR, GetClientRect, GetCursorPos, HTCLIENT, HTMAXBUTTON, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
                WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
            },
        },
    };
    use windows_sys::core::{GUID, HRESULT};

    /// Tells Windows where the maximize button of a window without a system frame is: the second
    /// from the right, `button` wide and `height` high, in logical pixels. The snap layouts then
    /// open over it. The window still gets the pointer there.
    pub fn offer_layouts(window: isize, button: f32, height: f32) {
        // Whole pixels are enough for both, and fit the one number a subclass keeps.
        let size = (button as usize) << 16 | height as usize;
        unsafe { SetWindowSubclass(window as HWND, Some(procedure), 1, size) };
    }

    /// Shows one of our own pointers over the inside of a window, or with `None` leaves the pointer
    /// to the window again.
    pub fn show_pointer(window: isize, shape: Option<Pointer>) {
        let cursor = shape.map_or(0, handle);
        unsafe {
            SetWindowSubclass(window as HWND, Some(pointer), 2, cursor);
            if cursor != 0 {
                SetCursor(cursor as HCURSOR);
            }
        }
    }

    /// The pointer, loaded on its first use and kept; 0 when Windows refuses it.
    fn handle(shape: Pointer) -> usize {
        static LOADED: [OnceLock<usize>; 5] = [const { OnceLock::new() }; 5];
        *LOADED[shape as usize].get_or_init(|| {
            let data = resource(match shape {
                Pointer::Grab => include_bytes!("../cursors/grab.cur"),
                Pointer::Grabbing => include_bytes!("../cursors/grabbing.cur"),
                Pointer::Column => include_bytes!("../cursors/column.cur"),
                Pointer::Row => include_bytes!("../cursors/row.cur"),
                Pointer::ZoomIn => include_bytes!("../cursors/zoom-in.cur"),
            });
            unsafe { CreateIconFromResourceEx(data.as_ptr(), data.len() as u32, 0, 0x0003_0000, 0, 0, LR_DEFAULTSIZE) as usize }
        })
    }

    /// The image of a `.cur` file with the most colours, as a resource holds it: its hot spot, then
    /// its pixels.
    fn resource(file: &[u8]) -> Vec<u8> {
        let number = |entry: &[u8], at: usize| u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]) as usize;
        let best = file[6..].as_chunks::<16>().0.iter().take(file[4] as usize).max_by_key(|e| number(e.as_slice(), 8)).expect("an image");
        let (size, start) = (number(best, 8), number(best, 12));
        [&best[4..8], &file[start..start + size]].concat()
    }

    unsafe extern "system" fn pointer(window: HWND, message: u32, w: WPARAM, l: LPARAM, _id: usize, cursor: usize) -> LRESULT {
        unsafe {
            if message == WM_SETCURSOR && cursor != 0 && l as u32 & 0xffff == HTCLIENT {
                SetCursor(cursor as HCURSOR);
                return 1;
            }
            DefSubclassProc(window, message, w, l)
        }
    }

    /// Whether a point of the screen, as a message carries it, is on the maximize button.
    unsafe fn on_button(window: HWND, size: usize, at: POINT) -> bool {
        unsafe {
            let (mut p, mut client) = (at, RECT { left: 0, top: 0, right: 0, bottom: 0 });
            ScreenToClient(window, &mut p);
            GetClientRect(window, &mut client);
            let scale = GetDpiForWindow(window) as f32 / 96.0;
            covers((client.right - p.x) as f32 / scale, p.y as f32 / scale, size)
        }
    }

    /// The top edge stays the one that resizes.
    fn covers(from_right: f32, y: f32, size: usize) -> bool {
        let (button, height) = ((size >> 16) as f32, (size & 0xffff) as f32);
        from_right > button && from_right <= 2.0 * button && (5.0..height).contains(&y)
    }

    fn point(l: LPARAM) -> POINT {
        POINT { x: i32::from(l as u16 as i16), y: i32::from((l >> 16) as u16 as i16) }
    }

    unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM, _id: usize, size: usize) -> LRESULT {
        unsafe {
            let pass = || DefSubclassProc(window, message, w, l);
            // The same message with the pointer in the window's own coordinates.
            let inside = |message: u32| {
                let mut p = point(l);
                ScreenToClient(window, &mut p);
                DefSubclassProc(window, message, 0, ((p.y as u16 as isize) << 16) | p.x as u16 as isize)
            };
            match message {
                WM_NCHITTEST => {
                    let hit = pass();
                    if hit == HTCLIENT as isize && on_button(window, size, point(l)) { HTMAXBUTTON as isize } else { hit }
                }
                WM_NCMOUSEMOVE if w == HTMAXBUTTON as usize => {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: window, dwHoverTime: 0 };
                    TrackMouseEvent(&mut track);
                    // The system would show its own old tooltip.
                    inside(WM_MOUSEMOVE);
                    0
                }
                // Left alone, these would start the system's own press of a button it does not draw.
                WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w == HTMAXBUTTON as usize => {
                    inside(WM_LBUTTONDOWN);
                    0
                }
                WM_NCLBUTTONUP if w == HTMAXBUTTON as usize => {
                    inside(WM_LBUTTONUP);
                    0
                }
                // The pointer went from the window to its button, which is no leaving at all.
                WM_MOUSELEAVE => {
                    let mut p = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut p);
                    if on_button(window, size, p) { 0 } else { pass() }
                }
                WM_NCMOUSELEAVE => {
                    let mut p = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut p);
                    if !on_button(window, size, p) {
                        DefSubclassProc(window, WM_MOUSELEAVE, 0, 0);
                    }
                    pass()
                }
                _ => pass(),
            }
        }
    }

    const TASKBAR_LIST: GUID = GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);
    const TASKBAR_LIST_3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);
    const NO_PROGRESS: i32 = 0;

    /// The start of the interface's table, as `shobjidl_core.h` declares it.
    #[repr(C)]
    struct Table {
        unknown: [usize; 3],
        init: unsafe extern "system" fn(*mut c_void) -> HRESULT,
        tabs: [usize; 5],
        set_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> HRESULT,
        set_state: unsafe extern "system" fn(*mut c_void, HWND, i32) -> HRESULT,
    }

    thread_local! {
        /// Kept for the life of the thread, like the window it serves.
        static LIST: Cell<*mut c_void> = const { Cell::new(std::ptr::null_mut()) };
    }

    /// A bar on the window's taskbar button, or none.
    pub fn set_progress(window: isize, percent: Option<u32>) {
        unsafe {
            let mut list = LIST.get();
            if list.is_null() {
                // The window's own library has started COM on this thread.
                if CoCreateInstance(&TASKBAR_LIST, std::ptr::null_mut(), CLSCTX_INPROC_SERVER, &TASKBAR_LIST_3, &mut list) < 0 {
                    return;
                }
                LIST.set(list);
                ((**list.cast::<*const Table>()).init)(list);
            }
            let table = &**list.cast::<*const Table>();
            match percent {
                Some(done) => (table.set_value)(list, window as HWND, u64::from(done), 100),
                None => (table.set_state)(list, window as HWND, NO_PROGRESS),
            };
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_taskbar_takes_progress_and_its_end() {
            use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
            use windows_sys::Win32::UI::WindowsAndMessaging::GetDesktopWindow;
            unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
            let window = unsafe { GetDesktopWindow() } as isize;
            set_progress(window, Some(40));
            assert!(!LIST.get().is_null(), "the taskbar's interface was found");
            set_progress(window, None);
        }

        #[test]
        fn every_pointer_of_ours_loads() {
            for shape in [Pointer::Grab, Pointer::Grabbing, Pointer::Column, Pointer::Row, Pointer::ZoomIn] {
                assert_ne!(handle(shape), 0, "{shape:?}");
            }
        }

        #[test]
        fn the_second_button_from_the_right_is_the_one_and_not_its_top_edge() {
            let size = 46 << 16 | 36;
            assert!(covers(47.0, 20.0, size) && covers(92.0, 5.0, size));
            assert!(!covers(46.0, 20.0, size) && !covers(93.0, 20.0, size));
            assert!(!covers(60.0, 4.0, size) && !covers(60.0, 36.0, size));
            // A monitor left of or above the first one has negative places.
            let at = point(((-20i16 as u16 as isize) << 16) | (-300i16 as u16 as isize));
            assert_eq!((at.x, at.y), (-300, -20));
        }
    }
}
