mod attach;
mod change;
mod common;
mod create;
mod parity;
mod pleat;
mod query;
mod sync;
mod tack;

#[allow(unused_imports)]
pub use sync::{seam_bindings, session_bindings};
pub(crate) use common::same_place;
pub(crate) use sync::stitch_count;

use crate::{Command, Session};

pub(crate) fn after_change(session: &mut Session, command: &str) {
    sync::after_change(session, command);
}

pub(crate) fn commands() -> Vec<Command> {
    let mut all = create::commands();
    all.extend(change::commands());
    all.extend(query::commands());
    all.extend(tack::commands());
    all.extend(pleat::commands());
    all.extend(parity::commands());
    all.extend(attach::commands());
    all
}
