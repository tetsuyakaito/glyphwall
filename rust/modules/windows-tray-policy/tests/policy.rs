// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_tray_policy::*;
use std::{cell::{Cell, RefCell}, time::Duration};

fn utf(bytes: &[u8]) -> Vec<u16> {
    String::from_utf8_lossy(bytes).encode_utf16().collect()
}

fn labels(tray: &Tray) -> Vec<(u32, ItemKind, String)> {
    tray.menu().items.into_iter().map(|x| (x.id, x.kind, String::from_utf16(&x.text).unwrap())).collect()
}

#[test]
fn automatic_pause_does_not_change_manual_action() {
    let mut tray = Tray::new(Mode::Daemon);
    assert!(tray.update(Status { paused: true, playlist_count: 1, ..Status::default() }, utf));
    let label = labels(&tray);
    assert_eq!(label[0].2, "Glyphfall · Paused");
    assert_eq!(label[2].1, ItemKind::Grayed);
    assert_eq!(label[4].2, "Pause");
    assert_eq!(tray.menu().route(4), Route::Queue {command:"pause", close_picker:None});
    let before = tray.menu();
    assert!(!tray.update(Status { paused:true, manual_paused:true, playlist_count:2, ..Status::default() }, utf));
    assert_eq!(labels(&tray)[2].1, ItemKind::Enabled);
    assert_eq!(labels(&tray)[4].2, "Resume");
    assert_eq!(tray.menu().route(4), Route::Queue {command:"resume", close_picker:None});
    assert_eq!(before.route(4), Route::Queue {command:"pause", close_picker:None});
}

#[test]
fn host_error_takes_priority_and_retry_is_only_for_host() {
    let mut tray = Tray::new(Mode::Daemon);
    tray.update(Status { reason:b"On battery", last_error:b"load", ..Status::default() }, utf);
    assert_eq!(labels(&tray)[0].2, "Glyphfall · On battery · load");
    assert!(!labels(&tray).iter().any(|x| x.0 == 5));
    tray.update(Status { reason:b"On battery", host_error:b"attach", last_error:b"load", ..Status::default() }, utf);
    assert_eq!(labels(&tray)[0].2, "Glyphfall · On battery · attach");
    assert_eq!(labels(&tray)[5].2, "Retry desktop attachment");
}

#[test]
fn picker_menu_does_not_wait_on_itself() {
    let mut tray = Tray::new(Mode::PickerOnly);
    assert_eq!(String::from_utf16(&tray.shell_tooltip()).unwrap(), "Glyphfall");
    tray.update(Status { reason:b"On battery", manual_paused:true, host_error:b"error", playlist_count:3, ..Status::default() }, utf);
    assert_eq!(labels(&tray).iter().map(|x| x.0).collect::<Vec<_>>(), [0,1,0,6]);
    assert_eq!(labels(&tray)[0].2, "Glyphfall · Picker only · error");
    assert_eq!(tray.menu().route(6), Route::Queue {command:"stop", close_picker:Some(false)});
    assert_eq!(Tray::new(Mode::Daemon).menu().route(6), Route::Queue {command:"stop", close_picker:Some(true)});
    assert_eq!(tray.menu().route(1), Route::OpenPicker);
    assert_eq!(tray.menu().route(0), Route::None);
    assert!(needs_picker_launch(false));
    assert!(!needs_picker_launch(true));
    for minimized in [true, false] {
        for online in [true, false] {
            for exists in [true, false] {
                assert_eq!(picker_fallback(minimized, online, exists),
                    if minimized && !online && !exists { PickerFallback::Create }
                    else if (!minimized || online) && exists { PickerFallback::Drop }
                    else { PickerFallback::Keep });
            }
        }
    }
}

#[test]
fn caps_converter_input_and_native_copy_output_separately() {
    let mut tray = Tray::new(Mode::Daemon);
    let mut input = vec![b'x'; 127];
    input.extend_from_slice("é".as_bytes());
    let mut got = vec![];
    tray.update(Status { reason:&input, last_error:&input, ..Status::default() }, |bytes| {
        got.push(bytes.to_vec());
        utf(bytes)
    });
    assert_eq!(got, vec![input[..128].to_vec(), input[..128].to_vec()]);
    assert_eq!(tray.shell_tooltip().len(), 127);
    tray.update(Status { reason:b"test\0hidden", ..Status::default() }, utf);
    assert_eq!(String::from_utf16(&tray.shell_tooltip()).unwrap(), "Glyphfall · test");
    assert_eq!(labels(&tray)[0].2, "Glyphfall · test");
}

#[test]
fn tick_is_fifo_and_uses_fresh_clock_after_publish() {
    let mut tray = Tray::new(Mode::Daemon);
    tray.enqueue("next");
    tray.enqueue("");
    tray.enqueue("pause");
    let mut ticker = DaemonTick::default();
    let events = RefCell::new(vec![]);
    let count = Cell::new(0);
    let mut step = |samples: &[u64]| {
        let mut samples = samples.iter();
        ticker.run(&mut tray, || {
            count.set(count.get()+1);
            Duration::from_millis(*samples.next().unwrap())
        }, |action| events.borrow_mut().push(action),
        |_| events.borrow_mut().push("publish"));
        assert!(samples.next().is_none());
    };
    step(&[0,18]);
    step(&[500]);
    step(&[518,550]);
    assert_eq!(events.into_inner(), ["next","publish","pause","publish"]);
    assert_eq!(count.get(), 5);
}
