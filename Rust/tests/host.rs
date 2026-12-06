//! The host, driven as the Swift side drives it: the runtime started on the main thread, windows
//! that are on no screen, the run loop turned by hand, and every frame's IOSurface read.
//!
//! Not a harness test: GPUI's tasks run on the main dispatch queue, so this owns `main`.

use std::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_void},
    ptr,
};

use nucleant_zed::{
    ffi::{
        nzed_runtime_start, nzed_window, nzed_window_create, nzed_window_destroy,
        nzed_window_frame, nzed_window_set_shown, nzed_window_set_size, nzed_zed_version,
    },
    root::CYCLE_COLORS,
    window::nzed_window_callbacks,
};

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceLock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetBaseAddress(surface: *mut c_void) -> *mut c_void;
    fn IOSurfaceGetBytesPerRow(surface: *mut c_void) -> usize;
    fn IOSurfaceGetWidth(surface: *mut c_void) -> usize;
    fn IOSurfaceGetHeight(surface: *mut c_void) -> usize;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
}

const IO_SURFACE_LOCK_READ_ONLY: u32 = 1;

const CONTENT_QUARTERS: i32 = 1;
const CONTENT_CYCLE: i32 = 2;

/// One frame as the host saw it: its size, and the colour (0xRRGGBB) at each of the points asked
/// for.
#[derive(Debug, Clone, PartialEq)]
struct Frame {
    width: u32,
    height: u32,
    surface_width: usize,
    surface_height: usize,
    colors: Vec<u32>,
}

/// What a window's callbacks write to.
struct Host {
    wanted: Cell<bool>,
    /// Where to read each frame, as fractions of its width and height.
    points: Vec<(f64, f64)>,
    frames: RefCell<Vec<Frame>>,
}

impl Host {
    fn new(points: &[(f64, f64)]) -> Box<Self> {
        Box::new(Self {
            wanted: Cell::new(false),
            points: points.to_vec(),
            frames: RefCell::new(Vec::new()),
        })
    }

    fn callbacks(&self) -> nzed_window_callbacks {
        nzed_window_callbacks {
            userdata: ptr::from_ref(self).cast_mut().cast(),
            frame_wanted: Some(frame_wanted),
            frame: Some(frame),
        }
    }
}

extern "C" fn frame_wanted(userdata: *mut c_void) {
    // SAFETY: `userdata` is the `Host` the window was made with, which outlives it.
    let host = unsafe { &*userdata.cast::<Host>() };
    host.wanted.set(true);
}

extern "C" fn frame(userdata: *mut c_void, surface: *mut c_void, width: u32, height: u32) {
    // SAFETY: as above.
    let host = unsafe { &*userdata.cast::<Host>() };
    // SAFETY: `surface` is the frame's IOSurface, valid for this call. It is BGRA8.
    let frame = unsafe {
        assert_eq!(
            IOSurfaceLock(surface, IO_SURFACE_LOCK_READ_ONLY, ptr::null_mut()),
            0
        );
        let base = IOSurfaceGetBaseAddress(surface).cast::<u8>();
        let bytes_per_row = IOSurfaceGetBytesPerRow(surface);
        let surface_width = IOSurfaceGetWidth(surface);
        let surface_height = IOSurfaceGetHeight(surface);
        let colors = host
            .points
            .iter()
            .map(|&(x, y)| {
                let column = ((surface_width as f64 * x) as usize).min(surface_width - 1);
                let row = ((surface_height as f64 * y) as usize).min(surface_height - 1);
                let pixel = base.add(row * bytes_per_row + column * 4);
                let (blue, green, red) = (*pixel, *pixel.add(1), *pixel.add(2));
                u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue)
            })
            .collect();
        IOSurfaceUnlock(surface, IO_SURFACE_LOCK_READ_ONLY, ptr::null_mut());
        Frame {
            width,
            height,
            surface_width,
            surface_height,
            colors,
        }
    };
    host.frames.borrow_mut().push(frame);
}

/// Turns the run loop, answering each wanted frame, until `host` has `count` frames.
fn frames(window: *mut nzed_window, host: &Host, count: usize) -> Vec<Frame> {
    for _ in 0..2000 {
        if host.frames.borrow().len() >= count {
            break;
        }
        // SAFETY: the main thread's run loop, in its default mode.
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.005, 0) };
        if host.wanted.replace(false) {
            // SAFETY: `window` is live.
            unsafe { nzed_window_frame(window) };
        }
    }
    let frames = host.frames.borrow().clone();
    assert!(
        frames.len() >= count,
        "{count} frames were expected and {} came",
        frames.len()
    );
    frames
}

fn close(first: u32, second: u32) -> bool {
    (0..3).all(|channel| {
        let shift = channel * 8;
        ((first >> shift) & 0xff).abs_diff((second >> shift) & 0xff) <= 2
    })
}

fn assert_colors(frame: &Frame, expected: &[u32]) {
    assert_eq!(frame.colors.len(), expected.len());
    for (found, expected) in frame.colors.iter().zip(expected) {
        assert!(
            close(*found, *expected),
            "{found:06x} where {expected:06x} was expected, in {frame:?}"
        );
    }
}

/// The middles of the four quarters: top left, top right, bottom left, bottom right.
const QUARTERS: [(f64, f64); 4] = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
const QUARTER_COLORS: [u32; 4] = [0xff0000, 0x00ff00, 0x0000ff, 0xffffff];

fn the_version_is_the_pinned_zed() {
    // SAFETY: a static, NUL-terminated string.
    let version = unsafe { CStr::from_ptr(nzed_zed_version()) };
    assert_eq!(version.to_str().unwrap(), "1.30.2");
}

fn a_window_draws_whole_frames_the_right_way_up() {
    let host = Host::new(&QUARTERS);
    // SAFETY: the callbacks' host outlives the window.
    let window = unsafe { nzed_window_create(200., 100., 2., CONTENT_QUARTERS, &host.callbacks()) };
    assert!(!window.is_null());

    let first = frames(window, &host, 1);
    assert_eq!((first[0].width, first[0].height), (400, 200));
    assert_eq!((first[0].surface_width, first[0].surface_height), (400, 200));
    assert_colors(&first[0], &QUARTER_COLORS);

    // A frame for every time the host shows the window again: more than the layer's pool holds.
    for count in 2..=10 {
        // SAFETY: `window` is live.
        unsafe {
            nzed_window_set_shown(window, 0);
            nzed_window_set_shown(window, 1);
        }
        let all = frames(window, &host, count);
        assert_eq!(all.len(), count, "one frame for one showing");
        assert_colors(&all[count - 1], &QUARTER_COLORS);
    }

    // SAFETY: `window` is live.
    unsafe { nzed_window_set_size(window, 320., 240., 1.) };
    let resized = frames(window, &host, 11);
    let last = resized.last().unwrap();
    assert_eq!((last.width, last.height), (320, 240));
    assert_eq!((last.surface_width, last.surface_height), (320, 240));
    assert_colors(last, &QUARTER_COLORS);

    // SAFETY: `window` is live, and not used after this.
    unsafe { nzed_window_destroy(window) };
    // What the window still had queued runs without it.
    // SAFETY: the main thread's run loop.
    unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, 0) };
    assert_eq!(host.frames.borrow().len(), resized.len());
}

fn no_frame_arrives_half_drawn() {
    // Corners and the middle: a frame caught mid-draw would not be one colour all over.
    let points = [(0.01, 0.01), (0.99, 0.01), (0.5, 0.5), (0.01, 0.99), (0.99, 0.99)];
    let host = Host::new(&points);
    // SAFETY: the callbacks' host outlives the window.
    let window = unsafe { nzed_window_create(300., 200., 2., CONTENT_CYCLE, &host.callbacks()) };
    assert!(!window.is_null());

    let all = frames(window, &host, 60);
    let mut previous = None;
    for (index, frame) in all.iter().enumerate() {
        let color = frame.colors[0];
        assert!(
            CYCLE_COLORS.iter().any(|known| close(color, *known)),
            "frame {index} is {color:06x}: {frame:?}"
        );
        assert_colors(frame, &[color; 5]);
        assert!(
            previous.is_none_or(|previous| !close(previous, color)),
            "frame {index} is the one before it again: {color:06x}"
        );
        previous = Some(color);
    }

    // SAFETY: `window` is live, and not used after this.
    unsafe { nzed_window_destroy(window) };
}

fn main() {
    // SAFETY: null callbacks are allowed.
    assert_eq!(unsafe { nzed_runtime_start(ptr::null()) }, 1);
    // Starting twice is starting once.
    // SAFETY: as above.
    assert_eq!(unsafe { nzed_runtime_start(ptr::null()) }, 1);

    let tests: [(&str, fn()); 3] = [
        ("the_version_is_the_pinned_zed", the_version_is_the_pinned_zed),
        (
            "a_window_draws_whole_frames_the_right_way_up",
            a_window_draws_whole_frames_the_right_way_up,
        ),
        ("no_frame_arrives_half_drawn", no_frame_arrives_half_drawn),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
}
