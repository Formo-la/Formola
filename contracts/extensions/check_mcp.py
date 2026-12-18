"""Probe only synthetic MCP discovery and denial. Requires mcp==1.26.0."""
import asyncio
import json
import sys
from pathlib import Path

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


async def check(executable, broken=False):
    spec = StdioServerParameters(command=str(Path(executable).resolve()),
                                args=["assistant", "--stdio"],
                                env={"HOME": "/nonexistent", "XDG_RUNTIME_DIR": "/nonexistent"})
    async with stdio_client(spec) as (rx, tx):
        async with ClientSession(rx, tx) as client:
            negotiated = await client.initialize()
            assert negotiated.protocolVersion == "2025-11-25"
            tools = (await client.list_tools()).tools
            assert [t.name for t in tools] == ["issue.read", "issue.propose"]
            for name, args in (("issue.read", {}), ("issue.read", {"other": True}),
                               ("issue.propose", {"expected": "bad", "patch": {"title": "X"}})):
                reply = await client.call_tool(name, args)
                is_error = False if broken else reply.isError
                body = json.loads(reply.content[0].text)
                if not is_error or body.get("code") != "denied":
                    return 42
    return 0


if __name__ == "__main__":
    sys.exit(asyncio.run(check(sys.argv[1], "--broken" in sys.argv)))
