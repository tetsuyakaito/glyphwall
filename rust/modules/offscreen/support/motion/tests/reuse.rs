// SPDX-License-Identifier: GPL-3.0-or-later
use glyphwall_motion_recovery::{columns, columns_into};
use std::{alloc::{GlobalAlloc, Layout, System}, sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst}};
struct Count;
static TRACK: AtomicBool = AtomicBool::new(false);
static ALLOC: AtomicUsize = AtomicUsize::new(0);
unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACK.load(SeqCst) { ALLOC.fetch_add(1, SeqCst); }
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) { unsafe { System.dealloc(ptr, layout) } }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if TRACK.load(SeqCst) { ALLOC.fetch_add(1, SeqCst); }
        unsafe { System.realloc(ptr, layout, size) }
    }
}
#[global_allocator]
static A: Count = Count;

// Exercise the same reusable-storage operation as Motion::partition.
fn refill(out: &mut Vec<[f32; 4]>, count: usize, seed: u32, t: f64) {
    columns_into(out, count, seed, t);
}
#[test]
fn reveal_refills_without_allocating_and_matches_float_bits() {
    let mut scratch = Vec::new();
    refill(&mut scratch, 1024, 42, 0.);
    let initial = scratch.as_ptr();
    let cap = scratch.capacity();
    let mut mismatch = false;
    let mut storage_changed = false;
    let mut allocations = 0;
    let mut texels = 0;
    for n in 0..100 {
        let count = [1024, 250, 80, 0, 1, 250, 1023][n % 7];
        let seed = 42u32.wrapping_add(n as u32 * 1234567);
        let time = n as f64 * 0.0125;
        // Public allocating API remains equivalent; pinned C++ differential independently
        // checks the float bits against the original implementation.
        let expected = columns(count, seed, time);
        ALLOC.store(0, SeqCst);
        TRACK.store(true, SeqCst);
        refill(&mut scratch, count, seed, time);
        TRACK.store(false, SeqCst);
        allocations += ALLOC.load(SeqCst);
        storage_changed |= scratch.as_ptr() != initial || scratch.capacity() != cap;
        mismatch |= scratch.len() != count || scratch.iter().zip(&expected).any(|(a,b)| a.map(f32::to_bits) != b.map(f32::to_bits));
        texels += count;
    }
    eprintln!("100 refills, {texels} texels, {allocations} alloc/realloc calls after warm-up");
    assert!(!mismatch, "column float bits changed");
    assert_eq!(allocations, 0, "reveal must not allocate after warm-up");
    assert!(!storage_changed, "scratch pointer/capacity changed");
}
