"""Turns Pydantic field constraints and defaults into garde, schemars and serde attributes."""
from __future__ import annotations

import enum
import json

from pydantic.fields import FieldInfo
from pydantic_core import PydanticUndefined

from .ir import App, Field, camel, snake

KEYS = ("min_length", "max_length", "gt", "ge", "lt", "le", "multiple_of", "pattern")
DEFAULTABLE = ("Vec<", "std::collections::HashMap<", "Option<", "String")


def constraints(metadata: list) -> dict:
    """Collects annotated-types and Pydantic constraints into one dict."""
    found: dict = {}
    for item in metadata:
        if isinstance(item, FieldInfo):
            found.update(constraints(item.metadata))
            continue
        for key in KEYS:
            value = getattr(item, key, None)
            if value is not None:
                found[key] = value
    return found


def number(value, rust: str) -> str:
    """A Rust literal of the field's numeric type."""
    if rust == "f64":
        text = repr(float(value))
        return text if any(c in text for c in ".e") else text + ".0"
    return str(int(value))


def base_type(rust: str) -> str:
    return rust[len("Option<"):-1] if rust.startswith("Option<") else rust


def field_rules(app: App, ident: str, wire: str, rust: str, inner, optional: bool,
                metadata: list, info: FieldInfo | None, owner: str, notes: list[str]) -> Field:
    """Builds a Field whose garde rules match the Pydantic constraints."""
    base = base_type(rust)
    found = constraints(metadata)
    rules: list[str] = []
    hints: list[str] = []
    where = f"{owner}.{wire}"

    if "min_length" in found or "max_length" in found:
        bounds = ", ".join(f"{k[:3]} = {found[k]}" for k in ("min_length", "max_length") if k in found)
        mode = "chars, " if base == "String" else ""
        rules.append(f"length({mode}{bounds})")
        if optional:
            hints.append(f"length({bounds})")
    if base in ("i64", "f64"):
        bounds = ", ".join(f"{name} = {number(found[k], base)}" for k, name in (("ge", "min"), ("le", "max")) if k in found)
        if bounds:
            rules.append(f"range({bounds})")
            if optional:
                hints.append(f"range({bounds})")
        for key, word, keyword in (("gt", "greater", "exclusiveMinimum"), ("lt", "less", "exclusiveMaximum")):
            if key in found:
                rules.append(f"custom({bound_helper(app, key, word, found[key], base)})")
                hints.append(f'extend("{keyword}" = {number(found[key], base)})')
    if "pattern" in found:
        pattern = found["pattern"]
        rules.append(f'pattern(r#"{pattern}"#)')
        if optional:
            hints.append(f'pattern(r#"{pattern}"#)')
        app.garde_features.add("regex")
    if getattr(inner, "__name__", "") in ("EmailStr", "NameEmail"):
        rules.append("email")
        app.garde_features.add("email")
    if "multiple_of" in found:
        notes.append(f"{where}: `multiple_of={found['multiple_of']}` is not checked; add a garde `custom` rule.")

    nested = base.split("<")[-1].rstrip(">") in {s.name for s in app.structs}
    if nested:
        rules.append("dive")
    if optional and rules and not nested:
        rules = [f"inner({', '.join(rules)})"]
    return Field(
        ident=ident,
        wire=wire,
        rust_type=rust,
        garde=rules or ["skip"],
        schemars=hints,
        default=serde_default(app, info, rust, ident, owner, notes),
        doc=(info.description if info else None),
    )


def bound_helper(app: App, key: str, word: str, value, rust: str) -> str:
    """Registers a garde custom fn for an exclusive bound and returns its name."""
    label = number(value, rust).removesuffix(".0").replace("-", "neg").replace(".", "_").replace("+", "")
    name = f"{key}_{label}_{rust}"
    literal = number(value, rust)
    app.helpers[name] = (
        f"fn {name}(value: &{rust}, _: &()) -> garde::Result {{\n"
        f"    if *value {'>' if key == 'gt' else '<'} {literal} {{\n"
        f"        Ok(())\n"
        f"    }} else {{\n"
        f"        Err(garde::Error::new(\"Input should be {word} than {value}\"))\n"
        f"    }}\n"
        f"}}"
    )
    return name


def serde_default(app: App, info: FieldInfo | None, rust: str, ident: str, owner: str, notes: list[str]) -> str | None:
    """The `#[serde(default...)]` value for an optional input field, if it needs one."""
    if info is None or info.is_required():
        return None
    if info.default_factory is not None:
        if rust.startswith(DEFAULTABLE):
            return "default"
        notes.append(f"{owner}.{ident}: its `default_factory` was not ported; the field is required.")
        return None
    value = info.default
    if value is None or value is PydanticUndefined:
        return None
    if value in (0, 0.0, False, "") and not isinstance(value, enum.Enum) or value in ([], {}):
        return "default"
    literal = default_literal(value, rust)
    if literal is None:
        notes.append(f"{owner}.{ident}: default `{value!r}` was not ported; the field is required.")
        return None
    name = f"{snake(owner)}_{ident.removeprefix('r#')}_default"
    app.helpers[name] = f"fn {name}() -> {rust} {{\n    {literal}\n}}"
    return f'default = "{name}"'


def default_literal(value, rust: str) -> str | None:
    base = base_type(rust)
    if isinstance(value, enum.Enum) and isinstance(value.value, str):
        return f"{base}::{camel(value.name.lower())}"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (int, float)) and base in ("i64", "f64"):
        literal = number(value, base)
        return f"Some({literal})" if rust.startswith("Option<") else literal
    if isinstance(value, str) and base == "String":
        literal = f"{json.dumps(value, ensure_ascii=False)}.into()"
        return f"Some({literal})" if rust.startswith("Option<") else literal
    return None
