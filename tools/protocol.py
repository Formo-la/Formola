"""Regenerate the checked-in wire table after an approved local schema edit."""
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TABLE = ROOT / "crates/formola-protocol/src/fields.rs"


def literal(value):
    # Printable ASCII JSON string literals are also valid Rust literals. Never
    # splice schema keys or enum values into Rust identifiers or expressions.
    if isinstance(value, list):
        return "[" + ", ".join(map(literal, value)) + "]"
    if not isinstance(value, str) or not value.isascii() or not value.isprintable():
        raise ValueError("unsupported wire identifier")
    return json.dumps(value)


def generate(schema, digest):
    extension = (ROOT / "contracts/local/v2/views.json").read_bytes()
    views = json.loads(extension)
    definitions = schema["$defs"].copy()
    for key, spec in views["$defs"].items():
        if key.startswith("params.view."):
            definitions[key] = spec
    for method in ("params.issue.list", "params.issue.count"):
        original = definitions[method]
        definitions[method] = {**original, "properties": {**original["properties"], "query": {}}}
    lines = [
        f'pub const SCHEMA_ID:&str={literal(schema["$id"])};',
        'fn fields(method:&str)->Option<Fields>{match method {'
    ]
    for name, definition in sorted(definitions.items()):
        if name.startswith("params."):
            method = literal(name.removeprefix("params."))
            keys = literal(sorted(definition["properties"]))
            required = literal(definition["required"])
            target = json.dumps("oneOf" in definition)
            lines.append(f'{method}=>Some((&{keys},&{required},{target})),')
    lines.append("_=>None}}")
    for field, definition in [
        ("patch", definitions["patch"]),
        ("fields", definitions["params.issue.create"]["properties"]["fields"]),
    ]:
        props = definition["properties"]
        source = (f'fn check_{field}(obj:&Map<String,Value>)->bool{{ !obj.is_empty()'
                  f' && allowed(obj,&{literal(sorted(props))})')
        for key, spec in sorted(props.items()):
            if "enum" in spec:
                source += (f'&& obj.get({literal(key)}).is_none_or(|v|v.as_str()'
                           f'.is_some_and(|s|{literal(spec["enum"])}.contains(&s)))')
        lines.append(source + "}")
    body = ("\n".join(lines)+"\n").encode()
    header = f"// tools/protocol.py {digest} {hashlib.sha256(extension).hexdigest()} {hashlib.sha256(body).hexdigest()}\n"
    return header.encode() + body


def verify(schema, digest, table):
    if table != generate(schema, digest):
        raise ValueError("stale protocol table, regenerate with python3 tools/protocol.py")


if __name__ == "__main__":
    from check import LOCAL, load, sha
    path = LOCAL / "schema.json"
    TABLE.write_bytes(generate(load(path), sha(path.read_bytes())))
