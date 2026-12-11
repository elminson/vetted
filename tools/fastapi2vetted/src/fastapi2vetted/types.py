"""Maps Python annotations and Pydantic models to Rust types, structs and enums."""
from __future__ import annotations

import collections.abc
import datetime
import decimal
import enum
import types
import typing
import uuid

from pydantic import BaseModel

from .ir import App, Enum, Struct, Variant, camel, rust_ident
from .rules import field_rules

SCALARS = {str: "String", int: "i64", float: "f64", bool: "bool", bytes: "String"}
AS_STRING = (datetime.datetime, datetime.date, datetime.time, datetime.timedelta, uuid.UUID, decimal.Decimal)


def unwrap(annotation) -> tuple[object, list]:
    """Strips `Annotated[...]` and returns the bare type plus its metadata."""
    metadata: list = []
    while typing.get_origin(annotation) is typing.Annotated:
        annotation, *extra = typing.get_args(annotation)
        metadata.extend(extra)
    return annotation, metadata


def split_optional(annotation) -> tuple[object, bool]:
    """Returns the inner type of `X | None` and whether it was optional."""
    if typing.get_origin(annotation) in (typing.Union, types.UnionType):
        args = [a for a in typing.get_args(annotation) if a is not type(None)]
        if len(args) == 1 and len(args) < len(typing.get_args(annotation)):
            return args[0], True
    return annotation, False


class TypeMapper:
    """Turns annotations into Rust type names, registering models and enums on the app."""

    def __init__(self, app: App):
        self.app = app
        self._structs: dict[type, Struct] = {}
        self._enums: dict[object, Enum] = {}

    def rust_type(self, annotation, notes: list[str], where: str, *, input: bool = False, output: bool = False) -> str:
        annotation, _ = unwrap(annotation)
        inner, optional = split_optional(annotation)
        if optional:
            return f"Option<{self.rust_type(inner, notes, where, input=input, output=output)}>"
        origin, args = typing.get_origin(annotation), typing.get_args(annotation)
        if annotation in SCALARS:
            return SCALARS[annotation]
        if annotation is typing.Any or annotation is object:
            return "serde_json::Value"
        if isinstance(annotation, type) and issubclass(annotation, BaseModel):
            return self.model(annotation, input=input, output=output).name
        if isinstance(annotation, type) and issubclass(annotation, enum.Enum):
            return self.enum(annotation, notes, where)
        if origin is typing.Literal:
            return self.literal(args, notes, where)
        if isinstance(annotation, type) and issubclass(annotation, AS_STRING):
            notes.append(f"{where}: `{annotation.__name__}` is kept as `String`; parse it (chrono, uuid, rust_decimal) if the logic needs the value.")
            return "String"
        if getattr(annotation, "__name__", "") in ("EmailStr", "NameEmail", "AnyUrl", "HttpUrl"):
            return "String"
        if origin in (list, set, frozenset, tuple, collections.abc.Sequence) or annotation in (list, set):
            item = args[0] if args else typing.Any
            return f"Vec<{self.rust_type(item, notes, where, input=input, output=output)}>"
        if origin is dict or annotation is dict:
            value = args[1] if len(args) == 2 else typing.Any
            return f"std::collections::HashMap<String, {self.rust_type(value, notes, where, input=input, output=output)}>"
        notes.append(f"{where}: `{annotation!r}` has no Rust mapping and became `serde_json::Value`.")
        return "serde_json::Value"

    def model(self, cls: type[BaseModel], *, input: bool, output: bool) -> Struct:
        """Registers a Pydantic model as a struct and marks the directions it is used in."""
        struct = self._structs.get(cls)
        if struct is None:
            struct = Struct(name=cls.__name__, fields=[], doc=(cls.__doc__ or "").strip() or None)
            self._structs[cls] = struct
            self.app.structs.append(struct)
            for name, info in cls.model_fields.items():
                struct.fields.append(self.field(name, info.alias or name, info.annotation, info, struct.name))
        widened = (input and not struct.input) or (output and not struct.output)
        struct.input |= input
        struct.output |= output
        if widened:
            for info in cls.model_fields.values():
                self.rust_type(info.annotation, [], struct.name, input=input, output=output)
        return struct

    def field(self, name: str, wire: str, annotation, info, owner: str):
        """One struct field with its garde rules, schemars hints and serde default."""
        notes: list[str] = []
        where = f"{owner}.{name}"
        bare, metadata = unwrap(annotation)
        inner, optional = split_optional(bare)
        inner, inner_meta = unwrap(inner)
        rust = self.rust_type(annotation, notes, where)
        result = field_rules(self.app, rust_ident(name), wire, rust, inner, optional,
                             list(info.metadata) + metadata + inner_meta, info, owner, notes)
        self.app.notes.extend(notes)
        return result

    def enum(self, cls: type[enum.Enum], notes: list[str], where: str) -> str:
        values = [m.value for m in cls]
        if not all(isinstance(v, str) for v in values):
            notes.append(f"{where}: enum `{cls.__name__}` has non-string values and became `i64`.")
            return "i64"
        return self._register_enum(cls, cls.__name__, [(m.name, m.value) for m in cls], cls.__doc__)

    def literal(self, values: tuple, notes: list[str], where: str) -> str:
        if not all(isinstance(v, str) for v in values):
            notes.append(f"{where}: `Literal{list(values)}` became `serde_json::Value`.")
            return "serde_json::Value"
        return self._register_enum(("literal",) + values, camel(where.replace(".", "_")), [(v, v) for v in values], None)

    def _register_enum(self, key, name: str, members: list[tuple[str, str]], doc) -> str:
        if key not in self._enums:
            variants = [Variant(ident=camel(member.lower()), wire=value) for member, value in members]
            self._enums[key] = Enum(name=name, variants=variants, doc=(doc or "").strip() or None)
            self.app.enums.append(self._enums[key])
        return self._enums[key].name
