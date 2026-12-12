"""Converts the reference and sample apps and checks the generated project."""
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

from fastapi2vetted.cli import convert, load_app, write_project

HERE = Path(__file__).parent
ROOT = HERE.parents[2]
VETTED = f'{{ path = "{ROOT}" }}'


def generate(target: str, app_dir: Path, out: Path) -> dict[str, str]:
    sys.modules.pop(target.split(":")[0], None)
    app = convert(load_app(target, str(app_dir)), target)
    write_project(app, out, "generated", VETTED)
    return {str(p.relative_to(out)): p.read_text() for p in out.rglob("*") if p.is_file()}


@pytest.fixture(scope="module")
def reference(tmp_path_factory):
    return generate("main:app", ROOT / "conformance" / "fastapi_ref", tmp_path_factory.mktemp("ref"))


@pytest.fixture(scope="module")
def sample(tmp_path_factory):
    out = tmp_path_factory.mktemp("sample")
    return out, generate("sample_app:app", HERE, out)


def test_reference_models_keep_constraints(reference):
    models = reference["src/models.rs"]
    assert "#[garde(length(chars, min = 1, max = 50))]\n    pub name: String," in models
    assert "custom(gt_0_f64)" in models and '"exclusiveMinimum" = 0.0' in models
    assert "#[garde(inner(range(min = 0.0, max = 1000000000000000.0)))]" in models
    assert '#[serde(default = "my_items_query_limit_default")]' in models


def test_reference_routes_and_dependencies(reference):
    assert "handlers::my_items," in reference["src/main.rs"]
    assert '#[get("/users/me/items", responses(401 = "bad token"))]\npub async fn my_items(' in reference["src/handlers.rs"]
    assert "user: CurrentUser,\n    Query(query): Query<MyItemsQuery>," in reference["src/handlers.rs"]
    assert 'x_token: required_header(parts, "x-token")?' in reference["src/deps.rs"]


def test_reference_has_gateway(reference):
    assert "let app = gateway::wrap(api);" in reference["src/main.rs"]
    assert "FASTAPI_UPSTREAM" in reference["src/gateway.rs"]
    assert "Err(not_ported())" in reference["src/handlers.rs"]
    assert 'reqwest = { version = "0.13", default-features = false }' in reference["Cargo.toml"]


def test_reference_porting_lists_every_handler(reference):
    porting = reference["PORTING.md"]
    for handler in ("read_item", "create_item", "my_items"):
        assert f"→ `{handler}` in `src/handlers.rs`" in porting
    assert "### [ ] `common` → inline into the handlers that use it" in porting
    assert 'raise HTTPException(status_code=401, detail="bad token")' in porting


def test_sample_types(sample):
    _, files = sample
    models = files["src/models.rs"]
    assert '#[serde(rename = "on-hold")]\n    OnHold,' in models
    assert "pub r#type: OrderType," in models
    assert '#[serde(rename = "customerId")]' in models
    assert "#[garde(inner(custom(gt_0_f64), custom(lt_1_f64)))]" in models
    assert "#[garde(dive)]\n    pub tags: Vec<Tag>," in models
    assert 'pattern(r#"^[a-z\\-]+$"#)' in models
    assert "Status::Active" in models
    assert "pub struct ReplaceOrderBody {" in models
    assert '#[serde(rename = "page-size")]' in models


def test_sample_routes(sample):
    _, files = sample
    handlers = files["src/handlers.rs"]
    assert "Path((shop_id, order_id)): Path<(i64, String)>" in handlers
    assert "headers: DeleteOrderHeaders," in handlers
    assert '#[post("/orders", responses(403 = "Forbidden"))]' in handlers
    assert '#[get("/shops/{shop_id}/orders/{order_id}", responses(404 = "Order not found"))]' in handlers
    assert '#[put("/orders/{order_id}", responses(409 = "Version conflict"))]' in handlers
    assert '#[delete("/orders/{order_id}")]' in handlers
    assert "pub async fn create_order(" in handlers and "-> Result<Created<Json<Receipt>>, HttpError>" in handlers
    assert "-> Result<NoContent, HttpError>" in handlers
    assert "use vetted::{Created, Form, HttpError, Json, NoContent, Path, Query, delete, get, post, put};" in handlers
    assert 'features = ["derive", "regex"]' in files["Cargo.toml"]


def test_sample_includes_router_routes_with_their_prefix(sample):
    _, files = sample
    assert '#[get("/api/v2/reports/{report_id}")]\npub async fn read_report(' in files["src/handlers.rs"]
    assert "handlers::read_report," in files["src/main.rs"]
    assert "### [ ] `Pagination` → inline into the handlers that use it" in files["PORTING.md"]
    assert "pub page: i64," in files["src/models.rs"]


def test_sample_shared_dependency_is_one_argument(sample):
    _, files = sample
    handlers = files["src/handlers.rs"]
    audit = handlers[handlers.index("pub async fn audit_order("):]
    audit = audit[:audit.index(") ->")]
    assert audit.count("ApiKey") == 1


def test_sample_security_and_forms(sample):
    _, files = sample
    security, handlers = files["src/security.rs"], files["src/handlers.rs"]
    assert "pub struct Token(pub String);" in security
    assert "pub struct ApiKeyCredential(pub Option<String>);" in security or "(pub Option<String>);" in security
    for helper in ("fn oauth2_token(", "fn http_bearer(", "fn api_key_query(", "fn api_key_cookie(", "fn rejection("):
        assert helper in security
    assert 'rejection(401, "Not authenticated", Some("Bearer"))' in security
    assert "Form(form): Form<LoginForm>" in handlers
    assert 'serde_urlencoded = "0.7"' in files["Cargo.toml"]


def test_sample_reports_what_it_skips(sample):
    _, files = sample
    porting = files["PORTING.md"]
    assert "cookies ['session'] are not read" in porting
    assert "`APIWebSocketRoute` at `/live` is not converted" in porting
    assert "Order.placed_at: `datetime` is kept as `String`" in porting


@pytest.mark.skipif(not shutil.which("cargo"), reason="needs cargo")
def test_sample_compiles_without_warnings(sample):
    out, _ = sample
    env = {**os.environ, "RUSTFLAGS": "-D warnings"}
    subprocess.run(["cargo", "clippy", "--quiet", "--", "-D", "warnings"], cwd=out, env=env, check=True)
