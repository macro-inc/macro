//! The `computers` area: the computers that match a search, one computer's
//! moves, a move, an operator's retry,
//! an agent teammate's environment handed over again, and a wake. Its
//! command, outcome and handler are `hosted_runtimes`'
//! ([`hosted_runtimes::domain::computer_admin`]).

pub use hosted_runtimes::domain::computer_admin::{
    ComputerCommand, ComputerCommandKind, ComputerFacts, ComputerOutcome, ComputerSearch,
    MoveState, Teammate, WakeFound,
};
