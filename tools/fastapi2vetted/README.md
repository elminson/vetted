# fastapi2vetted

Turns a FastAPI app into a Rust project on [vetted](https://github.com/elminson/vetted). The generated app keeps FastAPI's request validation, `422 {"detail": [...]}` errors, `/docs` and `/openapi.json`.

Run it in the environment where your app imports, so its dependencies are available:

```bash
uv run --with fastapi2vetted fastapi2vetted main:app --out my-api
# or: pip install fastapi2vetted && fastapi2vetted main:app --out my-api
cd my-api && cargo run
```

## What it generates

| FastAPI | Generated Rust |
|---|---|
| Pydantic models and `Field(...)` constraints | structs with `garde` rules in `src/models.rs` |
| Enums and `Literal[...]` | enums with serde renames |
| Path, query and body parameters | `Path`, `Query` and `Json` extractors |
| Dependencies that read headers | extractors in `src/deps.rs` that answer 422 when a header is missing |
| Query parameters of dependencies | fields of the route's `Query` struct |
| `HTTPException` statuses and `responses=` | `.response(code, ...)` on the route |
| Each endpoint | a handler stub in `src/handlers.rs` that answers 501 |

Handler logic is not translated. `PORTING.md` lists every handler and dependency with its Python source and what still needs attention. Give it to a coding agent together with the [vetted agent guide](https://raw.githubusercontent.com/elminson/vetted/main/AGENT_GUIDE.md) to finish the port one handler at a time.

## Options

| Flag | Meaning |
|---|---|
| `--out DIR` | where to write the Cargo project (required) |
| `--app-dir DIR` | directory to import the app from (default: current) |
| `--name NAME` | crate name (default: the output directory's name) |
| `--vetted-path DIR` | use a local vetted checkout instead of crates.io |
| `--force` | write into a directory that is not empty |

## Not converted

Websockets, mounts, form and file uploads, cookies, security schemes such as `OAuth2PasswordBearer`, and constraints on path parameters. Each one found is listed in `PORTING.md`.
