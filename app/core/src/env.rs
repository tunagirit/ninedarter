//! What the rules need from the outside: chance and the clock. The web app plugs in the browser's.
use std::cell::Cell;
thread_local! {
    static RANDOM: Cell<fn() -> f64> = const { Cell::new(own_random) };
    static NOW: Cell<fn() -> f64> = const { Cell::new(|| 0.0) };
    static SEED: Cell<u64> = const { Cell::new(0x9E37_79B9_7F4A_7C15) };
}
fn own_random() -> f64 {
    SEED.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64
    })
}
pub fn plug(random: fn() -> f64, now: fn() -> f64) {
    RANDOM.set(random);
    NOW.set(now);
}
/// 0 <= x < 1
pub fn random() -> f64 {
    RANDOM.get()()
}
/// Milliseconds since 1970
pub fn now() -> f64 {
    NOW.get()()
}
/// A whole number, 0 <= x < n
pub fn below(n: usize) -> usize {
    (random() * n as f64) as usize
}
/// A short name nothing else has: 8 random characters and 4 from the clock (base 36)
pub fn uid() -> String {
    const C: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut s: String = (0..8).map(|_| C[below(36)] as char).collect();
    let mut t = now() as u64;
    let mut tail = [b'0'; 4];
    for c in tail.iter_mut().rev() {
        *c = C[(t % 36) as usize];
        t /= 36;
    }
    s.extend(tail.iter().map(|c| *c as char));
    s
}
