"""Send the same requests to FastAPI and typeroute; fail if status or error locations differ."""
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


def main(reference, candidate):
    failures = 0
    for method, path, headers, body in CASES:
        want, got = call(reference, method, path, headers, body), call(candidate, method, path, headers, body)
        ok = want == got
        failures += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {method} {path} {body or ''}")
        if not ok:
            print(f"     fastapi:   {want}\n     typeroute: {got}")
    print(f"\n{len(CASES) - failures}/{len(CASES)} cases match")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1], sys.argv[2]))
