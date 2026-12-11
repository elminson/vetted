"""`fastapi2vetted port` against the reference app, with a stand-in `claude` that makes known edits."""
from __future__ import annotations

import json
import os
import shutil
import stat
import sys
import textwrap
from pathlib import Path

import pytest

from fastapi2vetted.cli import main as cli
from fastapi2vetted.port import pending, restore, snapshot

ROOT = Path(__file__).resolve().parents[3]
REF_DIR = ROOT / "conformance" / "fastapi_ref"

STUB = "-> Result<Json<ReadItem>, HttpError> {\n    Err(not_ported())\n}"
PORTED = "-> Result<Json<ReadItem>, HttpError> {\n    Ok(Json(ReadItem { item_id, q: query.q }))\n}"
WRONG = "-> Result<Json<ReadItem>, HttpError> {\n    Ok(Json(ReadItem { item_id: item_id + 1, q: query.q }))\n}"

FAKE_CLAUDE = """\
#!{python}
import json, os, pathlib, sys
prompt = sys.stdin.read()
plan = json.loads(pathlib.Path(os.environ["FAKE_PLAN"]).read_text())
calls = pathlib.Path(os.environ["FAKE_CALLS"])
calls.write_text(calls.read_text() + ("retry\\n" if "--resume" in sys.argv else "first\\n"))
if os.environ.get("FAKE_ERROR"):
    print(json.dumps({{"is_error": True, "terminal_reason": "api_error", "result": os.environ["FAKE_ERROR"]}}))
    raise SystemExit(0)
handlers = pathlib.Path("src/handlers.rs")
for old, new in plan.pop(0) if plan else []:
    handlers.write_text(handlers.read_text().replace(old, new))
pathlib.Path(os.environ["FAKE_PLAN"]).write_text(json.dumps(plan))
print(json.dumps({{"session_id": "s-1", "is_error": False, "total_cost_usd": 0.75}}))
"""

CHECK = textwrap.dedent("""\
    import json, os, sys, urllib.request
    base = os.environ["GATEWAY_URL"]
    with urllib.request.urlopen(base + "/items/42?q=hi") as res:
        assert json.load(res) == {"item_id": 42, "q": "hi"}, "wrong body"
    print("check ok")
""")


@pytest.fixture(scope="module")
def generated(tmp_path_factory):
    out = tmp_path_factory.mktemp("port") / "ref-api"
    assert cli(["main:app", "--app-dir", str(REF_DIR), "--out", str(out), "--vetted-path", str(ROOT)]) == 0
    return out


@pytest.fixture
def project(generated, tmp_path, monkeypatch):
    copy = tmp_path / "ref-api"
    shutil.copytree(generated, copy, ignore=shutil.ignore_patterns("target"))
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    fake = bin_dir / "claude"
    fake.write_text(FAKE_CLAUDE.format(python=sys.executable))
    fake.chmod(fake.stat().st_mode | stat.S_IEXEC)
    (tmp_path / "check.py").write_text(CHECK)
    (tmp_path / "calls").write_text("")
    monkeypatch.setenv("PATH", f"{bin_dir}{os.pathsep}{os.environ['PATH']}")
    monkeypatch.setenv("FAKE_CALLS", str(tmp_path / "calls"))
    monkeypatch.setenv("FAKE_PLAN", str(tmp_path / "plan.json"))
    return copy


def run_port(project: Path, plan: list, *extra: str) -> int:
    Path(os.environ["FAKE_PLAN"]).write_text(json.dumps(plan))
    check = f"{sys.executable} {project.parent / 'check.py'}"
    return cli(["port", "main:app", "--app-dir", str(REF_DIR), "--project", str(project),
                "--check", check, "--only", "read_item", *extra])


def calls() -> list[str]:
    return Path(os.environ["FAKE_CALLS"]).read_text().split()


def test_pending_lists_stubbed_handlers(project):
    assert pending(project) == ["read_item", "create_item", "my_items"]


def test_restore_undoes_edits_and_new_files(project):
    saved = snapshot(project)
    (project / "src" / "handlers.rs").write_text("broken")
    (project / "src" / "extra.rs").write_text("new")
    restore(project, saved)
    assert not (project / "src" / "extra.rs").exists()
    assert pending(project) == ["read_item", "create_item", "my_items"]


def test_ports_a_handler_that_passes_the_check(project):
    assert run_port(project, [[[STUB, PORTED]]]) == 0
    assert pending(project) == ["create_item", "my_items"]
    assert calls() == ["first"]
    assert "### [x] `GET /items/{item_id}` → `read_item`" in (project / "PORTING.md").read_text()


def test_retries_with_the_failure_then_succeeds(project, capsys):
    assert run_port(project, [[[STUB, WRONG]], [[WRONG, PORTED]]]) == 0
    assert calls() == ["first", "retry"]
    out = capsys.readouterr().out
    assert "  ported · $1.50" in out
    assert "Claude Code cost: $1.50 at API prices." in out
    assert pending(project) == ["create_item", "my_items"]


def test_undoes_a_port_that_never_passes(project):
    before = (project / "src" / "handlers.rs").read_text()
    assert run_port(project, [[[STUB, WRONG]], [], []], "--attempts", "2") == 1
    assert calls() == ["first", "retry"]
    assert (project / "src" / "handlers.rs").read_text() == before
    assert "### [ ] `GET /items/{item_id}`" in (project / "PORTING.md").read_text()


def test_refuses_a_failing_baseline(project, tmp_path):
    (tmp_path / "check.py").write_text("raise SystemExit(1)\n")
    assert run_port(project, [[[STUB, PORTED]]]) == 1
    assert calls() == []


def test_last_port_runs_the_check_without_fastapi(project, capsys):
    handlers = project / "src" / "handlers.rs"
    source = handlers.read_text()
    for name in ("create_item", "my_items"):
        start = source.index(f"pub async fn {name}(")
        end = source.index("Err(not_ported())", start)
        source = source[:end] + 'Err(HttpError::new(StatusCode::IM_A_TEAPOT, "elsewhere"))' + source[end + len("Err(not_ported())"):]
    handlers.write_text(source)
    assert run_port(project, [[[STUB, PORTED]]]) == 0
    assert pending(project) == []
    assert "The check passes with FastAPI off" in capsys.readouterr().out


def test_stops_at_once_when_claude_cannot_run(project, monkeypatch, capsys):
    monkeypatch.setenv("FAKE_ERROR", "Failed to authenticate")
    before = (project / "src" / "handlers.rs").read_text()
    assert run_port(project, [[[STUB, PORTED]]]) == 1
    assert calls() == ["first"]
    assert (project / "src" / "handlers.rs").read_text() == before
    assert "Claude Code could not run: Failed to authenticate" in capsys.readouterr().err


def test_interrupt_undoes_the_attempt(project, monkeypatch):
    from fastapi2vetted import port

    def interrupted(*_):
        (project / "src" / "half.rs").write_text("partial")
        raise KeyboardInterrupt

    monkeypatch.setattr(port, "verify", interrupted)
    before = (project / "src" / "handlers.rs").read_text()
    with pytest.raises(KeyboardInterrupt):
        run_port(project, [[[STUB, PORTED]]])
    assert not (project / "src" / "half.rs").exists()
    assert (project / "src" / "handlers.rs").read_text() == before
