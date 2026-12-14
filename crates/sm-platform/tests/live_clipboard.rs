//! Live clipboard round-trip against the real `wl-copy`/`wl-paste`.
//!
//! Ignored by default: it **mutates the user's clipboard**. Run manually
//! on a Wayland session with `wl-clipboard` installed:
//!
//! ```sh
//! cargo test -p sm-platform --test live_clipboard -- --ignored --nocapture
//! ```

use sm_domain::ClipboardPort;
use sm_platform::WlClipboard;

#[test]
#[ignore = "live: mutates user clipboard"]
fn live_wl_clipboard_text_roundtrip() {
    let clip = WlClipboard::with_std_runner();
    clip.set_text("skill-manager sm-platform live probe")
        .expect("wl-copy + wl-paste verified round-trip");
}

#[test]
#[ignore = "live: mutates user clipboard"]
fn live_wl_clipboard_png_roundtrip() {
    // Signature-valid payload; wl-copy treats typed clipboard data as
    // opaque bytes, which is exactly the mechanism under test.
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend_from_slice(b"sm-platform-live-probe");
    let clip = WlClipboard::with_std_runner();
    clip.set_image_png(&png)
        .expect("wl-copy --type image/png + wl-paste verified round-trip");
}
