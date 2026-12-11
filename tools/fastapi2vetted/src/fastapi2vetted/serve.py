"""`fastapi2vetted serve`: runs the generated Rust app in front of the FastAPI app."""
from __future__ import annotations

import argparse
import os
import shutil
import signal
import socket
import subprocess
import sys
import time
from pathlib import Path


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def wait_for_port(port: int, process: subprocess.Popen, timeout: float = 30, name: str = "FastAPI") -> None:
    """Blocks until something listens on the port, or fails if the process exits first."""
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if process.poll() is not None:
            raise SystemExit(f"{name} exited with code {process.returncode} before it started listening")
        with socket.socket() as sock:
            if sock.connect_ex(("127.0.0.1", port)) == 0:
                return
        time.sleep(0.1)
    raise SystemExit(f"{name} did not listen on port {port} within {timeout:.0f}s")


def start_fastapi(target: str, app_dir: str, port: int, **popen) -> subprocess.Popen:
    return subprocess.Popen([
        sys.executable, "-m", "uvicorn", target, "--app-dir", str(Path(app_dir).resolve()),
        "--host", "127.0.0.1", "--port", str(port), "--log-level", "warning",
    ], **popen)


def shut_down(*_) -> None:
    """Exits once; a second signal must not interrupt stopping the child processes."""
    for sig in (signal.SIGINT, signal.SIGTERM):
        signal.signal(sig, signal.SIG_IGN)
    raise SystemExit(0)


def stop(*processes: subprocess.Popen) -> None:
    for process in processes:
        if process.poll() is None:
            process.terminate()
    for process in processes:
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="fastapi2vetted serve",
        description="Serve the generated vetted app, forwarding routes that are not ported yet to FastAPI.",
    )
    parser.add_argument("target", help="the FastAPI app, as module:attribute (e.g. main:app)")
    parser.add_argument("--project", "-p", required=True, help="the Cargo project fastapi2vetted generated")
    parser.add_argument("--app-dir", default=".", help="directory to import the FastAPI app from (default: current)")
    parser.add_argument("--host", default="127.0.0.1", help="address to listen on (default: 127.0.0.1)")
    parser.add_argument("--port", type=int, default=8000, help="port to listen on (default: 8000)")
    parser.add_argument("--debug", action="store_true", help="build the Rust app without optimizations")
    args = parser.parse_args(argv)

    project = Path(args.project).resolve()
    if not (project / "Cargo.toml").exists():
        parser.error(f"{project} has no Cargo.toml; generate it first with `fastapi2vetted {args.target} --out {args.project}`")
    if not shutil.which("cargo"):
        parser.error("cargo is not installed; get it from https://rustup.rs")

    profile = [] if args.debug else ["--release"]
    print("Building the Rust app...", flush=True)
    subprocess.run(["cargo", "build", "--quiet", *profile], cwd=project, check=True)

    for sig in (signal.SIGINT, signal.SIGTERM):
        signal.signal(sig, shut_down)
    upstream_port = free_port()
    fastapi = start_fastapi(args.target, args.app_dir, upstream_port)
    rust = None
    try:
        wait_for_port(upstream_port, fastapi)
        env = {**os.environ, "ADDR": f"{args.host}:{args.port}", "FASTAPI_UPSTREAM": f"http://127.0.0.1:{upstream_port}"}
        rust = subprocess.Popen(["cargo", "run", "--quiet", *profile], cwd=project, env=env)
        print(f"FastAPI answers routes that are not ported yet, on 127.0.0.1:{upstream_port}.", flush=True)
        while fastapi.poll() is None and rust.poll() is None:
            time.sleep(0.2)
        failed = fastapi if fastapi.poll() is not None else rust
        print(f"{'FastAPI' if failed is fastapi else 'The Rust app'} exited with code {failed.returncode}", file=sys.stderr)
        return failed.returncode or 1
    finally:
        for sig in (signal.SIGINT, signal.SIGTERM):
            signal.signal(sig, signal.SIG_IGN)
        stop(*(p for p in (rust, fastapi) if p is not None))
