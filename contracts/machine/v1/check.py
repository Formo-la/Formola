"""Validate the portable delegated inputs. Run with python and jsonschema."""
import json
from pathlib import Path

from jsonschema import Draft202012Validator as Validator

here = Path(__file__).resolve().parent


def read(path):
    return json.loads(path.read_bytes())


def main():
    examples = read(here / "examples.json")
    schema = read(here / "schema.json")
    Validator.check_schema(schema)
    validator = Validator(schema)
    for expected, group in examples.items():
        for request in group:
            if validator.is_valid(request) != (expected == "valid"):
                raise ValueError("wrong disposition for " + request["method"])
    # A single selected issue cannot grant workspace enumeration or saved searches.
    for method, params in (("view.list", {}), ("issue.list", {"query": "mine"}),
                           ("view.put", {}), ("access.read", {"query": "urgent"})):
        if validator.is_valid({"v": 1, "id": "scope", "method": method, "params": params}):
            raise ValueError("query outside delegated authority")
    response_schema = read(here / "response.json")
    Validator.check_schema(response_schema)
    response = Validator(response_schema)
    issue = "6503881b-0dee-4525-9811-03e2f6a81abf"
    reply = {"id": "a", "v": 1, "result": {"issue": issue, "key": "COR-1", "revision": issue, "selection": "line"}}
    response.validate(reply)
    reply["result"]["title"] = "withheld"
    if response.is_valid(reply):
        raise ValueError("mixed selection and title disclosure accepted")
    ext = here.parents[1] / "extensions"
    for path in ("plugin.json", "session.json"):
        Validator.check_schema(read(ext / path))
    for tool in read(ext / "tools.json"):
        schema = tool["inputSchema"]
        Validator.check_schema(schema)
        if Validator(schema).is_valid({"path": "other"}):
            raise ValueError("arbitrary path accepted")
    print("machine v1 and extension schemas checked")


if __name__ == "__main__":
    main()
