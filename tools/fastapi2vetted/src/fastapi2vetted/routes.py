"""Reads FastAPI routes and dependencies into the intermediate description."""
from __future__ import annotations

import http
import inspect
import re

from fastapi import FastAPI, params, routing
from fastapi.dependencies.models import Dependant
from fastapi.routing import APIRoute
from pydantic import BaseModel

from fastapi.security.base import SecurityBase

from .ir import App, Dependency, Header, Route, Struct, camel, rust_ident
from .security import read_scheme
from .types import TypeMapper, split_optional, unwrap

METHODS = ("GET", "POST", "PUT", "PATCH", "DELETE")
EXCEPTION = re.compile(r"HTTPException\(([^)]*)\)", re.S)
STATUS = re.compile(r"(?:status_code\s*=\s*)?(?:status\.HTTP_)?(\d{3})")
DETAIL = re.compile(r"detail\s*=\s*([\"'])(.*?)\1", re.S)


def source_of(fn) -> str:
    try:
        return inspect.getsource(fn).rstrip()
    except (OSError, TypeError):
        return ""


def raised_statuses(source: str) -> list[tuple[int, str]]:
    """Statuses and details of the `HTTPException`s a function raises."""
    found = []
    for args in EXCEPTION.findall(source):
        code = STATUS.search(args)
        if not code:
            continue
        detail = DETAIL.search(args)
        status = int(code.group(1))
        found.append((status, detail.group(2) if detail else http.HTTPStatus(status).phrase))
    return found


class FlatParams:
    """Every parameter of a route and its dependencies, each name once."""

    def __init__(self, dependant: Dependant):
        self.path_params, self.query_params, self.header_params = [], [], []
        self.cookie_params, self.body_params = [], []
        for node in [dependant, *sub_dependencies(dependant)]:
            for kind in ("path_params", "query_params", "header_params", "cookie_params", "body_params"):
                mine = getattr(self, kind)
                seen = {p.alias for p in mine}
                mine.extend(p for p in getattr(node, kind) if p.alias not in seen)


def api_routes(fastapi_app: FastAPI):
    """Every route with its effective path, including routes of included routers.

    Newer FastAPI keeps included routers nested and exposes their effective routes through
    `iter_route_contexts`; older versions copy them into `app.routes` with the prefix applied.
    """
    iterate = getattr(routing, "iter_route_contexts", None)
    return list(iterate(fastapi_app.routes)) if iterate else list(fastapi_app.routes)


def is_api_route(route) -> bool:
    return isinstance(getattr(route, "original_route", route), APIRoute)


def sub_dependencies(dependant: Dependant):
    for sub in dependant.dependencies:
        yield sub
        yield from sub_dependencies(sub)


class RouteReader:
    """Fills an App with the routes, dependencies and models of a FastAPI app."""

    def __init__(self, app: App):
        self.app = app
        self.types = TypeMapper(app)
        self._handlers: set[str] = set()
        self._deps: dict[object, Dependency] = {}
        self._schemes: dict[int, str] = {}

    def read(self, fastapi_app: FastAPI) -> App:
        builtin = {fastapi_app.openapi_url, fastapi_app.docs_url, fastapi_app.redoc_url,
                   fastapi_app.swagger_ui_oauth2_redirect_url}
        for route in api_routes(fastapi_app):
            if is_api_route(route):
                methods = [m for m in METHODS if m in route.methods]
                for method in methods:
                    self.route(route, method, len(methods) > 1)
                for method in sorted(route.methods - set(METHODS) - {"HEAD", "OPTIONS"}):
                    self.app.notes.append(f"`{method} {route.path}`: only GET, POST, PUT, PATCH and DELETE are converted.")
            elif getattr(route, "path", None) not in builtin:
                kind = type(getattr(route, "original_route", route)).__name__
                self.app.notes.append(f"`{kind}` at `{getattr(route, 'path', '?')}` is not converted (websockets, mounts and plain Starlette routes).")
        return self.app

    def route(self, route, method: str, suffix: bool) -> None:
        name = route.endpoint.__name__ + (f"_{method.lower()}" if suffix else "")
        handler = self._unique(rust_ident(name))
        notes: list[str] = []
        flat = FlatParams(route.dependant)
        args = self.dependency_args(route, handler, notes)
        args += self.path_args(route, flat, notes)
        args += self.query_args(flat, handler, notes)
        args += self.body_args(flat, handler, notes)
        if flat.cookie_params:
            notes.append(f"cookies {[p.alias for p in flat.cookie_params]} are not read; use `axum_extra::extract::CookieJar`.")
        output = self.output(route, handler, notes)
        sources = [source_of(route.endpoint)] + [source_of(d.call) for d in sub_dependencies(route.dependant)]
        statuses = {code: text for src in reversed(sources) for code, text in raised_statuses(src)}
        for code, spec in route.responses.items():
            if str(code).isdigit():
                statuses[int(code)] = (spec or {}).get("description") or http.HTTPStatus(int(code)).phrase
        self.app.routes.append(Route(
            method=method,
            path=re.sub(r"\{(\w+):path\}", r"{*\1}", route.path),
            handler=handler,
            args=args,
            output=output,
            responses=sorted((c, t) for c, t in statuses.items() if c not in (200, 422)),
            source=sources[0],
            notes=notes,
            dependencies=[self._deps[d.call].name for d in sub_dependencies(route.dependant) if d.call in self._deps],
        ))

    def dependency_args(self, route: APIRoute, handler: str, notes: list[str]) -> list[str]:
        """Extractor arguments for dependencies, plus headers declared on the route itself."""
        args = []
        if route.dependant.header_params:
            struct = camel(handler) + "Headers"
            self._deps[route.endpoint] = Dependency(handler, struct, self._headers(route.dependant), "")
            self.app.dependencies.append(self._deps[route.endpoint])
            args.append(f"headers: {struct}")
        for sub in sub_dependencies(route.dependant):
            call = sub.call
            if call is None:
                continue
            if isinstance(call, SecurityBase):
                struct = self.scheme(call, sub.name)
                if struct is None:
                    notes.append(f"`{type(call).__name__}` security dependency is not converted; write an extractor for it.")
                elif not any(arg.endswith(f": {struct}") for arg in args):
                    args.append(f"{rust_ident(sub.name or 'credential')}: {struct}")
                continue
            if not inspect.isfunction(call) and not inspect.ismethod(call) and not inspect.isclass(call):
                notes.append(f"`{type(call).__name__}` dependency is not converted; port it as an extractor.")
                continue
            dep = self._deps.get(call)
            if dep is None:
                library = inspect.isclass(call) and call.__module__.split(".")[0] in ("fastapi", "starlette")
                dep = Dependency(call.__name__, camel(call.__name__) if sub.header_params else "",
                                 self._headers(sub), "" if library else source_of(call))
                self._deps[call] = dep
                self.app.dependencies.append(dep)
            if dep.struct and not any(arg.endswith(f": {dep.struct}") for arg in args):
                args.append(f"{rust_ident(sub.name or call.__name__)}: {dep.struct}")
        return args

    def scheme(self, call, name: str | None) -> str | None:
        """The extractor struct for a security object, generated once per object."""
        if id(call) not in self._schemes:
            taken = {s.name for s in self.app.structs} | {d.struct for d in self.app.dependencies}
            struct = camel(name or type(call).__name__)
            while struct in taken or struct in self._schemes.values():
                struct += "Credential"
            scheme = read_scheme(call, struct)
            if scheme is None:
                return None
            self.app.schemes.append(scheme)
            self._schemes[id(call)] = struct
        return self._schemes[id(call)]

    def _headers(self, dependant: Dependant) -> list[Header]:
        return [Header(rust_ident(p.name), p.alias.lower(), p.field_info.is_required()) for p in dependant.header_params]

    def path_args(self, route: APIRoute, flat: FlatParams, notes: list[str]) -> list[str]:
        order = re.findall(r"\{(\w+)(?::\w+)?\}", route.path)
        params = sorted(flat.path_params, key=lambda p: order.index(p.alias) if p.alias in order else len(order))
        if not params:
            return []
        idents = [rust_ident(p.name) for p in params]
        types = [self.types.rust_type(p.field_info.annotation, notes, f"path `{p.alias}`") for p in params]
        if any(p.field_info.metadata for p in params):
            notes.append("path parameter constraints (`Path(ge=...)`) are not checked; validate them in the handler.")
        if len(params) == 1:
            return [f"Path({idents[0]}): Path<{types[0]}>"]
        return [f"Path(({', '.join(idents)})): Path<({', '.join(types)})>"]

    def query_args(self, flat: FlatParams, handler: str, notes: list[str]) -> list[str]:
        if not flat.query_params:
            return []
        name = self._struct_name(camel(handler) + "Query")
        fields = [self.types.field(p.name, p.alias, p.field_info.annotation, p.field_info, name) for p in flat.query_params]
        for f in fields:
            if f.rust_type.removeprefix("Option<").startswith("Vec<"):
                notes.append(f"query `{f.wire}` is a list; vetted's `Query` does not collect repeated keys.")
        self.app.structs.append(Struct(name=name, fields=fields, input=True))
        return [f"Query(query): Query<{name}>"]

    def body_args(self, flat: FlatParams, handler: str, notes: list[str]) -> list[str]:
        body = flat.body_params
        if not body:
            return []
        if any(isinstance(p.field_info, params.File) for p in body):
            notes.append("file uploads are not converted; read them with `axum::extract::Multipart`.")
            return []
        if all(isinstance(p.field_info, params.Form) for p in body):
            name = self._struct_name(camel(handler) + "Form")
            fields = [self.types.field(p.name, p.alias, p.field_info.annotation, p.field_info, name) for p in body]
            self.app.structs.append(Struct(name=name, fields=fields, input=True))
            return [f"Form(form): Form<{name}>"]
        single = body[0]
        annotation, _ = unwrap(single.field_info.annotation)
        embed = getattr(single.field_info, "embed", False)
        if len(body) == 1 and not embed:
            inner, _ = split_optional(annotation)
            if isinstance(inner, type) and issubclass(inner, BaseModel):
                model = self.types.model(inner, input=True, output=False).name
                return [f"Json({rust_ident(single.name)}): Json<{model}>"]
            notes.append(f"the body `{single.name}` is not a Pydantic model; wrap it in one to validate it.")
            return []
        name = self._struct_name(camel(handler) + "Body")
        fields = [self.types.field(p.name, p.alias, p.field_info.annotation, p.field_info, name) for p in body]
        self.app.structs.append(Struct(name=name, fields=fields, input=True))
        for f in fields:
            self.types.rust_type(next(p for p in body if p.alias == f.wire).field_info.annotation, notes, name, input=True)
        return [f"Json(body): Json<{name}>"]

    def output(self, route: APIRoute, handler: str, notes: list[str]) -> str:
        code = route.status_code or 200
        if code == 204:
            return "Result<NoContent, HttpError>"
        model = route.response_model
        rust = "serde_json::Value" if model is None else self.types.rust_type(model, notes, f"{handler} response", output=True)
        body = f"Json<{rust}>"
        if code < 200:
            notes.append(f"FastAPI answers {code}; vetted only sends 200 to 599, so this answers 200.")
        elif code != 200:
            body = {201: f"Created<{body}>", 202: f"Accepted<{body}>"}.get(code, f"Status<{code}, {body}>")
        return f"Result<{body}, HttpError>"

    def _unique(self, name: str) -> str:
        candidate, n = name, 2
        while candidate in self._handlers:
            candidate, n = f"{name}_{n}", n + 1
        self._handlers.add(candidate)
        return candidate

    def _struct_name(self, name: str) -> str:
        taken = {s.name for s in self.app.structs}
        candidate, n = name, 2
        while candidate in taken:
            candidate, n = f"{name}{n}", n + 1
        return candidate
