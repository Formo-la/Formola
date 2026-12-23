"""Synthetic client of a temporary supervised channel. No ambient host grants."""
import asyncio
import json
from pathlib import Path
import sys

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


async def check(executable, private):
    spec = StdioServerParameters(command=str(Path(executable).resolve()),
                                args=["assistant", "--stdio"],
                                env={"HOME": "/nonexistent", "XDG_RUNTIME_DIR": private})
    async with stdio_client(spec) as (rx, tx):
        async with ClientSession(rx, tx) as client:
            await client.initialize()
            assert [t.name for t in (await client.list_tools()).tools] == ["issue.read", "issue.propose"]

            async def call(tool, args, denied):
                response = await client.call_tool(tool, args)
                assert response.isError == denied
                text = response.content[0].text
                assert "private" not in text and "withheld" not in text
                return json.loads(text)

            row = await call("issue.read", {}, False)
            assert sorted(row.keys()) == ["issue", "key", "revision", "title"]
            assert row["title"] == "Reviewed title"
            assert (await call("issue.read", {"path": "../"}, True))["code"] == "denied"
            patch = {"expected": row["revision"], "patch": {"title": "Confirmed edit"}}
            assert (await call("issue.propose", patch, False))["outcome"] == "proposal_only"
            assert (await call("issue.propose", patch, True))["code"] == "stale"
            assert (await call("issue.read", {}, True))["code"] == "stale"


if __name__ == "__main__":
    asyncio.run(check(sys.argv[1], sys.argv[2]))
