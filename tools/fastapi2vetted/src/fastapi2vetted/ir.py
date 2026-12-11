"""The intermediate description of a FastAPI app that the Rust renderer reads."""
from __future__ import annotations

from dataclasses import dataclass, field

RUST_KEYWORDS = {
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while", "abstract", "become", "box", "do", "final", "macro", "override", "priv",
    "typeof", "unsized", "virtual", "yield", "try", "gen",
}


def rust_ident(name: str) -> str:
    """A snake_case Rust identifier for a Python or wire name."""
    ident = "".join(c if c.isalnum() else "_" for c in name).strip("_").lower() or "field"
    if ident[0].isdigit():
        ident = "_" + ident
    return f"r#{ident}" if ident in RUST_KEYWORDS else ident


def snake(name: str) -> str:
    """snake_case for a CamelCase name."""
    out = "".join("_" + c.lower() if c.isupper() else c for c in name).lstrip("_")
    return rust_ident(out).removeprefix("r#")


def camel(name: str) -> str:
    """CamelCase for a snake_case or dotted Python name."""
    parts = [p for p in "".join(c if c.isalnum() else "_" for c in name).split("_") if p]
    joined = "".join(p[0].upper() + p[1:] for p in parts) or "Unnamed"
    return f"V{joined}" if joined[0].isdigit() else joined


@dataclass
class Field:
    ident: str
    wire: str
    rust_type: str
    garde: list[str] = field(default_factory=list)
    schemars: list[str] = field(default_factory=list)
    default: str | None = None
    doc: str | None = None


@dataclass
class Struct:
    name: str
    fields: list[Field]
    doc: str | None = None
    input: bool = False
    output: bool = False


@dataclass
class Variant:
    ident: str
    wire: str


@dataclass
class Enum:
    name: str
    variants: list[Variant]
    doc: str | None = None


@dataclass
class Header:
    ident: str
    wire: str
    required: bool


@dataclass
class Dependency:
    name: str
    struct: str
    headers: list[Header]
    source: str
    query_struct: str | None = None


@dataclass
class Route:
    method: str
    path: str
    handler: str
    args: list[str]
    output: str
    responses: list[tuple[int, str]]
    source: str
    notes: list[str] = field(default_factory=list)
    dependencies: list[str] = field(default_factory=list)


@dataclass
class App:
    title: str
    version: str
    target: str
    structs: list[Struct] = field(default_factory=list)
    enums: list[Enum] = field(default_factory=list)
    helpers: dict[str, str] = field(default_factory=dict)
    routes: list[Route] = field(default_factory=list)
    dependencies: list[Dependency] = field(default_factory=list)
    notes: list[str] = field(default_factory=list)
    garde_features: set[str] = field(default_factory=set)
    schemes: list = field(default_factory=list)
