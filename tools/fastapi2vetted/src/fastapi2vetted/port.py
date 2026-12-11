"""`fastapi2vetted port`: Claude Code ports each handler's logic, and the check proves it behaves like FastAPI."""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import subprocess
import sys
from pathlib import Path

from .check import Result, build, run_check, tail
from .porting import GUIDE
from .serve import shut_down

TOOLS = ",".join([
    "Read", "Edit", "Write", "Glob", "Grep",
    "Bash(cargo build *)", "Bash(cargo check *)", "Bash(cargo clippy *)", "Bash(cargo add *)", "Bash(cargo fmt *)",
    "WebFetch(domain:raw.githubusercontent.com)",
])
HANDLER = re.compile(r"^pub async fn (\w+)\(", re.M)

PROMPT = """Port the handler `{name}` of this vetted (Rust) project from its FastAPI original.

- `{name}` in src/handlers.rs returns `Err(not_ported())`. Replace that with the real logic, so it answers
  exactly like FastAPI: same status codes, same JSON bodies, same side effects (database writes, emails).
- The original Python is in PORTING.md under `{name}`. The whole FastAPI app is in {app_dir}: read its models,
  database helpers, security and settings there. The vetted guide is at {guide}.
- Keep the handler's name and route attribute. Change its arguments as needed: add `State`, the extractors in
  src/security.rs, or your own extractors for dependencies such as the current user.
- Put state shared by handlers (a database pool, settings, keys) in one `AppState`, built once in main.rs from
  the same environment variables the Python app reads. Reuse what earlier ports added; do not duplicate it.
- Use `vetted::HttpError` with the same detail strings as the Python `HTTPException`s.
- Leave the other handlers alone; the ones that still return `not_ported()` are ported later.
- Add crates with `cargo add`. Finish when `cargo build` succeeds without warnings in the code you wrote.

Do not run the app or its tests: after you finish, fastapi2vetted checks your port against the FastAPI app."""

RETRY = """The check failed after your port of `{name}`. Fix it. Its output:

```
{output}
```"""


def pending(project: Path) -> list[str]:
    """Handlers in src/handlers.rs whose body still returns `not_ported()`."""
    source = (project / "src" / "handlers.rs").read_text()
    starts = [(m.start(), m.group(1)) for m in HANDLER.finditer(source)]
    bodies = [(name, source[start:next_start]) for (start, name), (next_start, _) in
              zip(starts, starts[1:] + [(len(source), "")])]
    return [name for name, body in bodies if "not_ported()" in body]


def snapshot(project: Path) -> dict[Path, bytes]:
    return {path: path.read_bytes() for path in project_files(project)}


def restore(project: Path, saved: dict[Path, bytes]) -> None:
    for path in project_files(project):
        if path not in saved:
            path.unlink()
    for path, data in saved.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)


def project_files(project: Path) -> list[Path]:
    skip = {"target", ".git"}
    return [p for p in project.rglob("*") if p.is_file() and not skip & set(p.relative_to(project).parts)]


def tick(project: Path, name: str) -> None:
    porting = project / "PORTING.md"
    if porting.exists():
        text = re.sub(rf"^### \[ \] (`[^`]*` → `{name}` )", r"### [x] \1", porting.read_text(), flags=re.M)
        porting.write_text(text)


class ClaudeError(Exception):
    """Claude Code could not run at all (not logged in, no network), as opposed to a port that fails its check."""


def ask_claude(prompt: str, project: Path, app_dir: Path, session: str | None,
               model: str | None) -> tuple[str | None, float]:
    """Runs one Claude Code turn in the project; returns the session id to continue it and the turn's cost."""
    command = ["claude", "-p", "--output-format", "json", "--permission-mode", "acceptEdits",
               "--allowedTools", TOOLS, "--add-dir", str(app_dir)]
    if session:
        command += ["--resume", session]
    if model:
        command += ["--model", model]
    env = {k: v for k, v in os.environ.items() if k != "CLAUDECODE"}
    done = subprocess.run(command, input=prompt, cwd=project, env=env, capture_output=True, text=True,
                          timeout=3600)
    try:
        answer = json.loads(done.stdout)
    except json.JSONDecodeError:
        raise ClaudeError(tail(done.stderr or done.stdout, 5) or f"exit code {done.returncode}") from None
    if answer.get("is_error") and answer.get("terminal_reason") == "api_error":
        raise ClaudeError(answer.get("result") or "API error")
    return answer.get("session_id") or session, float(answer.get("total_cost_usd") or 0)


def verify(project: Path, name: str, args) -> Result:
    built = build(project)
    if not built.ok:
        return Result(False, "cargo build failed:\n" + built.output)
    if name in pending(project):
        return Result(False, f"`{name}` still returns `not_ported()`.")
    if not args.check:
        return Result(True)
    return run_check(project, args.check, args.target, args.app_dir)


def port_one(project: Path, name: str, args, costs: dict[str, float]) -> bool:
    """Ports one handler, adding what each Claude Code turn cost to `costs[name]`."""
    saved = snapshot(project)
    session, prompt = None, PROMPT.format(name=name, app_dir=Path(args.app_dir).resolve(), guide=GUIDE)
    for attempt in range(1, args.attempts + 1):
        print(f"  attempt {attempt}/{args.attempts}...", flush=True)
        try:
            session, cost = ask_claude(prompt, project, Path(args.app_dir).resolve(), session, args.model)
            costs[name] = costs.get(name, 0) + cost
            result = verify(project, name, args)
        except (ClaudeError, KeyboardInterrupt, SystemExit):
            restore(project, saved)
            raise
        if result.ok:
            tick(project, name)
            return True
        prompt = RETRY.format(name=name, output=result.output)
    restore(project, saved)
    return False


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="fastapi2vetted port",
        description="Port each handler's logic to Rust with Claude Code, checking every port against FastAPI.",
    )
    parser.add_argument("target", help="the FastAPI app, as module:attribute (e.g. main:app)")
    parser.add_argument("--project", "-p", required=True, help="the Cargo project fastapi2vetted generated")
    parser.add_argument("--app-dir", default=".", help="directory to import the FastAPI app from (default: current)")
    parser.add_argument("--check", help="command that tests the app at $GATEWAY_URL (e.g. your test suite)")
    parser.add_argument("--only", help="comma-separated handlers to port (default: every one not ported)")
    parser.add_argument("--attempts", type=int, default=3, help="tries per handler before giving up (default: 3)")
    parser.add_argument("--model", help="Claude model to use (default: Claude Code's)")
    args = parser.parse_args(argv)

    project = Path(args.project).resolve()
    if not (project / "src" / "handlers.rs").exists():
        parser.error(f"{project} has no src/handlers.rs; generate it first with `fastapi2vetted {args.target} --out {args.project}`")
    for tool, url in (("cargo", "https://rustup.rs"), ("claude", "https://claude.com/claude-code")):
        if not shutil.which(tool):
            parser.error(f"{tool} is not installed; get it from {url}")
    todo = pending(project)
    if args.only:
        wanted = [n.strip() for n in args.only.split(",")]
        unknown = [n for n in wanted if n not in todo]
        if unknown:
            parser.error(f"not pending: {', '.join(unknown)} (pending: {', '.join(todo) or 'none'})")
        todo = wanted

    if args.check:
        print("Checking the app before porting...", flush=True)
        before = verify_baseline(project, args)
        if not before.ok:
            print(f"The check fails before anything is ported; fix that first:\n{before.output}", file=sys.stderr)
            return 1
    else:
        print("No --check given: each port is only built, not compared with FastAPI.", flush=True)

    signal.signal(signal.SIGTERM, shut_down)
    ported, failed, costs = [], [], {}
    try:
        for index, name in enumerate(todo, 1):
            print(f"[{index}/{len(todo)}] {name}", flush=True)
            try:
                done = port_one(project, name, args, costs)
            except ClaudeError as error:
                print(f"Claude Code could not run: {error}\nFix that (for example run `claude` and /login), then run this again.",
                      file=sys.stderr)
                return 1
            (ported if done else failed).append(name)
            print(f"  {'ported' if done else 'not ported; changes undone'} · {dollars(costs.get(name, 0))}", flush=True)
    finally:
        if costs:
            print(f"\nClaude Code cost: {dollars(sum(costs.values()))} at API prices.", flush=True)

    print(f"Ported {len(ported)} of {len(todo)}." + (f" Not ported: {', '.join(failed)}." if failed else ""))
    if not pending(project) and args.check:
        alone = run_check(project, args.check, args.target, args.app_dir, with_fastapi=False)
        print("The check passes with FastAPI off: the app runs entirely in Rust." if alone.ok
              else f"Every handler is ported, but the check fails with FastAPI off:\n{alone.output}")
        return 0 if alone.ok else 1
    return 0 if not failed else 1


def dollars(amount: float) -> str:
    return f"${amount:,.2f}"


def verify_baseline(project: Path, args) -> Result:
    built = build(project)
    if not built.ok:
        return Result(False, "cargo build failed:\n" + built.output)
    return run_check(project, args.check, args.target, args.app_dir)
