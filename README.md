# typeroute

FastAPI-style APIs on axum. One struct drives parsing, validation, `422 {"detail": [...]}` errors and the OpenAPI 3.1 spec.

```rust
#[derive(Deserialize, Validate, JsonSchema)]
struct Item {
    #[garde(length(min = 1, max = 50))]
    name: String,
}

async fn create_item(Json(item): Json<Item>) -> Json<Item> { Json(item) }

let app = ApiRouter::new("Shop", "1.0")
    .post("/items", create_item)
    .into_router(); // also serves /openapi.json and /docs
```

| FastAPI | typeroute |
|---|---|
| `item: Item` (Pydantic) | `Json<Item>`, validated with garde |
| `q: str \| None = None` | `Query<T>` |
| `item_id: int` | `Path<i64>`, named from the route template |
| `Depends(fn)` | an axum extractor that implements `OperationInput` |
| `HTTPException(401, ...)` | `HttpError` + `.response(401, "...")` |
| 422 `{"detail": [{loc, msg, type}]}` | same shape, every failing field listed |

## Conformance

`conformance/run.sh` starts the FastAPI app in `conformance/fastapi_ref` next to `examples/items.rs`. It then checks two things:

- `parity.py` sends both apps the same requests and fails if the status code or the error `loc` lists differ.
- Schemathesis fuzzes `/openapi.json` with every check enabled.

Both run in CI on every push.

```bash
cargo test
conformance/run.sh
```
