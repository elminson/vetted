"""Send the same requests to FastAPI and vetted; fail if status or error locations differ.

With --validation-only, only the cases FastAPI rejects with 422 are compared.
"""
import json
import sys
import urllib.error
import urllib.request

CASES = [
    ("GET", "/items/5?q=hi", {}, None),
    ("GET", "/items/abc", {}, None),
    ("POST", "/items", {}, '{"name":"pen","price":2,"tax":0.5}'),
    ("POST", "/items", {}, '{"name":"","price":-1}'),
    ("POST", "/items", {}, '{"name":"x"}'),
    ("POST", "/items", {}, '{}'),
    ("POST", "/items", {}, '{"tax":1}'),
    ("POST", "/items", {}, '{"name":"' + "é" * 50 + '","price":1}'),
    ("POST", "/items", {}, '{"name":"x","price":1,"tax":-1}'),
    ("POST", "/items", {}, '{"name":"x","price":1e300,"tax":1e300}'),
    ("POST", "/items", {}, '{"name":'),
    ("POST", "/items", {}, '{"name":"' + "x" * 51 + '","price":1}'),
    ("GET", "/users/me/items", {"x-token": "secret"}, None),
    ("GET", "/users/me/items?limit=500", {"x-token": "secret"}, None),
    ("GET", "/users/me/items?skip=abc", {"x-token": "secret"}, None),
    ("GET", "/users/me/items", {"x-token": "nope"}, None),
    ("GET", "/users/me/items", {}, None),
]


def call(base, method, path, headers, body):
    """Returns (status, sorted error locations or the body for non-422 answers)."""
    data = body.encode() if body is not None else None
    req = urllib.request.Request(base + path, data=data, method=method, headers=headers)
    if data is not None:
        req.add_header("content-type", "application/json")
    try:
        with urllib.request.urlopen(req) as res:
            status, payload = res.status, json.load(res)
    except urllib.error.HTTPError as err:
        status, payload = err.code, json.load(err)
    if status == 422:
        locs = sorted(tuple(e["loc"][:2]) if e["type"] == "json_invalid" else tuple(e["loc"]) for e in payload["detail"])
        return status, [list(l[:1]) if l[0] == "body" and isinstance(l[-1], int) else list(l) for l in locs]
    return status, payload


def main(reference, candidate, validation_only=False):
    failures = checked = 0
    for method, path, headers, body in CASES:
        want = call(reference, method, path, headers, body)
        if validation_only and want[0] != 422:
            continue
        got = call(candidate, method, path, headers, body)
        checked += 1
        ok = want == got
        failures += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {method} {path} {body or ''}")
        if not ok:
            print(f"     fastapi: {want}\n     vetted:  {got}")
    print(f"\n{checked - failures}/{checked} cases match")
    return 1 if failures else 0


if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if a != "--validation-only"]
    sys.exit(main(args[0], args[1], "--validation-only" in sys.argv))
