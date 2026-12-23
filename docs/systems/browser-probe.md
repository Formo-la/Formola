# Check cached return in headless Chromium

Use a disposable test checkout and the [browser build instructions](../../apps/web/README.md). Build `apps/web/gen/test` using `npm test`. Save the JavaScript below to a temporary file named `offline.mjs` and run `node /path/to/offline.mjs` from `apps/web` with Node 24.22.3 and a local Chromium executable. Set `CHROMIUM_PATH` if necessary. The code serves only five known synthetic assets on loopback, then refuses all requests as well as switching the browser context offline. It records asset hashes, viewport dimensions and timings. The [observations](runs/df15468d48e953baa9e042b4afc43e0f98ce07b5b6b2ef8b1362f7236b720c0d.json) correspond to the [measured package](runs/11591956a616b9bda41f76363e0214a37df90ba407df8e8d94d5d993cc600469.json).

Measure reload on an existing tab with a controlling service worker. One sample starts before navigation and ends after reopening the client, discovering the workspace, querying open issues, closing the client and validating the result. All seven open issues must be accounted for. No graphical interface, paint or full browser restart is included. Each viewport starts from an independent context. A desktop viewport change cannot stand in for testing a phone.

```js
// Run from apps/web against the locally built test document.
import {createServer} from "node:http"
import {createRequire} from "node:module"
import {readFile} from "node:fs/promises"
import {createHash} from "node:crypto"
import {once} from "node:events"
import assert from "node:assert/strict"
const {chromium}=createRequire(process.cwd()+"/package.json")("playwright-core")
const types={"open":"text/html","client.js":"text/javascript","worker.js":"text/javascript",
 "formola_web_bg.wasm":"application/wasm","NOTICE.txt":"text/plain"}
const bytes=new Map(), assets={}
for(const name of Object.keys(types)){
 const b=await readFile("gen/test/"+name)
 bytes.set("/"+name,b)
 assets[name]=createHash("sha256").update(b).digest("hex")
}
let offline=false,misses=0
const server=createServer((req,res)=>{
 if(offline) misses++
 const b=offline?undefined:bytes.get(req.url)
 res.writeHead(b?200:404,{"content-type":types[req.url.slice(1)]??"text/plain",
  "cache-control":"no-store","x-content-type-options":"nosniff","referrer-policy":"no-referrer"})
 res.end(b)
})
server.listen(0,"127.0.0.1")
await once(server,"listening")
const url="http://127.0.0.1:"+server.address().port+"/open"
const browser=await chromium.launch({executablePath:process.env.CHROMIUM_PATH??"/usr/bin/chromium"})
const results={version:browser.version(),assets,profiles:[]}
try {
 for(const viewport of [{width:1280,height:800},{width:390,height:844}]){
  offline=false
  misses=0
  const context=await browser.newContext({viewport})
  const page=await context.newPage()
  await page.goto(url)
  await page.evaluate(async()=>{
   const open=await window.adapter.openClient()
   if(!open.ok||!(await open.value.sample()).ok) throw Error("setup")
   open.value.close()
   await navigator.serviceWorker.register("/worker.js",{type:"module",updateViaCache:"none"})
   await navigator.serviceWorker.ready
  })
  await page.goto(url)
  assert(await page.evaluate(()=>!!navigator.serviceWorker.controller))
  offline=true
  await context.setOffline(true)
  const samples=[]
  for(let attempt=0;attempt<100;attempt++){
   const start=performance.now()
   await page.goto(url)
   const count=await page.evaluate(async()=>{
    const open=await window.adapter.openClient()
    if(!open.ok) throw Error("open")
    const client=open.value
    const list=await client.list()
    if(!list.ok||list.value.items.length!==1) throw Error("list")
    const request={v:2,id:"a",method:"issue.list",params:{limit:50}}
    const reply=await client.request(list.value.items[0].workspace,new TextEncoder().encode(JSON.stringify(request)))
    if(!reply.ok) throw Error("query")
    client.close()
    return reply.value.result.counts.open
   })
   assert.equal(count,7)
   samples.push(Math.round(1000*(performance.now()-start)))
  }
  results.profiles.push({viewport,microseconds:samples,unserved_requests:misses})
  await context.close()
 }
 console.log(JSON.stringify(results,null,2))
} finally {
 await browser.close()
 server.close()
 server.closeAllConnections()
}
```
