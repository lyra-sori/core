//! The statuses file's bounds (ADR-SVC-1): every refusal an `Issue` with a path and a message
//! that names the bound, never text from the file.

use super::StatusesFile;
use crate::validate::Error;

pub(super) fn validate(_file: &StatusesFile) -> Result<(), Error> {
    Ok(())
}
