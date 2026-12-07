//! Maps SQLite errors to `aism_core::Error`.

use std::io;

pub(crate) fn db(e: rusqlite::Error) -> aism_core::Error {
    aism_core::Error::Io(io::Error::other(format!("index: {e}")))
}

pub(crate) fn io_err(e: io::Error) -> aism_core::Error {
    aism_core::Error::Io(e)
}
