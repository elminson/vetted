# vetted: guide for coding agents

Hand this file to an agent (Claude Code, Cursor, Codex…) and ask it to build an API. It covers installing vetted, adding endpoints and checking that they work.

vetted gives axum FastAPI-style endpoints. One struct defines request parsing, validation, `422 {"detail": [...]}` errors and the OpenAPI 3.1 spec. Every app serves `/docs` (Swagger UI) and `/openapi.json`.

## 1. Install

Use a new binary crate, or add to an existing one:

```bash
cargo new my-api && cd my-api
cargo add vetted axum
cargo add garde --features derive
cargo add schemars --features derive
cargo add serde --features derive
cargo add tokio --features rt-multi-thread,macros,net
```

You need Rust 1.88 or newer, edition 2024. Keep `axum = "0.8"`, `garde = "0.23"` and `schemars = "1"`: vetted is built against these versions, and other major versions will not compile with it.

## 2. Minimal app (`src/main.rs`)

```rust
use axum::http::StatusCode;
use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vetted::{ApiRouter, HttpError, Json, Path, Query};

#[derive(Deserialize, Validate, JsonSchema)]
struct NewItem {
    #[garde(length(chars, min = 1, max = 100))]
    name: String,
    #[garde(range(min = 0.0, max = 1e9))]
    price: f64,
}

#[derive(Serialize, JsonSchema)]
struct Item {
    id: i64,
    name: String,
    price: f64,
}

#[derive(Deserialize, Validate, JsonSchema)]
struct Page {
    #[serde(default)]
    #[garde(range(min = 0))]
    skip: i64,
    #[serde(default = "default_limit")]
    #[garde(range(min = 1, max = 100))]
    limit: i64,
}

fn default_limit() -> i64 {
    20
}

async fn list_items(Query(page): Query<Page>) -> Json<Vec<Item>> {
    let _ = (page.skip, page.limit);
    Json(vec![])
}

async fn create_item(Json(new): Json<NewItem>) -> Json<Item> {
    Json(Item { id: 1, name: new.name, price: new.price })
}

async fn read_item(Path(id): Path<i64>) -> Result<Json<Item>, HttpError> {
    if id != 1 {
        return Err(HttpError::new(StatusCode::NOT_FOUND, "Item not found"));
    }
    Ok(Json(Item { id, name: "pen".into(), price: 2.0 }))
}

#[tokio::main]
async fn main() {
    let app = ApiRouter::new("Shop", "1.0")
        .get("/items", list_items)
        .post("/items", create_item)
        .get("/items/{id}", read_item)
        .response(404, "Item not found")
        .into_router();

    let addr = std::env::var("ADDR").unwrap_or_else(|_| "127.0.0.1:8000".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
```

## 3. Adding an endpoint

1. **Input struct** (body or query): derive `Deserialize, Validate, JsonSchema`. **Every field needs a `#[garde(...)]` attribute.** Use `#[garde(skip)]` for fields with no rule, or the derive fails.
2. **Output struct**: derive `Serialize, JsonSchema`. No garde.
3. **Handler**: an `async fn` taking vetted extractors and returning a type from the list below.
4. **Register** it on `ApiRouter` with `.get/.post/.put/.patch/.delete(path, handler)`. Path params use axum 0.8 syntax: `/items/{id}`, not `/items/:id`.
5. **Document extra statuses** with `.response(code, "description")` right after the route. It applies to the last route added.

### Handler arguments (in the spec)

| Want | Use | Notes |
|---|---|---|
| JSON body | `vetted::Json<T>` | must be the **last** argument |
| Query string | `vetted::Query<T>` | `T` is a struct; use `Option<_>` or `#[serde(default)]` for optional params |
| Form body | `vetted::Form<T>` | `application/x-www-form-urlencoded`; errors at `["body", field]` |
| One path param | `vetted::Path<i64>` | name comes from the route template |
| Several path params | `vetted::Path<(i64, String)>` or a `Path<Struct>` with `Deserialize + JsonSchema` | |
| App state | `axum::extract::State<S>` | build with `ApiRouter::<S>::new(..)` and call `.into_router().with_state(s)` |
| Raw headers | `axum::http::HeaderMap` | not documented in the spec |
| Auth / dependency | your own extractor implementing `OperationInput` | see section 5 |

Import `Json`, `Query`, `Path` and `Form` from `vetted`, **not** from `axum`. The axum versions do not compile with `ApiRouter`. Any other extractor (e.g. `axum::Extension`) only works if it implements `vetted::OperationInput`.

### Handler return types

- `vetted::Json<T>` → 200 with `T`'s schema
- `Result<vetted::Json<T>, vetted::HttpError>` → 200, or the error's status with `{"detail": "..."}`
- `()` → empty 200
- `vetted::Created<T>` → 201, `vetted::Accepted<T>` → 202, `vetted::Status<CODE, T>` → `CODE` (e.g. `Status<203, Json<T>>`), each documented under that status with `T`'s schema
- `vetted::NoContent` → 204 with an empty body
- `(StatusCode, T)` or a bare `StatusCode` → status picked at run time, documented as the `default` response
- `String` / `&'static str` → 200 `text/plain`
- `axum::response::Response` → anything, documented as 200 with no schema
- `impl IntoResponse + vetted::OperationOutput` → whatever the concrete type documents

All of these also work inside `Result<_, HttpError>`:

```rust
use vetted::{Created, NoContent};

async fn create(Json(new): Json<NewItem>) -> Created<Json<Item>> {
    Created(Json(Item { id: 1, name: new.name, price: new.price }))
}

async fn delete(Path(id): Path<i64>) -> Result<NoContent, HttpError> {
    if id != 1 {
        return Err(HttpError::new(StatusCode::NOT_FOUND, "Item not found"));
    }
    Ok(NoContent)
}
```

A handler can take at most 8 arguments.

### Common garde rules

| Rule | Example | Spec |
|---|---|---|
| String length | `#[garde(length(chars, min = 1, max = 50))]` | `minLength`/`maxLength` |
| Number range | `#[garde(range(min = 0, max = 100))]` | `minimum`/`maximum` |
| Email | `#[garde(email)]` | needs garde feature `email` |
| Regex | `#[garde(pattern(r"^[a-z]+$"))]` | needs garde feature `regex` |

Keep `chars` in string lengths: it counts characters like FastAPI and `maxLength` do. Without it garde counts bytes, so `"é"` counts as 2.
| Nested struct | `#[garde(dive)]` | |
| Option / Vec items | `#[garde(inner(range(min = 0)))]` | **not** in spec: add `#[schemars(range(min = 0))]` too |
| Custom fn | `#[garde(custom(my_fn))]` | **not** in spec: add `#[schemars(extend("exclusiveMinimum" = 0))]` or similar |
| No rule | `#[garde(skip)]` | |

### Or declare routes on the handlers

`#[get]`, `#[post]`, `#[put]`, `#[patch]` and `#[delete]` work like FastAPI decorators. Prefer them when there are many routes or the handlers live in their own module:

```rust
use vetted::{get, post};

#[get("/items/{id}", responses(404 = "Item not found"))]
pub async fn read_item(Path(id): Path<i64>) -> Result<Json<Item>, HttpError> { todo!() }

#[post("/items")]
pub async fn create_item(Json(new): Json<NewItem>) -> Json<Item> { todo!() }

let app = ApiRouter::new("Shop", "1.0")
    .routes(vetted::routes![handlers::read_item, handlers::create_item])
    .into_router();
```

- Only on free `async fn`s, not methods in an `impl` block.
- `routes!` takes paths to the handlers. The attribute adds a hidden module with the same name as the function, so don't define a module with that name yourself.

## 4. Shared state (database etc.)

```rust
use axum::extract::State;

#[derive(Clone)]
struct AppState { /* pool, config… */ }

async fn list_items(State(state): State<AppState>, Query(page): Query<Page>) -> Json<Vec<Item>> { todo!() }

let app = ApiRouter::<AppState>::new("Shop", "1.0")
    .get("/items", list_items)
    .into_router()
    .with_state(AppState { /* … */ });
```

`demo/` in this repo has a full CRUD API with SQLite (sqlx), graceful shutdown and a Dockerfile.

## 5. Auth dependency (FastAPI `Depends`)

```rust
use axum::{extract::FromRequestParts, http::{StatusCode, request::Parts}, response::{IntoResponse, Response}};
use vetted::{HttpError, Loc, OperationCtx, OperationInput, RequestValidationError};

struct CurrentUser(String);

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        match parts.headers.get("x-token").and_then(|v| v.to_str().ok()) {
            None => Err(RequestValidationError::missing(vec![Loc::from("header"), Loc::from("x-token")]).into_response()),
            Some("secret") => Ok(CurrentUser("alice".into())),
            Some(_) => Err(HttpError::new(StatusCode::UNAUTHORIZED, "bad token").into_response()),
        }
    }
}

impl OperationInput for CurrentUser {
    fn describe(ctx: &mut OperationCtx<'_>) {
        let schema = ctx.input_schema::<String>();
        ctx.param("header", "x-token", true, schema);
        ctx.validates();
    }
}
```

Then put `CurrentUser(user): CurrentUser` in any handler's arguments and add `.response(401, "Invalid token")` to the route.

## 6. Error shapes

- Validation failure → **422**: `{"detail": [{"loc": ["body", "name"], "msg": "...", "type": "value_error"}]}`. `loc` starts with `body`, `query`, `path` or `header`. `type` is `value_error`, `missing` or `json_invalid`.
- `HttpError::new(status, "msg")` → that status with `{"detail": "msg"}`.

## 7. Verify (always do this)

```bash
cargo build && cargo clippy -- -D warnings
cargo run &                                   # serves on 127.0.0.1:8000
curl -s localhost:8000/openapi.json | head -c 300
curl -s -XPOST localhost:8000/items -H 'content-type: application/json' -d '{"name":"pen","price":2}'
curl -s -XPOST localhost:8000/items -H 'content-type: application/json' -d '{"name":"","price":-1}'   # expect 422 listing both fields
curl -s -o /dev/null -w '%{http_code}\n' localhost:8000/items/999                                     # expect 404
```

For tests without a running server, call the router directly with `tower::ServiceExt::oneshot`. Add `tower` (feature `util`) and `http-body-util` as dev-dependencies; `tests/parity.rs` in this repo shows the pattern.

## Troubleshooting

| Error | Fix |
|---|---|
| `the trait bound ... OperationHandler<_, _> is not satisfied` | An argument or return type isn't supported: use the vetted extractors, return `Json`/`Created`/`NoContent`/`Status`/`Result`/`Response`/`()`, or implement `OperationInput` for the custom extractor |
| `... Validate is not implemented` | Missing `#[derive(Validate)]` on a body/query struct |
| garde derive error about a field | That field has no `#[garde(...)]`: add a rule or `#[garde(skip)]` |
| `email`/`pattern` rule not found | `cargo add garde --features derive,email,regex` |
| Route 404s with `:id` | Use `{id}` (axum 0.8) |
| Spec lacks a constraint | It's an `inner`/`custom` garde rule: repeat it with `#[schemars(...)]` |
