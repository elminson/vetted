# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Astro, static output, deployed to GitHub Pages (elminson.github.io/vetted) by a GitHub Actions workflow on every push to main. The site lives in `site/`.

## Users

Python developers who build APIs with FastAPI and know some Rust. They are weighing whether moving an existing FastAPI service to Rust is worth the rewrite, and they want proof before they spend the time.

## Product Purpose

vetted gives axum FastAPI's developer experience: one struct declares a request's shape and rules, and the app gets validation, FastAPI-shaped 422 errors and an OpenAPI 3.1 spec with Swagger UI at `/docs`. fastapi2vetted moves an existing FastAPI app onto it: it generates the routes, models, validation and auth, runs the Rust app in front of FastAPI so the move can happen one route at a time, and ports each handler's logic with Claude Code, keeping only ports that pass the app's own tests.

Success: a FastAPI developer installs fastapi2vetted, converts their app, and runs it in Rust with their tests passing.

## Positioning

The only path from a running FastAPI app to a Rust one that is checked against the original at every step: the same 422 error shapes, the same spec, and the app's own test suite as the judge of each ported handler.

## Operating Context

- Rust crates `vetted` and `vetted-macros` on crates.io, docs on docs.rs.
- Python package `fastapi2vetted` on PyPI, commands: `fastapi2vetted main:app --out my-api`, `fastapi2vetted serve`, `fastapi2vetted port --check`.
- `port` runs the user's own Claude Code; cost is reported per handler at API prices.
- Agent hand-off guide: `AGENT_GUIDE.md`.

## Capabilities and Constraints

- Extractors `Json`, `Query`, `Path`, `Form`; `HttpError`; route attributes `#[get]`, `#[post]`, …; `routes![...]`.
- Converted: security schemes (OAuth2PasswordBearer, HTTPBearer, APIKey*), form login, class dependencies, included routers.
- Not converted: websockets, mounts, file uploads, cookie parameters, path-parameter constraints.
- Known gaps: 422 `type` is coarser than Pydantic's; when several required fields are missing, only the first is listed.

## Brand Commitments

- Name is lowercase: vetted, fastapi2vetted.
- Owner's binding taste: Linear's website and Apple Notes. Simple purpose, simple design. No taglines, no helper text, no secondary labels.

## Evidence on Hand

- Reference-app benchmark, one worker, M4 Pro: GET 14,141 vs 144,495 req/s; POST 15,971 vs 135,106; 422 path 8,971 vs 126,529; memory 72 MB vs 5 MB (README, `bench/`).
- full-stack-fastapi-template port: 23 of 23 handlers ported, 58 of 58 template tests pass with FastAPI off, about $30 of Claude Code at API prices, about 2,200 lines of Rust; with one worker, database endpoints 6–14× faster, 10 MB vs 108 MB (`showcase/full-stack-fastapi-template/`).
- Live demo of the SQLite Items API (README).
- No users, testimonials, logos or download counts exist. Do not invent any.

## Product Principles

- Show proof, not promises: every claim on the page links to the number, test or code behind it.
- FastAPI's words first: name things the way a FastAPI developer already does.
- Honest limits sit next to the claims.
- Nothing the visitor has to read twice.
