// SPDX-License-Identifier: GPL-3.0-or-later
use glyphfall_windows_tray_policy::{
    needs_picker_launch, DaemonTick, ItemKind, Mode, Route, Status, Tray, DEFAULT_MENU_ITEM,
};
use std::{cell::RefCell, io::{self, BufRead}, time::Duration};

fn decode(value: &str) -> Vec<u8> {
    if value == "-" {
        return Vec::new();
    }
    (0..value.len()).step_by(2).map(|i| u8::from_str_radix(&value[i..i+2], 16).unwrap()).collect()
}

fn formatted(text: &[u16]) -> String {
    text.iter().map(|x| format!("{x:04x}")).collect::<Vec<_>>().join("")
}

fn update(tray: &mut Tray, status: Status<'_>, trace: &RefCell<Vec<String>>) {
    // Explicit mock of the native converter: one input byte becomes one unit.
    // The production adapter must handle Windows' actual CP_UTF8 conversion.
    if tray.update(status, |bytes| bytes.iter().map(|&b| u16::from(b)).collect()) {
        trace.borrow_mut().push("refresh".into());
    }
}

fn main() {
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let f = line.split_ascii_whitespace().collect::<Vec<_>>();
        assert_eq!(f.len(), 10);
        let offline = f[0] == "1";
        let bytes = [decode(f[1]), decode(f[2]), decode(f[3])];
        let status = Status {
            reason: &bytes[0], host_error: &bytes[1], last_error: &bytes[2],
            manual_paused: f[4] == "1", paused: f[5] == "1",
            playlist_count: match f[6].parse().unwrap() { -999 => 0, count => count },
        };
        let notify_ok = f[9] == "1";
        let mut tray = Tray::new(if offline { Mode::PickerOnly } else { Mode::Daemon });
        let trace = RefCell::new(vec![format!("tip:{}", formatted(&tray.shell_tooltip()))]);
        update(&mut tray, status, &trace);
        trace.borrow_mut().push(format!("tip:{}", formatted(&tray.shell_tooltip())));
        for (pass, field) in f[7..9].iter().enumerate() {
            let menu = tray.menu();
            for item in &menu.items {
                let flags = match item.kind {
                    ItemKind::DisabledLabel => 2, ItemKind::Enabled => 0,
                    ItemKind::Grayed => 1, ItemKind::Separator => 2048,
                };
                trace.borrow_mut().push(format!("item:{}:{flags}:{}", item.id, formatted(&item.text)));
            }
            trace.borrow_mut().push(format!("default:{DEFAULT_MENU_ITEM}"));
            if pass == 0 {
                update(&mut tray, Status {manual_paused:!status.manual_paused, ..status}, &trace);
            }
            match menu.route(field.parse().unwrap()) {
                Route::None => {}
                Route::OpenPicker => {
                    trace.borrow_mut().push("notify:show:0".into());
                    if needs_picker_launch(notify_ok) {
                        trace.borrow_mut().push("launch".into());
                    }
                }
                Route::Queue {command, close_picker} => {
                    if let Some(wait) = close_picker {
                        trace.borrow_mut().push(format!("notify:exit:{}", u8::from(wait)));
                    }
                    tray.enqueue(command);
                    trace.borrow_mut().push("wake".into());
                }
            }
        }
        let mut ticker = DaemonTick::default();
        for samples in [&[0,10][..], &[509][..], &[510,600][..], &[1099][..], &[1100,1200][..]] {
            trace.borrow_mut().push("tick".into());
            let mut samples = samples.iter();
            ticker.run(&mut tray, || Duration::from_millis(*samples.next().unwrap()),
                |action| trace.borrow_mut().push(format!("apply:{action}")),
                |tray| {
                    trace.borrow_mut().push("status".into());
                    update(tray, status, &trace);
                });
            assert!(samples.next().is_none());
        }
        println!("{}", trace.into_inner().join("|"));
    }
}
