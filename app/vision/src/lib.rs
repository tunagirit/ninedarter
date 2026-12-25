//! Camera scoring. The picture maths is the source of ../../../vision itself (used by the JavaScript version as vision.wasm);
//! this crate adds what js/cam/rust.js and js/cam/vision.js did around it: the board, the camera and following the darts.
//! "board" = millimetres from the bull, x right, y up. "image" = camera pixels. "canonical" = the board from the front, 520 x 520, 1 px = 1 mm.
#[path = "../../../vision/src/bend.rs"]
mod bend;
#[path = "../../../vision/src/board.rs"]
mod board;
#[path = "../../../vision/src/darts.rs"]
mod darts;
#[path = "../../../vision/src/picture.rs"]
mod picture;
#[path = "../../../vision/src/tip.rs"]
mod tip;

pub mod link;
mod geo;
mod track;
pub use geo::*;
pub use track::*;

pub const SIZE: usize = 520;
pub const N: usize = SIZE * SIZE;
pub const EXT: f64 = 260.0;
pub const RAD: f64 = std::f64::consts::PI / 180.0;

/// What a Uint8ClampedArray does with a number.
#[inline(always)]
pub fn u8c(v: f64) -> u8 {
    v.round_ties_even() as u8
}
