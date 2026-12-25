//! For tests/speed.mjs: works out one match again and again.
use nd_core::{game, J};
#[no_mangle]
pub extern "C" fn space(n: usize) -> *mut u8 {
    Box::leak(vec![0u8; n].into_boxed_slice()).as_mut_ptr()
}
/// # Safety
/// p and n are a match (JSON) in memory given by `space`.
#[no_mangle]
pub unsafe extern "C" fn run(p: *const u8, n: usize, times: u32) -> u32 {
    let text = std::str::from_utf8(std::slice::from_raw_parts(p, n)).unwrap_or("");
    let Some(m) = J::parse(text) else { return 0 };
    (0..times).filter(|_| std::hint::black_box(game::of(std::hint::black_box(&m))).is_some()).count() as u32
}
