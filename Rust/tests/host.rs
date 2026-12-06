//! The host, driven as the Swift side drives it: the runtime started on the main thread, windows
//! that are on no screen, the run loop turned by hand, and every frame's IOSurface read.
//!
//! Not a harness test: GPUI's tasks run on the main dispatch queue, so this owns `main`.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    ffi::{CStr, CString, c_char, c_void},
    ptr,
};

use nucleant_zed::{
    ffi::{
        nzed_document_copy_language, nzed_document_copy_text, nzed_document_create,
        nzed_document_select, nzed_document_selection, nzed_document_set_text, nzed_document_show,
        nzed_runtime_start, nzed_string_free, nzed_window, nzed_window_create, nzed_window_destroy,
        nzed_window_frame, nzed_window_key_down, nzed_window_mouse_down, nzed_window_mouse_move,
        nzed_window_mouse_up, nzed_window_scroll, nzed_window_set_active, nzed_window_set_dark,
        nzed_window_set_shown, nzed_window_set_size, nzed_zed_version,
    },
    platform::nzed_runtime_callbacks,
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

const CONTENT_EDITOR: i32 = 0;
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
    /// Every pixel, as 0xRRGGBB, top row first: kept when the host was asked to.
    pixels: Vec<u32>,
}

impl Frame {
    /// The different colours in the rows `rows`, a fraction of the height each end.
    fn colors_in_rows(&self, rows: std::ops::Range<f64>) -> BTreeSet<u32> {
        let first = (self.surface_height as f64 * rows.start) as usize;
        let last = ((self.surface_height as f64 * rows.end) as usize).min(self.surface_height);
        self.pixels[first * self.surface_width..last * self.surface_width]
            .iter()
            .copied()
            .collect()
    }
}

impl Frame {
    /// Writes the frame as `<NZED_DUMP>/<name>.bmp`, when that variable names a folder: for
    /// looking at what a test saw.
    fn dump(&self, name: &str) {
        let Some(folder) = std::env::var_os("NZED_DUMP") else {
            return;
        };
        let (width, height) = (self.surface_width as u32, self.surface_height as u32);
        let mut bytes = Vec::with_capacity(54 + self.pixels.len() * 4);
        bytes.extend_from_slice(b"BM");
        bytes.extend_from_slice(&(54 + width * height * 4).to_le_bytes());
        bytes.extend_from_slice(&[0; 4]);
        bytes.extend_from_slice(&54u32.to_le_bytes());
        bytes.extend_from_slice(&40u32.to_le_bytes());
        bytes.extend_from_slice(&(width as i32).to_le_bytes());
        // Negative: top row first.
        bytes.extend_from_slice(&(-(height as i32)).to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&32u16.to_le_bytes());
        bytes.extend_from_slice(&[0; 24]);
        for pixel in &self.pixels {
            bytes.extend_from_slice(&(pixel | 0xff00_0000).to_le_bytes());
        }
        let path = std::path::Path::new(&folder).join(format!("{name}.bmp"));
        std::fs::write(path, bytes).expect("the dump folder can be written to");
    }
}

/// What a window told its host about its documents.
#[derive(Debug, Clone, PartialEq)]
enum Told {
    Changed {
        document: u64,
        version: u64,
    },
    Selection {
        document: u64,
        head: (u32, u32),
        anchor: (u32, u32),
    },
    Language {
        document: u64,
        language: String,
    },
}

/// What a window's callbacks write to.
struct Host {
    wanted: Cell<bool>,
    /// Where to read each frame, as fractions of its width and height.
    points: Vec<(f64, f64)>,
    frames: RefCell<Vec<Frame>>,
    /// Keep every pixel of every frame.
    keeps_pixels: bool,
    told: RefCell<Vec<Told>>,
}

impl Host {
    fn new(points: &[(f64, f64)]) -> Box<Self> {
        Box::new(Self {
            wanted: Cell::new(false),
            points: points.to_vec(),
            frames: RefCell::new(Vec::new()),
            keeps_pixels: false,
            told: RefCell::new(Vec::new()),
        })
    }

    fn keeping_pixels() -> Box<Self> {
        let mut host = Self::new(&[]);
        host.keeps_pixels = true;
        host
    }

    fn callbacks(&self) -> nzed_window_callbacks {
        nzed_window_callbacks {
            userdata: ptr::from_ref(self).cast_mut().cast(),
            frame_wanted: Some(frame_wanted),
            frame: Some(frame),
            document_changed: Some(document_changed),
            selection_changed: Some(selection_changed),
            language_changed: Some(language_changed),
        }
    }
}

extern "C" fn frame_wanted(userdata: *mut c_void) {
    // SAFETY: `userdata` is the `Host` the window was made with, which outlives it.
    let host = unsafe { &*userdata.cast::<Host>() };
    host.wanted.set(true);
}

extern "C" fn document_changed(userdata: *mut c_void, document: u64, version: u64) {
    // SAFETY: `userdata` is the `Host` the window was made with, which outlives it.
    let host = unsafe { &*userdata.cast::<Host>() };
    host.told
        .borrow_mut()
        .push(Told::Changed { document, version });
}

extern "C" fn selection_changed(
    userdata: *mut c_void,
    document: u64,
    line: u32,
    column: u32,
    anchor_line: u32,
    anchor_column: u32,
) {
    // SAFETY: as above.
    let host = unsafe { &*userdata.cast::<Host>() };
    host.told.borrow_mut().push(Told::Selection {
        document,
        head: (line, column),
        anchor: (anchor_line, anchor_column),
    });
}

extern "C" fn language_changed(userdata: *mut c_void, document: u64, language: *const c_char) {
    // SAFETY: as above, and `language` is a NUL-terminated string for this call.
    let (host, language) = unsafe {
        (
            &*userdata.cast::<Host>(),
            CStr::from_ptr(language).to_string_lossy().into_owned(),
        )
    };
    host.told
        .borrow_mut()
        .push(Told::Language { document, language });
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
        let mut pixels = Vec::new();
        if host.keeps_pixels {
            pixels.reserve(surface_width * surface_height);
            for row in 0..surface_height {
                for column in 0..surface_width {
                    let pixel = base.add(row * bytes_per_row + column * 4);
                    let (blue, green, red) = (*pixel, *pixel.add(1), *pixel.add(2));
                    pixels.push(u32::from(red) << 16 | u32::from(green) << 8 | u32::from(blue));
                }
            }
        }
        IOSurfaceUnlock(surface, IO_SURFACE_LOCK_READ_ONLY, ptr::null_mut());
        Frame {
            width,
            height,
            surface_width,
            surface_height,
            colors,
            pixels,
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

/// Turns the run loop, answering wanted frames, until `done` says so. Panics after ten seconds.
fn turn_until(window: *mut nzed_window, host: &Host, what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..2000 {
        if done() {
            return;
        }
        // SAFETY: the main thread's run loop, in its default mode.
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.005, 0) };
        if host.wanted.replace(false) {
            // SAFETY: `window` is live.
            unsafe { nzed_window_frame(window) };
        }
    }
    panic!("waited ten seconds for {what}");
}

/// Turns the run loop for `seconds`, answering wanted frames.
fn turn_for(window: *mut nzed_window, host: &Host, seconds: f64) {
    let turns = (seconds / 0.005).ceil() as usize;
    let mut turned = 0;
    turn_until(window, host, "time to pass", || {
        turned += 1;
        turned > turns
    });
}

fn text_of(window: *mut nzed_window, document: u64) -> String {
    // SAFETY: `window` is live; the string is ours to free.
    unsafe {
        let text = nzed_document_copy_text(window, document);
        assert!(!text.is_null());
        let owned = CStr::from_ptr(text).to_str().unwrap().to_owned();
        nzed_string_free(text);
        owned
    }
}

fn language_of(window: *mut nzed_window, document: u64) -> Option<String> {
    // SAFETY: `window` is live; the string is ours to free.
    unsafe {
        let language = nzed_document_copy_language(window, document);
        if language.is_null() {
            return None;
        }
        let owned = CStr::from_ptr(language).to_str().unwrap().to_owned();
        nzed_string_free(language);
        Some(owned)
    }
}

fn selection_of(window: *mut nzed_window, document: u64) -> ((u32, u32), (u32, u32)) {
    let (mut line, mut column, mut anchor_line, mut anchor_column) = (0, 0, 0, 0);
    // SAFETY: `window` is live, and the four results are ours.
    let found = unsafe {
        nzed_document_selection(
            window,
            document,
            &mut line,
            &mut column,
            &mut anchor_line,
            &mut anchor_column,
        )
    };
    assert_eq!(found, 1);
    ((line, column), (anchor_line, anchor_column))
}

const SHIFT: u32 = 1;
const COMMAND: u32 = 8;

/// Presses a key: its name, and what it types.
fn key(window: *mut nzed_window, name: &str, typed: Option<&str>, modifiers: u32) -> bool {
    let name = CString::new(name).unwrap();
    let typed = typed.map(|typed| CString::new(typed).unwrap());
    // SAFETY: `window` is live, and the strings outlive the call.
    unsafe {
        nzed_window_key_down(
            window,
            name.as_ptr(),
            typed.as_ref().map_or(ptr::null(), |typed| typed.as_ptr()),
            modifiers,
            0,
        ) != 0
    }
}

/// Types `text`, a key a character.
fn type_text(window: *mut nzed_window, text: &str) {
    for character in text.chars() {
        let typed = character.to_string();
        let (name, modifiers) = match character {
            ' ' => ("space".to_owned(), 0),
            upper if upper.is_ascii_uppercase() => (upper.to_ascii_lowercase().to_string(), SHIFT),
            other => (other.to_string(), 0),
        };
        assert!(
            key(window, &name, Some(&typed), modifiers),
            "nothing took the key {name:?}"
        );
    }
}

fn open_editor(
    host: &Host,
    text: &str,
    language: Option<&str>,
    name: Option<&str>,
) -> (*mut nzed_window, u64) {
    // SAFETY: the callbacks' host outlives the window.
    let window = unsafe { nzed_window_create(480., 320., 1., CONTENT_EDITOR, &host.callbacks()) };
    assert!(!window.is_null());
    let text = CString::new(text).unwrap();
    let language = language.map(|language| CString::new(language).unwrap());
    let name = name.map(|name| CString::new(name).unwrap());
    // SAFETY: `window` is live, and the strings outlive the call.
    let document = unsafe {
        nzed_window_set_active(window, 1);
        nzed_document_create(
            window,
            text.as_ptr(),
            language
                .as_ref()
                .map_or(ptr::null(), |language| language.as_ptr()),
            name.as_ref().map_or(ptr::null(), |name| name.as_ptr()),
        )
    };
    assert_ne!(document, 0);
    (window, document)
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
    assert_eq!(
        (first[0].surface_width, first[0].surface_height),
        (400, 200)
    );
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
    let points = [
        (0.01, 0.01),
        (0.99, 0.01),
        (0.5, 0.5),
        (0.01, 0.99),
        (0.99, 0.99),
    ];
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

const PYTHON: &str = "def f():\n    return 1\n";

fn an_editor_shows_text_in_its_language() {
    let host = Host::keeping_pixels();
    let (window, document) = open_editor(&host, PYTHON, Some("Python"), None);
    assert_eq!(text_of(window, document), PYTHON);

    // The grammar is loaded on first use.
    turn_until(window, &host, "the document to be Python", || {
        language_of(window, document).as_deref() == Some("Python")
    });
    // The host hears of it, a turn of the run loop later.
    turn_until(window, &host, "the host to hear of the language", || {
        host.told.borrow().contains(&Told::Language {
            document,
            language: "Python".into(),
        })
    });
    // And the buffer parsed and drawn with it.
    turn_for(window, &host, 0.5);

    let frame = host.frames.borrow().last().cloned().expect("a frame");
    frame.dump("python-dark");
    assert_eq!((frame.surface_width, frame.surface_height), (480, 320));
    // Dark, as the window says it is, with text on it: a background that most of the frame
    // is, and other colours in the rows the two lines are in.
    let background = frame.pixels[frame.pixels.len() - 1];
    let dark = (0..3).all(|channel| (background >> (channel * 8)) & 0xff < 0x60);
    assert!(dark, "the background is {background:06x}");
    let text_rows = frame.colors_in_rows(0.0..0.2);
    assert!(
        text_rows.len() > 20,
        "{} colours where the text is",
        text_rows.len()
    );
    // Below the text there is the background, the gutter and the scrollbar: few colours.
    let empty_rows = frame.colors_in_rows(0.6..0.9);
    assert!(
        empty_rows.len() < 12,
        "{} colours where there is no text",
        empty_rows.len()
    );

    // Syntax colours: `def` and `return` are keywords, `1` a number, `f` a function. As plain
    // text the two lines are one colour and its blends with the background, and blends are
    // greys of one hue; coloured, there are several hues. Count pixels that are clearly not
    // grey.
    let colored = |frame: &Frame| {
        frame
            .colors_in_rows(0.0..0.2)
            .into_iter()
            .filter(|color| {
                let (red, green, blue) = ((color >> 16) & 0xff, (color >> 8) & 0xff, color & 0xff);
                red.max(green).max(blue) - red.min(green).min(blue) > 60
            })
            .count()
    };
    let as_python = colored(&frame);

    // The same text as plain text.
    let plain_host = Host::keeping_pixels();
    let (plain_window, _) = open_editor(&plain_host, PYTHON, None, None);
    turn_for(plain_window, &plain_host, 0.5);
    let plain_frame = plain_host.frames.borrow().last().cloned().expect("a frame");
    let as_plain = colored(&plain_frame);
    assert!(
        as_python > as_plain + 5,
        "{as_python} strong colours as Python, {as_plain} as plain text"
    );

    // A second language, found from a file name.
    let rust_host = Host::keeping_pixels();
    let (rust_window, rust_document) = open_editor(
        &rust_host,
        "fn main() {\n    let x = 1;\n}\n",
        None,
        Some("main.rs"),
    );
    turn_until(rust_window, &rust_host, "the document to be Rust", || {
        language_of(rust_window, rust_document).as_deref() == Some("Rust")
    });

    // Light when the window is.
    // SAFETY: `window` is live.
    unsafe { nzed_window_set_dark(window, 0) };
    turn_for(window, &host, 0.3);
    let light = host.frames.borrow().last().cloned().expect("a frame");
    light.dump("python-light");
    let light_background = light.pixels[light.pixels.len() - 1];
    assert!(
        (0..3).all(|channel| (light_background >> (channel * 8)) & 0xff > 0xa0),
        "the light background is {light_background:06x}"
    );
    // SAFETY: `window` is live.
    unsafe { nzed_window_set_dark(window, 1) };

    // SAFETY: the windows are live, and not used after this.
    unsafe {
        nzed_window_destroy(window);
        nzed_window_destroy(plain_window);
        nzed_window_destroy(rust_window);
    }
}

fn typing_and_keys_reach_the_buffer() {
    let host = Host::keeping_pixels();
    let (window, document) = open_editor(&host, "", None, None);
    turn_for(window, &host, 0.1);

    type_text(window, "abc");
    assert_eq!(text_of(window, document), "abc");
    type_text(window, " De");
    assert_eq!(text_of(window, document), "abc De");

    // Keys that are bound do what they are bound to.
    assert!(key(window, "enter", None, 0));
    assert_eq!(text_of(window, document), "abc De\n");
    assert!(key(window, "tab", None, 0));
    assert_eq!(text_of(window, document), "abc De\n    ");
    assert!(key(window, "backspace", None, 0));
    assert_eq!(text_of(window, document), "abc De\n");
    type_text(window, "x");
    assert!(key(window, "left", None, 0));
    // Edits close together in time are undone together. This one is on its own.
    turn_for(window, &host, 0.5);
    type_text(window, "y");
    assert_eq!(text_of(window, document), "abc De\nyx");
    assert_eq!(selection_of(window, document), ((2, 2), (2, 2)));

    // Undo, and redo.
    assert!(key(window, "z", None, COMMAND));
    assert_eq!(text_of(window, document), "abc De\nx");
    assert!(key(window, "z", None, COMMAND | SHIFT));
    assert_eq!(text_of(window, document), "abc De\nyx");

    // The host heard of each edit, with a version that only rises, and of the caret.
    turn_for(window, &host, 0.05);
    let told = host.told.borrow().clone();
    let versions: Vec<u64> = told
        .iter()
        .filter_map(|told| match told {
            Told::Changed { version, .. } => Some(*version),
            _ => None,
        })
        .collect();
    assert!(versions.len() >= 10, "{versions:?}");
    assert!(
        versions.windows(2).all(|pair| pair[0] < pair[1]),
        "{versions:?}"
    );
    assert!(told.contains(&Told::Selection {
        document,
        head: (2, 2),
        anchor: (2, 2)
    }));

    // Select all, copy, go to the end, paste: the text is there twice.
    assert!(key(window, "a", None, COMMAND));
    assert_eq!(selection_of(window, document), ((2, 3), (1, 1)));
    assert!(key(window, "c", None, COMMAND));
    assert_eq!(
        CLIPBOARD.with(|clipboard| clipboard.borrow().clone()),
        "abc De\nyx"
    );
    assert!(key(window, "down", None, COMMAND));
    assert_eq!(selection_of(window, document), ((2, 3), (2, 3)));
    assert!(key(window, "v", None, COMMAND));
    assert_eq!(text_of(window, document), "abc De\nyxabc De\nyx");

    // What another app copied is pasted too.
    CLIPBOARD.with(|clipboard| *clipboard.borrow_mut() = "!".into());
    assert!(key(window, "v", None, COMMAND));
    assert_eq!(text_of(window, document), "abc De\nyxabc De\nyx!");

    // A key nothing is bound to, that types nothing, is nobody's.
    assert!(!key(window, "f13", None, 0));

    // SAFETY: `window` is live, and not used after this.
    unsafe { nzed_window_destroy(window) };
}

fn the_pointer_selects_and_scrolls() {
    let host = Host::keeping_pixels();
    let lines: String = (1..=200)
        .map(|line| format!("line number {line}\n"))
        .collect();
    let (window, document) = open_editor(&host, &lines, None, None);
    turn_for(window, &host, 0.2);
    let first = host.frames.borrow().last().cloned().expect("a frame");

    // Where the text is: right of the gutter, a line every so many points. Found by pressing
    // and asking where the caret went, so the test holds whatever the font's size.
    let press = |x: f64, y: f64, count: i32| {
        // SAFETY: `window` is live.
        unsafe {
            nzed_window_mouse_move(window, x, y, 0, 0);
            nzed_window_mouse_down(window, x, y, 0, count);
            nzed_window_mouse_up(window, x, y, 0, count);
        }
    };
    press(300., 8., 1);
    let ((line, column), anchor) = selection_of(window, document);
    assert_eq!(line, 1);
    assert_eq!((line, column), anchor, "a press selects nothing");
    assert!(
        column > 5,
        "a press far to the right is late in the line: column {column}"
    );

    // The height of a line: the first y that is in line 2.
    let line_height = (8..80)
        .map(f64::from)
        .find(|&y| {
            press(300., y, 1);
            selection_of(window, document).0.0 == 2
        })
        .expect("a second line within 80 points");
    assert!(
        (12. ..40.).contains(&line_height),
        "line height {line_height}"
    );

    // A press, a drag and a release select what is between.
    let y = line_height * 2.5;
    // SAFETY: `window` is live.
    unsafe {
        nzed_window_mouse_move(window, 100., y, 0, 0);
        nzed_window_mouse_down(window, 100., y, 0, 1);
        nzed_window_mouse_move(window, 140., y, 0, 1);
        nzed_window_mouse_move(window, 300., y + line_height, 0, 1);
        nzed_window_mouse_up(window, 300., y + line_height, 0, 1);
    }
    let ((line, column), (anchor_line, anchor_column)) = selection_of(window, document);
    assert_eq!((line, anchor_line), (4, 3));
    assert!(
        column > anchor_column,
        "from column {anchor_column} to column {column}"
    );

    // A double press selects a word: "number", in "line number 3".
    let word_x = (60..300)
        .step_by(4)
        .map(f64::from)
        .find(|&x| {
            press(x, y, 1);
            selection_of(window, document).0 == (3, 8)
        })
        .expect("a place in the middle of the second word");
    press(word_x, y, 1);
    press(word_x, y, 2);
    assert_eq!(selection_of(window, document), ((3, 12), (3, 6)));

    // The wheel moves the page.
    turn_for(window, &host, 0.1);
    let before = host.frames.borrow().last().cloned().expect("a frame");
    // SAFETY: `window` is live.
    unsafe { nzed_window_scroll(window, 200., 100., 0., -line_height * 20., 0) };
    turn_for(window, &host, 0.2);
    let after = host.frames.borrow().last().cloned().expect("a frame");
    after.dump("scrolled");
    assert_ne!(before.pixels, after.pixels, "scrolling changed nothing");
    assert_ne!(first.pixels, after.pixels);
    // And a press now lands twenty lines further down.
    press(300., 8., 1);
    assert_eq!(selection_of(window, document).0.0, 21);

    // SAFETY: `window` is live, and not used after this.
    unsafe { nzed_window_destroy(window) };
}

thread_local! {
    /// The system's clipboard, for this test.
    static CLIPBOARD: RefCell<String> = const { RefCell::new(String::new()) };
}

extern "C" fn write_clipboard(_: *mut c_void, text: *const c_char) {
    // SAFETY: a NUL-terminated string for this call.
    let text = unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned();
    CLIPBOARD.with(|clipboard| *clipboard.borrow_mut() = text);
}

extern "C" fn read_clipboard(_: *mut c_void) -> *mut c_char {
    unsafe extern "C" {
        fn strdup(text: *const c_char) -> *mut c_char;
    }
    let text = CString::new(CLIPBOARD.with(|clipboard| clipboard.borrow().clone())).unwrap();
    // SAFETY: a NUL-terminated string. The library frees the copy.
    unsafe { strdup(text.as_ptr()) }
}

/// Warnings and errors, Zed's and ours, on stderr.
struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            eprintln!(
                "[{}] {}: {}",
                record.level(),
                record.target(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

fn main() {
    log::set_logger(&Stderr).ok();
    log::set_max_level(log::LevelFilter::Warn);

    let callbacks = nzed_runtime_callbacks {
        userdata: ptr::null_mut(),
        set_cursor: None,
        open_url: None,
        write_clipboard: Some(write_clipboard),
        read_clipboard: Some(read_clipboard),
    };
    // SAFETY: the callbacks are static functions.
    assert_eq!(unsafe { nzed_runtime_start(&callbacks) }, 1);
    // Starting twice is starting once.
    // SAFETY: null callbacks are allowed.
    assert_eq!(unsafe { nzed_runtime_start(ptr::null()) }, 1);

    let tests: [(&str, fn()); 6] = [
        (
            "the_version_is_the_pinned_zed",
            the_version_is_the_pinned_zed,
        ),
        (
            "a_window_draws_whole_frames_the_right_way_up",
            a_window_draws_whole_frames_the_right_way_up,
        ),
        ("no_frame_arrives_half_drawn", no_frame_arrives_half_drawn),
        (
            "an_editor_shows_text_in_its_language",
            an_editor_shows_text_in_its_language,
        ),
        (
            "typing_and_keys_reach_the_buffer",
            typing_and_keys_reach_the_buffer,
        ),
        (
            "the_pointer_selects_and_scrolls",
            the_pointer_selects_and_scrolls,
        ),
    ];
    for (name, test) in tests {
        test();
        println!("test {name} ... ok");
    }
}
