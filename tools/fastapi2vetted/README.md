# fastapi2vetted

[![PyPI](https://img.shields.io/pypi/v/fastapi2vetted.svg)](https://pypi.org/project/fastapi2vetted/)
[![crates.io](https://img.shields.io/crates/v/vetted.svg)](https://crates.io/crates/vetted)

Turns a FastAPI app into a Rust project on [vetted](https://github.com/elminson/vetted) ([crates.io](https://crates.io/crates/vetted)). The generated app keeps FastAPI's request validation, `422 {"detail": [...]}` errors, `/docs` and `/openapi.json`.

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
| `HTTPException` statuses and `responses=` | `responses(...)` in the handler's route attribute |
| Each endpoint and its decorator | a handler stub in `src/handlers.rs` with `#[get("/path")]` (or `post`, `put`, ...) that answers 501 |

Handler logic is not translated. `PORTING.md` lists every handler and dependency with its Python source and what still needs attention. Give it to a coding agent together with the [vetted agent guide](https://raw.githubusercontent.com/elminson/vetted/main/AGENT_GUIDE.md) to finish the port one handler at a time.

## Port gradually with `serve`

Run the generated app in front of the FastAPI app:

```bash
fastapi2vetted serve main:app --project my-api --port 8000
```

Every request reaches the Rust app first, which validates it and returns the same 422s as FastAPI. Ported handlers answer from Rust. A request that gets a 501 is replayed to the FastAPI app, which `serve` runs on a private port. The handler stubs return 501, and so does any path the Rust app does not define. To port a handler, replace its stub body. The routing stays the same. Stop both apps with Ctrl-C.

Outside `serve`, set `FASTAPI_UPSTREAM=http://host:port` to make the Rust app forward to a FastAPI app you run yourself.

## Port the logic with Claude Code

```bash
fastapi2vetted port main:app --project my-api --check "pytest tests"
```

For each handler that still returns 501, `port` asks [Claude Code](https://claude.com/claude-code) to write its logic from the Python original, then proves it: the project must build, and `--check` must pass with the app served the way `serve` does, at `$GATEWAY_URL`. A failing check goes back to Claude Code with its output, up to `--attempts` times; a port that never passes is undone. When no handler is left, the check runs once more with FastAPI off.

`--check` is any command that tests the app at `$GATEWAY_URL`, usually your own test suite pointed at that URL. It must pass before porting starts. Without it, each port is only built. Claude Code may edit the project and run `cargo`, and reads the FastAPI app from `--app-dir`. Run `port` from the environment your app runs in, since it starts the FastAPI app with the same Python. Use `--only a,b` to port some handlers, and `--model` to pick the model. Each handler's line ends with what its Claude Code sessions cost, and the run ends with the total, at API prices; on a Claude subscription it counts toward your usage limits instead.

## Options

| Flag | Meaning |
|---|---|
| `--out DIR` | where to write the Cargo project (required) |
| `--app-dir DIR` | directory to import the app from (default: current) |
| `--name NAME` | crate name (default: the output directory's name) |
| `--vetted-path DIR` | use a local vetted checkout instead of crates.io |
| `--force` | write into a directory that is not empty |

`serve` takes `--project DIR` (required), `--app-dir`, `--host`, `--port` and `--debug` (build without optimizations).

## Not converted

Websockets, mounts, file uploads, cookie parameters, and constraints on path parameters. Each one found is listed in `PORTING.md`.

Security schemes (`OAuth2PasswordBearer`, `HTTPBearer`, `APIKeyHeader`, `APIKeyQuery`, `APIKeyCookie`) become extractors in `src/security.rs` that fail with FastAPI's exact status, detail and `WWW-Authenticate` header. `Form()` fields and `OAuth2PasswordRequestForm` become a `Form<T>` struct.
