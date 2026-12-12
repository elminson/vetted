"""Command line: `fastapi2vetted main:app --out my-api`."""
from __future__ import annotations

import argparse
import importlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

from fastapi import FastAPI

from .gateway import GATEWAY_RS
from .ir import App
from .porting import porting_md
from .render import cargo_toml, deps_rs, handlers_rs, main_rs, models_rs
from .routes import RouteReader
from .security import security_rs


def load_app(target: str, app_dir: str) -> FastAPI:
    """Imports `module:attribute` the way uvicorn does."""
    module_name, _, attribute = target.partition(":")
    sys.path.insert(0, str(Path(app_dir).resolve()))
    obj = importlib.import_module(module_name)
    for part in (attribute or "app").split("."):
        obj = getattr(obj, part)
    if not isinstance(obj, FastAPI):
        raise SystemExit(f"{target} is a {type(obj).__name__}, not a FastAPI app")
    return obj


def convert(fastapi_app: FastAPI, target: str) -> App:
    app = App(title=fastapi_app.title, version=fastapi_app.version, target=target)
    return RouteReader(app).read(fastapi_app)


def write_project(app: App, out: Path, crate: str, vetted: str) -> list[Path]:
    """Writes the Cargo project and returns the files it wrote."""
    files = {
        "Cargo.toml": cargo_toml(app, crate, vetted),
        ".gitignore": "target/\n",
        "PORTING.md": porting_md(app),
        "src/main.rs": main_rs(app),
        "src/gateway.rs": GATEWAY_RS,
        "src/models.rs": models_rs(app),
        "src/handlers.rs": handlers_rs(app),
    }
    if any(d.struct for d in app.dependencies):
        files["src/deps.rs"] = deps_rs(app)
    if app.schemes:
        files["src/security.rs"] = security_rs(app.schemes)
    written = []
    for name, text in files.items():
        path = out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        written.append(path)
    if shutil.which("cargo"):
        subprocess.run(["cargo", "fmt"], cwd=out, check=False, capture_output=True)
    return written


def crate_name(out: Path) -> str:
    name = "".join(c if c.isalnum() else "-" for c in out.resolve().name.lower()).strip("-")
    return name or "api"


def main(argv: list[str] | None = None) -> int:
    argv = sys.argv[1:] if argv is None else argv
    if argv[:1] == ["serve"]:
        from .serve import main as serve
        return serve(argv[1:])
    if argv[:1] == ["port"]:
        from .port import main as port
        return port(argv[1:])
    parser = argparse.ArgumentParser(
        prog="fastapi2vetted",
        description="Convert a FastAPI app into a vetted (Rust) project.",
        epilog="Then `fastapi2vetted serve` runs it in front of the FastAPI app, and `fastapi2vetted port` ports the handlers with Claude Code.",
    )
    parser.add_argument("target", help="the app to convert, as module:attribute (e.g. main:app)")
    parser.add_argument("--out", "-o", required=True, help="directory for the generated Cargo project")
    parser.add_argument("--app-dir", default=".", help="directory to import the app from (default: current)")
    parser.add_argument("--name", help="crate name (default: the output directory's name)")
    parser.add_argument("--vetted-path", help="use a local vetted checkout instead of crates.io")
    parser.add_argument("--force", action="store_true", help="write into a directory that is not empty")
    args = parser.parse_args(argv)

    out = Path(args.out)
    if out.exists() and any(out.iterdir()) and not args.force:
        parser.error(f"{out} is not empty; pass --force to write into it")
    app = convert(load_app(args.target, args.app_dir), args.target)
    vetted = json.dumps("0.2.2") if not args.vetted_path else f"{{ path = {json.dumps(str(Path(args.vetted_path).resolve()))} }}"
    write_project(app, out, args.name or crate_name(out), vetted)

    print(f"Wrote {out}: {len(app.routes)} routes, {len(app.structs)} structs, {len(app.enums)} enums.")
    todo = len(app.routes) + len([d for d in app.dependencies if d.source]) + len(set(app.notes))
    print(f"Next: cd {out} && cargo run, then work through PORTING.md ({todo} items).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
