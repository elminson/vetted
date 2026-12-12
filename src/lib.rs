#![doc = include_str!("../README.md")]

pub mod error;
pub mod extract;
mod missing;
pub mod response;
pub mod router;
pub mod spec;

pub use error::{HttpError, Loc, RequestValidationError};
pub use extract::{Form, Json, Path, Query};
pub use response::{Accepted, Created, NoContent, Status};
pub use router::{ApiRouter, RouteMeta};
pub use spec::{OperationCtx, OperationInput, OperationOutput};
#[cfg(feature = "macros")]
pub use vetted_macros::{delete, get, patch, post, put};
