//! All games behind one door: compute, statistics, bots. (the ENGINES table of js/match.js)
use crate::{cricket, json::J, training as tr, x01};

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    X01(x01::X01),
    Cricket(cricket::Cricket),
    /// the training games
    Other(J),
}
pub fn compute(kind: &str, config: &J, actions: &[J]) -> Option<State> {
    Some(match kind {
        "x01" => State::X01(x01::compute(config, actions)),
        "cricket" => State::Cricket(cricket::compute(config, actions)),
        "atc" => State::Other(tr::atc::compute(config, actions)),
        "bobs27" => State::Other(tr::bobs::compute(config, actions)),
        "checkout" => State::Other(tr::checkout::compute(config, actions)),
        "c121" => State::Other(tr::c121::compute(config, actions)),
        "doubles" => State::Other(tr::doubles::compute(config, actions)),
        "shanghai" => State::Other(tr::shanghai::compute(config, actions)),
        _ => return None,
    })
}
/// A match as it is saved: { type, config, actions }
pub fn of(m: &J) -> Option<State> {
    compute(m["type"].s(), &m["config"], m["actions"].a())
}
impl State {
    pub fn finished(&self) -> bool {
        match self {
            State::X01(s) => s.finished,
            State::Cricket(s) => s.finished,
            State::Other(s) => s["finished"].yes(),
        }
    }
    /// The player who throws now
    pub fn current(&self) -> usize {
        match self {
            State::X01(s) => s.current,
            State::Cricket(s) => s.current,
            State::Other(s) => s["current"].u(),
        }
    }
    /// The side that won
    pub fn winner(&self) -> Option<usize> {
        match self {
            State::X01(s) => s.winner,
            State::Cricket(s) => s.winner,
            State::Other(s) => s["winner"].num().map(|n| n as usize),
        }
    }
    pub fn tie(&self) -> bool {
        matches!(self, State::Other(s) if s["tie"].yes())
    }
    pub fn stats(&self, kind: &str, config: &J) -> J {
        match (self, kind) {
            (State::X01(s), _) => x01::stats(s, config),
            (State::Cricket(s), _) => cricket::stats(s, config),
            (State::Other(s), "atc") => tr::atc::stats(s, config),
            (State::Other(s), "bobs27") => tr::bobs::stats(s, config),
            (State::Other(s), "checkout") => tr::checkout::stats(s),
            (State::Other(s), "c121") => tr::c121::stats(s),
            (State::Other(s), "doubles") => tr::doubles::stats(s, config),
            (State::Other(s), _) => tr::shanghai::stats(s, config),
        }
    }
    pub fn bot(&self, config: &J) -> Option<J> {
        match self {
            State::X01(s) => x01::bot_action(s, config),
            State::Cricket(s) => cricket::bot_action(s, config),
            _ => None,
        }
    }
    pub fn to_j(&self) -> J {
        match self {
            State::X01(s) => s.into(),
            State::Cricket(s) => s.into(),
            State::Other(s) => s.clone(),
        }
    }
}
