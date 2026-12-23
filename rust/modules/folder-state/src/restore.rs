// SPDX-License-Identifier: GPL-3.0-or-later
//! The restore policy accepts observations, not platform path strings.

use core::ffi::c_void;

pub fn can_start(restore: bool, already_has_folder: bool, count: i32) -> bool {
    restore && !already_has_folder && count == 0
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Candidate {
    Recent = 1,
    Playing = 2,
    Saved = 3,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    None = 0,
    Recent = 1,
    Playing = 2,
    Saved = 3,
    RecentWithPlayingSelection = 4,
}

pub fn choose(
    same_recent_and_playing_folder: bool,
    playing_has_selection: bool,
    mut available: impl FnMut(Candidate) -> bool,
) -> Decision {
    if available(Candidate::Recent) {
        return if same_recent_and_playing_folder && playing_has_selection {
            Decision::RecentWithPlayingSelection
        } else {
            Decision::Recent
        };
    }
    if available(Candidate::Playing) {
        return Decision::Playing;
    }
    if available(Candidate::Saved) {
        return Decision::Saved;
    }
    Decision::None
}

#[no_mangle]
pub extern "C" fn gf_folder_restore_can_start(
    restore: u8,
    already_has_folder: u8,
    count: i32,
) -> u8 {
    can_start(restore != 0, already_has_folder != 0, count).into()
}

type Availability = unsafe extern "C" fn(*mut c_void, u8) -> u8;

/// Run the acceptability callback synchronously; never retain the callback or context.
///
/// # Safety
/// When passed, the callback must be callable with this context for the entire call.
/// It may only return normally and will receive only the three Candidate codes.
#[no_mangle]
pub unsafe extern "C" fn gf_folder_restore_choose(
    same_recent_and_playing_folder: u8,
    playing_has_selection: u8,
    available: Option<Availability>,
    context: *mut c_void,
) -> u8 {
    let Some(available) = available else {
        return Decision::None as u8;
    };
    choose(
        same_recent_and_playing_folder != 0,
        playing_has_selection != 0,
        |candidate| unsafe { available(context, candidate as u8) != 0 },
    ) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guard_checks_restore_and_user_choice() {
        for restore in [false, true] {
            for has_folder in [false, true] {
                for count in [-1, 0, 1, i32::MAX] {
                    assert_eq!(
                        gf_folder_restore_can_start(restore.into(), has_folder.into(), count),
                        u8::from(restore && !has_folder && count == 0),
                    );
                }
            }
        }
    }

    unsafe extern "C" fn availability(context: *mut c_void, candidate: u8) -> u8 {
        let (available_mask, visited) = unsafe { &mut *context.cast::<(u8, Vec<u8>)>() };
        visited.push(candidate);
        ((*available_mask) >> (candidate - 1)) & 1
    }

    #[test]
    fn abi_matches_priority_override_and_short_circuit() {
        for mask in 0..8_u8 {
            for same in 0..=1 {
                for selected in 0..=1 {
                    let mut context = (mask, Vec::new());
                    let actual = unsafe {
                        gf_folder_restore_choose(
                            same,
                            selected,
                            Some(availability),
                            (&mut context as *mut (u8, Vec<u8>)).cast(),
                        )
                    };
                    let first_available = [1_u8, 2, 3]
                        .into_iter()
                        .find(|i| mask & (1 << (i - 1)) != 0)
                        .unwrap_or(0);
                    let expected = if first_available == 1 && same != 0 && selected != 0 {
                        4
                    } else {
                        first_available
                    };
                    assert_eq!(actual, expected);
                    let traversed = if first_available == 0 { 3 } else { first_available };
                    assert_eq!(context.1, (1..=traversed).collect::<Vec<_>>());
                }
            }
        }
        assert_eq!(unsafe { gf_folder_restore_choose(1, 1, None, core::ptr::null_mut()) }, 0);
    }
}
