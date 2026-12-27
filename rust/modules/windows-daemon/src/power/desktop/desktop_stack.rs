// SPDX-License-Identifier: GPL-3.0-or-later
//! Only suppress windows positively observed *below* the active Explorer desktop.
use std::collections::BTreeSet;

pub(super) fn is_desktop(
    is_shell: bool, class: &str, same_shell_process: bool, has_defview: bool, spans_primary: bool,
) -> bool {
    spans_primary && same_shell_process &&
        ((is_shell && class == "Progman") || (class == "WorkerW" && has_defview))
}

// Follow the documented next-below relation rather than relying on EnumWindows callback order.
// Null handles, cycles and an enumerating desktop cannot spin the sampler indefinitely.
pub(super) fn below(start: usize, mut next: impl FnMut(usize) -> usize) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    if start != 0 {
        let mut h = start;
        for _ in 0..1024 {
            h = next(h);
            if h == 0 || h == start || !found.insert(h) { break; }
        }
    }
    found
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn game_desktop_game_transition_preserves_always_on_top() {
        let game = 22; let shell = 33; let overlay = 44;
        for (foreground, expected_game_eligible) in [(game,true),(shell,false),(game,true)] {
            let start = if is_desktop(foreground==shell, if foreground==shell {"Progman"} else {"Game"}, foreground==shell, false,true) {foreground} else {0};
            let hidden = below(start, |h| if h==shell {game} else {0});
            assert_eq!(!hidden.contains(&game), expected_game_eligible);
            assert!(!hidden.contains(&overlay));
        }
    }
    #[test]
    fn worker_requires_shell_pid_desktop_view_and_full_monitor() {
        assert!(is_desktop(false,"WorkerW",true,true,true));
        for (class,same,icons,full) in [("WorkerW",false,true,true),("WorkerW",true,false,true),("WorkerW",true,true,false),("CabinetWClass",true,true,true),("Shell_TrayWnd",true,true,true)] {
            assert!(!is_desktop(false,class,same,icons,full));
        }
    }
    #[test]
    fn changing_sibling_chain_is_bounded() {
        assert!(below(0, |_| panic!()).is_empty());
        assert_eq!(below(1, |h| match h {1=>2,2=>3,_=>2}), BTreeSet::from([2,3]));
        assert_eq!(below(1, |h| h+1).len(),1024);
    }
}
