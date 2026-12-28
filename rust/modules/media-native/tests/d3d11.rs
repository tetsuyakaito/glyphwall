// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(all(windows, feature = "experimental-d3d11"))]

use glyphfall_media_native::{d3d11, open};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

#[test]
fn cancelled_before_device_creation() {
    let stopped = Arc::new(AtomicBool::new(true));
    assert_eq!(
        d3d11::Decoder::open("absent.mp4".as_ref(), stopped)
            .err()
            .as_deref(),
        Some("Playback stopped")
    );
}

#[test]
#[ignore = "requires GLYPHFALL_FIXTURES"]
fn unsupported_still_remains_available_in_software() {
    let path = PathBuf::from(std::env::var_os("GLYPHFALL_FIXTURES").unwrap()).join("landscape.png");
    assert!(d3d11::Decoder::open(&path, Arc::new(AtomicBool::new(false))).is_err());
    assert!(open(&path).unwrap().still());
}

#[test]
#[ignore = "requires D3D11VA and GLYPHFALL_QHD_FIXTURE (8s 1440p30 H.264)"]
fn qhd_surface_parity_rewind_and_cancel() {
    let path = PathBuf::from(std::env::var_os("GLYPHFALL_QHD_FIXTURE").unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let mut gpu = d3d11::Decoder::open(&path, stop.clone()).unwrap();
    assert_eq!(gpu.next_surface().unwrap().unwrap().size, (2560, 1440));
    stop.store(true, Ordering::SeqCst);
    assert!(gpu.next_surface().is_err());
    drop(gpu);
    assert_eq!(d3d11::verify(&path, 2).unwrap(), 480);
}
