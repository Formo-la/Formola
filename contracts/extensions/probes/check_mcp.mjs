// Run as an independent SDK consumer in an isolated install of @modelcontextprotocol/client 2.4.0.
import assert from "node:assert/strict"
import { Client } from "@modelcontextprotocol/client"
import { StdioClientTransport } from "@modelcontextprotocol/client/stdio"

const client = new Client({ name: "synthetic", version: "1" }, { capabilities: { roots: {} } })
try {
  await client.connect(new StdioClientTransport({
    command: process.argv[2], args: ["assistant", "--stdio"],
    env: { HOME: "/nonexistent", XDG_RUNTIME_DIR: "/nonexistent" }
  }))
  assert.deepEqual((await client.listTools()).tools.map(t => t.name), ["issue.read", "issue.propose"])
  for (const args of [{}, { path: "other" }]) {
    const reply = await client.callTool({
      name: "issue.read", arguments: args, _meta: { "ai.opencode/sessionID": "synthetic" }
    }, { onprogress: () => {} })
    assert.equal(reply.isError, true)
    assert.equal(JSON.parse(reply.content[0].text).code, "denied")
  }
} finally {
  await client.close()
}
