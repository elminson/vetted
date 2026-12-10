//! FastAPI-style APIs on axum: one type definition drives parsing, validation,
//! `422 {"detail": [...]}` errors and an OpenAPI 3.1 document.
//!
//! ```no_run
//! use garde::Validate;
//! use schemars::JsonSchema;
//! use serde::{Deserialize, Serialize};
//! use typeroute::{ApiRouter, Json};
//!
//! #[derive(Deserialize, Serialize, Validate, JsonSchema)]
//! struct Item {
//!     #[garde(length(min = 1, max = 50))]
//!     name: String,
//! }
//!
//! async fn create_item(Json(item): Json<Item>) -> Json<Item> {
//!     Json(item)
//! }
//!
//! let app: axum::Router = ApiRouter::new("Shop", "1.0").post("/items", create_item).into_router();
//! ```

pub mod error;
pub mod extract;
pub mod router;
pub mod spec;

pub use error::{HttpError, Loc, RequestValidationError};
pub use extract::{Json, Path, Query};
pub use router::ApiRouter;
pub use spec::{OperationCtx, OperationInput, OperationOutput};
