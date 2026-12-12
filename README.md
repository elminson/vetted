# vetted

[![crates.io](https://img.shields.io/crates/v/vetted.svg)](https://crates.io/crates/vetted)
[![docs.rs](https://docs.rs/vetted/badge.svg)](https://docs.rs/vetted)
[![CI](https://github.com/elminson/vetted/actions/workflows/ci.yml/badge.svg)](https://github.com/elminson/vetted/actions/workflows/ci.yml)

FastAPI-style APIs on [axum](https://github.com/tokio-rs/axum). One struct drives request parsing, validation, `422 {"detail": [...]}` errors and the OpenAPI 3.1 spec.

## Install

Using a coding agent? Point it at [AGENT_GUIDE.md](AGENT_GUIDE.md).

vetted is on [crates.io](https://crates.io/crates/vetted). Add it with the derive crates your types use:

```toml
[dependencies]
vetted = "0.3"
axum = "0.8"
garde = { version = "0.23", features = ["derive"] }
schemars = { version = "1", features = ["derive"] }
serde = { version = "1", features = ["derive"] }
tokio = { version = "1", features = ["rt-multi-thread", "macros", "net"] }
```

## Quick start

```rust,no_run
use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vetted::{ApiRouter, Json, Path};

#[derive(Deserialize, Validate, JsonSchema)]
struct NewItem {
    #[garde(length(chars, min = 1, max = 50))]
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

async fn create_item(Json(new): Json<NewItem>) -> Json<Item> {
    Json(Item { id: 1, name: new.name, price: new.price })
}

async fn read_item(Path(id): Path<i64>) -> Json<Item> {
    Json(Item { id, name: "pen".into(), price: 2.0 })
}

#[tokio::main]
async fn main() {
    let app = ApiRouter::new("Shop", "1.0")
        .post("/items", create_item)
        .get("/items/{id}", read_item)
        .into_router();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:8000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
```

The `#[garde(...)]` rules are checked on every request and also written into the spec as `minLength`, `maximum` and so on. Interactive docs are at `/docs` and the spec at `/openapi.json`.

## Route attributes

Routes can also be declared on the handler, the way FastAPI's `@app.get` decorator does it:

```rust,ignore
use vetted::{get, post};

#[get("/items/{id}", responses(404 = "Item not found"))]
async fn read_item(Path(id): Path<i64>) -> Result<Json<Item>, HttpError> { ... }

#[post("/items")]
async fn create_item(Json(new): Json<NewItem>) -> Json<Item> { ... }

let app = ApiRouter::new("Shop", "1.0")
    .routes(vetted::routes![read_item, create_item])
    .into_router();
```

`#[get]`, `#[post]`, `#[put]`, `#[patch]` and `#[delete]` take the path and an optional `responses(...)` list. `routes!` takes handler paths such as `handlers::read_item`. Mistakes such as writing `/items/:id` or forgetting `async` are compile errors. The attributes are behind the default `macros` feature.

## Errors

Bad input gets a 422 that lists every failing field, in FastAPI's shape:

```json
{
  "detail": [
    { "loc": ["body", "name"], "msg": "length is lower than 1", "type": "value_error" },
    { "loc": ["body", "price"], "msg": "Input should be greater than 0", "type": "value_error" }
  ]
}
```

Path, query and header failures use `["path", "id"]`, `["query", "limit"]` and `["header", "x-token"]`. Malformed JSON gives `json_invalid`, and a missing field gives `missing`.

For other errors, return `HttpError`, the equivalent of FastAPI's `HTTPException`, and document the status on the route:

```rust,ignore
async fn delete_item(Path(id): Path<i64>) -> Result<Json<Item>, HttpError> {
    Err(HttpError::new(StatusCode::NOT_FOUND, "Item not found"))
}

ApiRouter::new("Shop", "1.0")
    .delete("/items/{id}", delete_item)
    .response(404, "Item not found")
```

## Status codes

Wrap a response to answer with another success status. The spec documents it under that status instead of 200:

```rust,ignore
use vetted::{Created, NoContent, Status};

async fn create_item(Json(new): Json<NewItem>) -> Created<Json<Item>> {     // 201
    Created(Json(Item { id: 1, name: new.name, price: new.price }))
}

async fn delete_item(Path(id): Path<i64>) -> Result<NoContent, HttpError> { // 204, empty body
    Ok(NoContent)
}

async fn partial() -> Status<203, Json<Item>> { /* ... */ }                // any code
```

`Accepted<T>` is 202. When the status is only known at run time, return `(StatusCode, T)` or a bare `StatusCode`: these compile and are documented as the `default` response. `String` and `&'static str` are documented as `text/plain`. A handler can also return `impl IntoResponse + OperationOutput`.

## Dependencies

A dependency is an axum extractor. Implement `OperationInput` so it appears in the spec:

```rust,ignore
struct CurrentUser(String);

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        match parts.headers.get("x-token") {
            None => Err(RequestValidationError::missing(vec!["header".into(), "x-token".into()]).into_response()),
            Some(token) => lookup_user(token).ok_or_else(|| HttpError::new(StatusCode::UNAUTHORIZED, "bad token").into_response()),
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

## FastAPI → vetted

| FastAPI | vetted |
|---|---|
| `item: Item` (Pydantic body) | `Json<Item>` |
| `q: str \| None = None` | `Query<T>` |
| `Form()` fields | `Form<T>` |
| `item_id: int` | `Path<i64>` |
| `Depends(fn)` | an extractor that implements `OperationInput` |
| `HTTPException(404, ...)` | `HttpError` + `.response(404, "...")` |
| `@app.post(..., status_code=201)` | return `Created<T>` (or `Status<201, T>`) |
| `Field(min_length=1, le=100)` | `#[garde(length(chars, min = 1), range(max = 100))]` |
| `/docs`, `/openapi.json` | same paths |

To convert an existing app, run [fastapi2vetted](tools/fastapi2vetted) ([PyPI](https://pypi.org/project/fastapi2vetted/)). It generates the models, routes, auth extractors and form bodies. Then `port` has Claude Code write each handler's logic, keeping only the ports that pass your tests:

```bash
pip install fastapi2vetted
fastapi2vetted main:app --out my-api
fastapi2vetted port main:app --project my-api --check "pytest"
```

If a type is used as both input and output and its schema differs between the two, the spec lists it twice, as `Name-Input` and `Name-Output`, like FastAPI does.

## Limits

- garde's `inner(...)` and `custom(...)` rules are not seen by schemars. Repeat them with `#[schemars(...)]` so the spec matches; see `examples/items.rs`.
- The error `type` is `value_error`, `missing` or `json_invalid`. Pydantic uses finer-grained types such as `string_too_short`.
- A 422 lists every missing field, but only the first wrong-type field. FastAPI lists all errors at once.
- No built-in per-request caching for dependencies yet.

## Performance

The FastAPI reference app against its vetted port, same endpoints and validation rules, on an M4 Pro. One worker each (`uvicorn --workers 1`, one tokio thread), 64 connections:

| Endpoint | FastAPI req/s | vetted req/s | FastAPI p95 | vetted p95 |
|---|---|---|---|---|
| `GET /items/{id}` | 14,141 | 144,495 | 5.36 ms | 0.54 ms |
| `POST /items` | 15,971 | 135,106 | 4.75 ms | 0.56 ms |
| `POST /items` → 422 | 8,971 | 126,529 | 8.90 ms | 0.61 ms |
| Memory | 72 MB | 5 MB | | |

With 8 workers FastAPI reaches 80–90k req/s in 529 MB. vetted reaches about 172k req/s in 8 MB, which is the most `wrk` could send from the same machine. Run it yourself with `bench/run.sh [workers]`. It needs [wrk](https://github.com/wg/wrk) and uv.

On a real app, the backend of [full-stack-fastapi-template](https://github.com/fastapi/full-stack-fastapi-template) (users, JWT login, items in Postgres), the vetted port answers database-backed requests 6–14× faster with one worker, in 10 MB instead of 108 MB. Its 58 tests pass with FastAPI off. See [showcase/full-stack-fastapi-template](showcase/full-stack-fastapi-template).

## Example and conformance

`examples/items.rs` is a port of the FastAPI app in `conformance/fastapi_ref`:

```bash
PORT=18010 cargo run --example items
```

`conformance/run.sh` starts both apps, sends them the same requests and fails if the status code or error locations differ. It then fuzzes `/openapi.json` with Schemathesis, all checks on. CI runs it on every push, together with `cargo test` and clippy. It needs [uv](https://docs.astral.sh/uv/).

```bash
cargo test
conformance/run.sh
```

## SQLite demo

[`demo/`](demo/README.md) is an items API on vetted and SQLite. It comes with a Dockerfile and steps to deploy it to a free Google Cloud e2-micro.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
