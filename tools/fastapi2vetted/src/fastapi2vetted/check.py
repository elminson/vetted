"""Builds the generated app, runs it (in front of FastAPI or alone) and runs a check command against it."""
from __future__ import annotations

import os
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

from .serve import free_port, start_fastapi, stop, wait_for_port

TAIL = 120


@dataclass
class Result:
    ok: bool
    output: str = ""


def tail(text: str, lines: int = TAIL) -> str:
    return "\n".join(text.strip().splitlines()[-lines:])


def build(project: Path) -> Result:
    """`cargo build`, with the compiler's errors as output when it fails."""
    done = subprocess.run(["cargo", "build", "--quiet"], cwd=project, capture_output=True, text=True)
    return Result(done.returncode == 0, tail(done.stderr))


def run_check(project: Path, command: str, target: str, app_dir: str, with_fastapi: bool = True,
              timeout: float = 900) -> Result:
    """Runs `command` with GATEWAY_URL pointing at the Rust app; FastAPI answers what is not ported."""
    with tempfile.TemporaryFile("w+") as fastapi_log, tempfile.TemporaryFile("w+") as rust_log:
        processes: list[subprocess.Popen] = []
        try:
            env = dict(os.environ)
            if with_fastapi:
                upstream = free_port()
                processes.append(start_fastapi(target, app_dir, upstream, stdout=fastapi_log, stderr=fastapi_log))
                wait_for_port(upstream, processes[-1])
                env["FASTAPI_UPSTREAM"] = f"http://127.0.0.1:{upstream}"
            port = free_port()
            env["ADDR"] = f"127.0.0.1:{port}"
            processes.append(subprocess.Popen(["cargo", "run", "--quiet"], cwd=project, env=env,
                                              stdout=rust_log, stderr=rust_log))
            wait_for_port(port, processes[-1], timeout=120, name="The Rust app")
            check_env = {**os.environ, "GATEWAY_URL": f"http://127.0.0.1:{port}"}
            done = subprocess.run(command, shell=True, env=check_env, capture_output=True, text=True,
                                  timeout=timeout)
            output = tail(done.stdout + done.stderr)
            if done.returncode != 0:
                output += "\n\nRust app log:\n" + tail(read(rust_log), 40)
            return Result(done.returncode == 0, output)
        except SystemExit as failed:
            return Result(False, f"{failed}\n\nRust app log:\n{tail(read(rust_log), 40)}")
        except subprocess.TimeoutExpired:
            return Result(False, f"the check did not finish within {timeout:.0f}s")
        except OSError as error:
            return Result(False, f"could not start the app or the check: {error}")
        finally:
            stop(*processes)


def read(log) -> str:
    log.seek(0)
    return log.read()
