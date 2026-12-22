// Run after all three staging builds. Every outbound subrequest has an in-memory fixture.
import assert from "node:assert/strict"
import { createHash,randomBytes } from "node:crypto"
import { readFileSync, readdirSync } from "node:fs"
import { resolve } from "node:path"
import { setTimeout as sleep } from "node:timers/promises"
import { Miniflare, Response as Result } from "miniflare"

const sha = bytes => createHash("sha256").update(bytes).digest("hex")
const secret = (n=32) => randomBytes(n).toString("hex")
const proof = s => sha(Buffer.from(s,"hex"))
const read = file => JSON.parse(readFileSync(file,"utf8"))
const fixture=read(resolve(import.meta.dirname,"../../contracts/hosted/relay.json"))
const services=resolve(import.meta.dirname,"..")
const accounts="https://accounts.invalid", callback=accounts+"/v1/callback"
const relay="https://relay.invalid",publish="https://publish.invalid",view="https://public.invalid"
const operator=secret()
const smallPilot=process.argv[2]==="--publication-fixture"
const configVars={PILOT_SLOTS:smallPilot?"1":"19",ADMISSION:"open",ENABLE:"open",CLIENT_ID:"synthetic",CLIENT_SECRET:secret(),APP_ORIGIN:"https://app.invalid",CALLBACK:callback,OPERATOR_DIGEST:proof(operator)}
let revoked=0,providerAccount=123,providerProfile={}
const reply=x=>Result.json(x)
async function provider(req) {
 const uri=new URL(req.url)
 if(uri.origin==="https://github.com"){
 if(uri.pathname==="/login/device/code")return reply({device_code:"test-code",user_code:"test",verification_uri:"https://github.com/login/device",interval:1,expires_in:300})
 if(uri.pathname==="/login/oauth/access_token")return reply({scope:"",access_token:"only-synthetic"})
 }
 if(uri.origin==="https://api.github.com"){
 if(uri.pathname==="/applications/synthetic/token"){
 if(req.method==="DELETE"){revoked++;return new Result(null,{status:204})}
 return reply({app:{client_id:"synthetic"},scopes:[],user:{id:providerAccount}})
 }
 if(uri.pathname==="/user")return reply({...providerProfile,id:providerAccount})
 }
 throw new Error("outbound request refused")
}
function worker(service) {
 const root=resolve(services,service,".cloudflare/output/v1/workers/default")
 const config=read(resolve(root,"worker.config.json"))
 const bundle=resolve(root,"bundle")
 const modules={}
 for(const filename of readdirSync(bundle,{recursive:true})){
 if(filename.endsWith(".wasm"))modules[filename]={type:"wasm",contents:readFileSync(resolve(bundle,filename))}
 if(filename.endsWith(".js"))modules[filename]={type:"esm",contents:readFileSync(resolve(bundle,filename),"utf8")}
 }
 config.manifest={modules,mainModule:config.manifest.mainModule}
 for(const key of Object.keys(config.env))if(key in configVars)config.env[key]={type:"text",value:configVars[key]}
 const dev={outboundService:{type:"fetcher",handler:provider}}
 return {config,dev}
}
const measure=process.argv.includes("--measure")
const startup=performance.now()
const workers=["accounts","relay","publication"].map(worker)
const mf=new Miniflare({workers,unsafeInspectDurableObjects:true,cf:false,host:"127.0.0.1",port:0,enableDevRegistry:false,logRequests:false})
async function run(){
 const clients=new Map()
 for(const [i,origin] of [accounts,relay,publish,view].entries()){
 clients.set(origin,await mf.getWorker(workers[Math.min(i,2)].config.name))
 }
 if(measure) console.log("Miniflare startup ms",Math.round(performance.now()-startup))
 async function sweep(service){
  let timer
  try {
   const result=await Promise.race([
    clients.get(service).scheduled({scheduledTime:new Date(),cron:"17 * * * *"}),
    new Promise((_,reject)=>{timer=setTimeout(()=>reject(new Error("sweep deadline")),20000)})
   ])
   assert.equal(result.outcome,"ok")
  } finally {clearTimeout(timer)}
 }
 async function send(origin,path,payload,headers={},expected=200){
 const client=clients.get(origin)
 const init=payload===undefined?{headers}:{method:"POST",body:JSON.stringify(payload),headers:{"content-type":"application/json",...headers}}
 const reply=await (origin===accounts?mf.dispatchFetch(origin+path,{...init,redirect:"manual"}):client.fetch(origin+path,{...init,redirect:"manual"}))
 assert.equal(reply.status,expected,path.split("?")[0])
 if(reply.status===303)return reply
 const value=await reply.json()
 assert(!JSON.stringify(value).includes("only-synthetic"))
 return value
 }
 // Race independent requests. Keep both receipts internal to the harness.
 async function compete(route, attempts, refusal) {
  const answers=await Promise.all(attempts.map(async({input,auth})=>{
   const response=await mf.dispatchFetch(accounts+route,{
    method:"POST",redirect:"manual",body:JSON.stringify(input),
    headers:{"content-type":"application/json",...auth}
   })
   return {input,auth,status:response.status,value:await response.json()}
  }))
  assert.deepEqual(answers.map(a=>a.status).sort(),[200,refusal])
  return [answers.find(a=>a.status===200),answers.find(a=>a.status===refusal)]
 }
 assert.deepEqual(await send(accounts,"/v1/capacity",{}),{available:true})
 await send(accounts,"/v1/capacity",{unexpected:true},{},400)
 const initiator=secret()
 const originProof={"x-formola-initiator":initiator}
 const {transaction}=await send(accounts,"/v1/device",{initiator:proof(initiator)})
 await send(accounts,"/v1/poll",{transaction},{"x-formola-initiator":secret()},403)
 await sleep(1150)
 assert.deepEqual(await send(accounts,"/v1/poll",{transaction},originProof),{account:"123",revoked:true})
 assert.equal(revoked,1)
 const accountFlag=process.argv.indexOf("--account-fixture")
 if(accountFlag!==-1) {
  const { accountFixture }=await import("./account-fixture.mjs")
  providerAccount=234
  try {
   await accountFixture(process.argv[accountFlag+1],(path,init)=>mf.dispatchFetch(accounts+path,init),
    (path,init)=>clients.get(relay).fetch(relay+path,init))
   assert.equal(revoked,2)
  } finally { providerAccount=123 }
 }
 await send(accounts,"/v1/confirm",{transaction,account:"124"},originProof,403)
 const {session,account}=await send(accounts,"/v1/confirm",{transaction,account:"123"},originProof)
 await send(accounts,"/v1/confirm",{transaction,account:"123"},originProof,403)
 const headers={"x-formola-session":session}
 const bearer=secret()
 const slot=fixture.cases.activate.header.slot
 const enrollment={op:secret(16),slot,digest:proof(bearer)}
 const reservation=await send(accounts,"/v1/reserve",enrollment,headers)
 assert.deepEqual(await send(accounts,"/v1/reserve",enrollment,headers),reservation)
 await send(accounts,"/v1/reserve",{...enrollment,slot:secret(16)},headers,409)
 if(smallPilot) {
  for(const auth of [{},headers]) assert.deepEqual(await send(accounts,"/v1/capacity",{},auth),{available:false})
  await send(accounts,"/v1/reserve",{op:secret(16),slot:secret(16),digest:proof(secret())},headers,429)
  assert.deepEqual(await send(accounts,"/v1/reserve",enrollment,headers),reservation)
  console.log("one-slot pilot closes new admission but preserves receipts and initialization")
 }
 const {handle}=reservation
 const firstDay=Math.floor(Date.now()/86_400_000)
 const generation=(auth=headers,expected=200)=>send(accounts,"/v1/recovery-info",{handle},auth,expected)
 await generation(headers,403)
 const {ticket}=await send(accounts,"/v1/initialize",{handle,confirmed:true},headers)
 console.log("device confirmation, initiator binding, provider disposal and idempotent reservation passed")
 const device={...headers,authorization:"Bearer "+bearer}
 const binary={...device,"content-type":"application/octet-stream"}
 const raw=(name)=>Buffer.from(fixture.cases[name].hex,"hex").toString("latin1").replace(fixture.cases.activate.header.handle,handle)
 const metrics=measure?await mf.unsafeGetDurableObjectStorage(workers[1].config.name,"Workspace",{name:handle}):null
 async function transfer(name,headers=binary,expected=fixture.expected[name]){
 const body=Buffer.from(raw(name),"latin1")
 const before=performance.now()
 const res=await clients.get(relay).fetch(relay+fixture.cases[name].route,{method:"POST",body,headers})
 const data=Buffer.from(await res.arrayBuffer())
 const elapsed=Math.round(1000*(performance.now()-before))
 assert.equal(res.status,expected,name)
 if(metrics && res.ok){
 const [stored]=await metrics.exec("SELECT count(*) n, sum(length(value)) bytes FROM records")
 console.log("relay",name,"us",elapsed,"bytes",body.length,data.length,"rows",stored.n,"value bytes",stored.bytes)
 }
 if(res.ok){
 const end=4+data.readUInt32BE(0)
 return {header:JSON.parse(data.subarray(4,end)),data:data.subarray(end)}
 }
 }
 await transfer("activate",binary,403)
 await transfer("activate",{...binary,"x-formola-ticket":ticket,authorization:"Bearer "+secret()},403)
 const substituted=Buffer.from(raw("activate").replace(slot,secret(16)),"latin1")
 const denied=await clients.get(relay).fetch(relay+"/v1/activate",{method:"POST",body:substituted,headers:{...binary,"x-formola-ticket":ticket}})
 assert.equal(denied.status,403)
 await denied.arrayBuffer()
 await transfer("activate",{...binary,"x-formola-ticket":ticket})
 await generation(headers,403)
 for(const name of Object.keys(fixture.cases).slice(1))await transfer(name)
 await mf.unsafeEvictDurableObject(workers[1].config.name,"Workspace",{name:handle})
 const a=await transfer("append")
 const b=await transfer("read")
 assert.deepEqual(a.header,b.header)
 assert(Buffer.from(raw("append"),"latin1").subarray(-b.data.length).equals(b.data))
 await transfer("read",{...binary,authorization:"Bearer "+secret()},403)
 const found=await send(accounts,"/v1/discover",{},headers)
 assert.equal(found.workspaces[0].handle,handle)
 console.log("shared synthetic relay vectors, authorization, receipt, discovery and retry passed")
 assert.deepEqual(await generation(),{gen:1})
 if(process.argv[2]==="--publication-fixture"){
 const fixture=await import("../../integrations/publication/examples/hosted_fixture.mjs")
 return fixture.run({clients,mf,accounts,relay,publish,view,session,account,bearer,slot,handle,send})
 }
 await generation({},403)
 await send(accounts,"/v1/recovery-info",{handle:secret()},headers,403)
 if(accountFlag!==-1){
  // Simulate an abandoned first checkpoint by aging only the test records.
  // Neither an early sweep nor a lost response can release an occupied slot.
  const deviceSecret=secret(),deviceSlot=secret(16)
  const pending=await send(accounts,"/v1/reserve",{op:secret(16),slot:deviceSlot,digest:proof(deviceSecret)},headers)
  const abandoned={handle:pending.handle}
  const grant=await send(accounts,"/v1/initialize",{...abandoned,confirmed:true},headers)
  const body=Buffer.from(raw("activate").replace(handle,pending.handle).replace(slot,deviceSlot),"latin1")
  const activate=async(status)=>{
   const res=await clients.get(relay).fetch(relay+"/v1/activate",{method:"POST",body,
    headers:{...binary,authorization:"Bearer "+deviceSecret,"x-formola-ticket":grant.ticket}})
   assert.equal(res.status,status)
   await res.arrayBuffer()
  }
  await activate(200)
  const ws=await mf.unsafeGetDurableObjectStorage(workers[1].config.name,"Workspace",{name:pending.handle})
  const directory=await mf.unsafeGetDurableObjectStorage(workers[0].config.name,"Directory",{name:"directory-v1"})
  const occupied=async()=> (await directory.exec("SELECT count(*) n FROM spaces WHERE handle=?",pending.handle))[0].n
  const old=Math.floor(Date.now()/1000)-90000
  await directory.exec("UPDATE spaces SET expires=? WHERE handle=?",old,pending.handle)
  await sweep(accounts)
  assert.equal(await occupied(),1)
  await ws.exec("UPDATE records SET value=CAST(json_set(CAST(value AS TEXT),'$.pending.start',CAST(? AS INTEGER)) AS BLOB) WHERE key='state'",old)
  await sweep(accounts)
  assert.equal(await occupied(),1)
  await ws.exec("UPDATE drain SET started=? WHERE id=1",old)
  await sweep(accounts)
  assert.equal(await occupied(),0)
  assert.equal((await ws.exec("SELECT count(*) n FROM records"))[0].n,0)
  await activate(403)
  console.log("initial stage protected, drained after expiry and delayed activation denied")
 }
 // Exercise the signed-in member boundary with a second independent synthetic account.
 providerAccount=456
 const peerProof=secret(),peerInit={"x-formola-initiator":peerProof}
 const peerTx=await send(accounts,"/v1/device",{initiator:proof(peerProof)})
 await sleep(1150)
 const proofBody={transaction:peerTx.transaction}
 await send(accounts,"/v1/poll",proofBody,peerInit)
 const guest=await send(accounts,"/v1/confirm",{...proofBody,account:"456"},peerInit)
 providerAccount=123
 const guestHeaders={"x-formola-session":guest.session}
 assert.notEqual(guest.account,account)
 await generation(guestHeaders,403)
 const nextBearer=secret()
 const nextSlot=secret(16)
 const owner={slot,digest:proof(bearer),alias:reservation.alias}
 const [accepted,rejected]=await compete("/v1/invite",[1,2].map(()=>({
  input:{handle,owner:slot,recipient:guest.account,ref:secret()},auth:device
 })),409)
 const {input:invitation,value:grant}=accepted
 await send(accounts,"/v1/pair",{ref:rejected.input.ref,slot:nextSlot,digest:proof(nextBearer)},guestHeaders,403)
 await send(accounts,"/v1/invite",{...invitation,ref:secret()},device,409)
 const registration={ref:invitation.ref,slot:nextSlot,digest:proof(nextBearer)}
 await send(accounts,"/v1/pair",registration,headers,403)
 await send(accounts,"/v1/pair",{...registration,slot},guestHeaders,403)
 await send(accounts,"/v1/pair",registration,guestHeaders)
 await send(accounts,"/v1/pair",registration,guestHeaders,403)
 await send(accounts,"/v1/send",{ref:invitation.ref,seq:0,payload:"0102"},headers)
 assert.equal((await send(accounts,"/v1/receive",{ref:invitation.ref},guestHeaders)).messages[0].payload,"0102")
 await send(accounts,"/v1/send",{ref:invitation.ref,seq:1,payload:"cc".repeat(16385)},headers,400)
 await send(accounts,"/v1/send",{ref:invitation.ref,seq:1,payload:"cc".repeat(16384)},headers)
 assert.equal((await send(accounts,"/v1/receive",{ref:invitation.ref},guestHeaders)).messages[1].payload.length,32768)
 const peer={slot:nextSlot,digest:proof(nextBearer),alias:grant.alias}
 async function op(name,h,data=Buffer.alloc(0),other=false,expected=200){
 const bytes=Buffer.from(JSON.stringify({v:1,handle,slot:other?nextSlot:slot,...h}))
 const len=Buffer.alloc(4);len.writeUInt32BE(bytes.length)
 const reqHeaders=other?{...binary,...guestHeaders,authorization:"Bearer "+nextBearer}:binary
 const r=await clients.get(relay).fetch(relay+"/v1/"+name,{method:"POST",body:Buffer.concat([len,bytes,data]),headers:reqHeaders})
 assert.equal(r.status,expected,name)
 const raw=Buffer.from(await r.arrayBuffer())
 if(r.ok)return JSON.parse(raw.subarray(4,4+raw.readUInt32BE(0)))
 }
 const example=Buffer.from(raw("stage"),"latin1")
 for(const gen of [1,2]){
 const cut=secret(16),{head,prev}=await op("head",{gen})
 const base={gen,head,prev,cut}
 await op("pause",base)
 const commit=randomBytes(16)
 const roster=gen===1?[owner,peer]:[owner]
 if(gen===1){
  // Positional arrays carry all the right values but violate the object schema.
  await op("transition",{...base,roster,frames:[[cut,16,sha(commit)]]},commit,false,400)
  await op("transition",{...base,roster:[owner,[peer.slot,peer.digest,peer.alias]],frames:[{id:cut,size:16,digest:sha(commit)}]},commit,false,400)
  for(const wrong of [{...peer,slot:secret(16)}, {...peer,digest:proof(secret())}, {...peer,alias:secret(16)}]){
   await op("transition",{...base,roster:[owner,wrong],frames:[{id:cut,digest:sha(commit),size:16}]},commit,false,403)
  }
 }
 await op("transition",{...base,roster,frames:[{id:cut,digest:sha(commit),size:16}]},commit)
 await op("head",{gen},undefined,true,403)
 const frames=[...fixture.cases.stage.header.frames]
 let stage=example.subarray(example.readUInt32BE(0)+4)
 if(gen===1){
 const welcome=randomBytes(8)
 frames.push({id:secret(16),kind:"welcome",size:8,digest:sha(welcome)})
 stage=Buffer.concat([stage,welcome])
 }
 await op("stage",{gen:gen+1,cut,index:0,frames},stage)
 assert.deepEqual(await generation(),{gen})
 await op("publish",{gen:gen+1,cut,total:frames.length})
 assert.deepEqual(await generation(),{gen:gen+1})
 await generation(guestHeaders,403)
 assert.equal((await op("transitions",{gen})).cut,cut)
 if(gen===1){
 const page=await op("checkpoint",{gen:2,index:0},undefined,true)
 assert.equal(page.frames.at(-1).kind,"welcome")
 await op("recovery",{gen:2,index:0},undefined,true,403)
 await op("recovery",{gen:2,index:0},undefined,false,403)
 assert.equal((await op("recovery",{gen:2,index:0,slot:secret(16)})).total,2)
 }else await op("head",{gen:3},undefined,true,403)
 await op("cleanup",{gen:gen+1})
 }
 // Seven authenticated owner lookups above, including both unpublished states.
 if(Math.floor((Date.now()+120_000)/86_400_000)===firstDay){
 for(let i=7;i<24;i++)assert.deepEqual(await generation(),{gen:3})
 await generation(headers,429)
 await generation(guestHeaders,403)
 }
 // Even an owner cannot reuse the original invitation to undo a removal.
 const old=await op("head",{gen:3}), cut=secret(16), retiredCommit=randomBytes(16)
 const base={gen:3,head:old.head,prev:old.prev,cut}
 await op("pause",base)
 await op("transition",{...base,roster:[owner,peer],frames:[{id:cut,digest:sha(retiredCommit),size:16}]},retiredCommit,false,403)
 await send(accounts,"/v1/receive",{ref:invitation.ref},guestHeaders,403)
 await send(accounts,"/v1/receive",{ref:invitation.ref},headers,403)
 const second={...invitation,ref:secret()}
 await send(accounts,"/v1/invite",second,device)
 await send(accounts,"/v1/abort",{ref:second.ref},headers)
 await send(accounts,"/v1/pair",{...registration,ref:second.ref},guestHeaders,403)
 await sweep(accounts)
 assert.deepEqual(await send(accounts,"/v1/discover",{},guestHeaders),{workspaces:[],invitations:[]})
 assert.deepEqual(await send(accounts,"/v1/close",{},headers,202),{closed:false,owned:1,copies:false,fresh:true})
 assert.deepEqual(await send(accounts,"/v1/close",{},guestHeaders),{closed:true})
 await send(accounts,"/v1/discover",{},guestHeaders,403)
 console.log("racing invite denial, mailbox, atomic add and removal, recovery filter and cut cleanup passed")
 const policy=secret(16)
 const fresh=(n=32)=>Math.floor(Date.now()/1000).toString(16).padStart(8,"0")+secret(n-4)
 const projection={fields:{title:"Test",description:"<synthetic>"},ttl:1}
 const copy=JSON.stringify(projection),ref=fresh()
 async function authorize(action,copy,edition,op=fresh(16),id=ref){
 const input={handle,op,action,edition,ref:id,projection:sha(copy)}
 const {permit}=await send(relay,"/v1/permit",{...input,policy,slot},device)
 return {...input,permit,copy}
 }
 const write=(body,expected)=>send(publish,"/v1/write",body,{},expected)
 await send(relay,"/v1/policy",{handle,slot,revision:policy,expected:null,enabled:true,members:false},device)
 const cmd=await authorize("create",copy,0)
 await write({...cmd,copy:"{}"},400)
 const created=await write(cmd)
 const {link}=created
 const url="/p/"+link
 await write(cmd,403)
 const status=await send(publish,"/v1/status",{op:cmd.op,ref})
 assert.deepEqual(status.receipt,created)
 assert.deepEqual(await write(await authorize("create",copy,0,cmd.op)),created)
 assert.deepEqual((await send(view,url)).fields,projection.fields)
 assert.deepEqual(await send(accounts,"/v1/close",{},headers,202),{closed:false,owned:1,copies:true,fresh:true})
 await send(view,url,undefined,headers,403)
 await send(view,url,undefined,{"x-formola-ticket":secret()},403)
 await op("retire",{gen:3},undefined,false,403)
 assert.deepEqual((await send(view,url)).fields,projection.fields)
 await write(await authorize("update",JSON.stringify({fields:{title:"x",people:["x"]}}),1),400)
 const updated=await write(await authorize("update",JSON.stringify({fields:{title:"Changed"}}),1))
 assert.equal(updated.expires,created.expires)
 assert.equal(updated.link,link)
 await write(await authorize("update",copy,1),409)
 const late=await authorize("update",copy,2)
 await write(await authorize("withdraw","{}",2))
 await write(late,409)
 await send(view,url,undefined,{},404)
 await write(await authorize("create",copy,0),409)
 const badgeRef=fresh(),badge=JSON.stringify({count:12,observed:Math.floor(Date.now()/1000),seq:1})
 const posted=await write(await authorize("badge",badge,0,fresh(16),badgeRef))
 assert.equal((await send(view,"/p/"+posted.link)).fields.count,12)
 await write(await authorize("badge",badge,1,fresh(16),badgeRef),409)
 await send(view,"/v1/report",{link:posted.link,reason:"privacy"})
 const opHeaders={"x-operator":operator}
 await send(publish,"/v1/queue",{unexpected:true},opHeaders,400)
 const queue=await send(publish,"/v1/queue",{},opHeaders)
 assert.equal(queue.reports[0].link,posted.link)
 await send(publish,"/v1/moderate",{link:posted.link,action:"remove"},opHeaders)
 await send(view,"/p/"+posted.link,undefined,{},404)
 const revokedPermit=await authorize("create",copy,0,fresh(16),fresh())
 const disabled=secret(16)
 await send(relay,"/v1/policy",{handle,slot,revision:disabled,expected:policy,enabled:false,members:false},device)
 await write(revokedPermit,403)
 await send(relay,"/v1/policy",{handle,slot,revision:policy,expected:disabled,enabled:true,members:false},device)
 // Advance just this synthetic row past the 24 h removal deadline. The
 // actual public route and scheduled sweep must independently enforce expiry.
 const expiring=await write(await authorize("create",copy,0,fresh(16),fresh()))
 const publisher=workers[2].config.name
 const publications=await mf.unsafeGetDurableObjectStorage(publisher,"Publications",{name:"publications-v1"})
 const stored=async()=> (await publications.exec("SELECT count(*) AS n FROM pages WHERE link=?",expiring.link))[0].n
 assert.equal(await stored(),1)
 await publications.exec("UPDATE pages SET expires=? WHERE link=?",Math.floor(Date.now()/1000)-86410,expiring.link)
 await send(view,"/p/"+expiring.link,undefined,{},404)
 assert.equal(await stored(),1)
 await sweep(publish)
 assert.equal(await stored(),0)
 assert.equal((await send(publish,"/v1/queue",{},opHeaders)).overdue,true)
 await write(await authorize("create",copy,0,fresh(16),fresh()),403)
 console.log("eviction, expiry, row deletion on sweep and overdue suspension passed")
 const pending=await authorize("create",copy,0,fresh(16),fresh())
 await send(accounts,"/v1/signout",{},headers)
 await generation(headers,403)
 console.log("fresh owner generation pinning, staged and finalized cuts, member and signed-out denials passed")
 await write(pending,403)
 await transfer("read",binary,403)
 console.log("publication allowlist, permits, editions, receipts, withdrawal, badges, abuse and session revocation passed")
 const web=secret(), origin=configVars.APP_ORIGIN
 const entry=await mf.dispatchFetch(accounts+"/v1/web",{method:"POST",headers:{origin,"content-type":"application/json"},body:JSON.stringify({initiator:proof(web)})})
 assert.equal(entry.status,200)
 const cookie=entry.headers.get("set-cookie").split(";")[0]
 const started=await entry.json()
 assert.equal(new URL(started.url).searchParams.get("code_challenge_method"),"S256")
 const endpoint="/v1/callback?state="+started.transaction+"&code=synthetic"
 await send(accounts,endpoint,undefined,{},403)
 providerProfile={login:"octo-cat",name:"Synthetic Person"}
 const result=await send(accounts,endpoint,undefined,{cookie},303)
 assert.equal(result.headers.get("location"),origin+"/")
 await send(accounts,endpoint,undefined,{cookie},403)
 const bound={"x-formola-initiator":web,origin}
 await send(accounts,"/v1/poll",{transaction:started.transaction},{"x-formola-initiator":web},403)
 await send(accounts,"/v1/cancel",{transaction:started.transaction},{"x-formola-initiator":web},403)
 const profile=await send(accounts,"/v1/poll",{transaction:started.transaction},bound)
 assert.deepEqual(profile,{account:"123",revoked:true})
 await send(accounts,"/v1/cancel",{transaction:started.transaction},bound)
 console.log("redirect PKCE, cookie binding, callback replay and cancellation passed")
 // The completed device and web flows above consumed two starts. Closing a
 // session or cancelling after identification must not reset the hourly cap.
 const starts=await Promise.all(Array.from({length:4},async()=>{
  const seed=secret()
  const {transaction}=await send(accounts,"/v1/device",{initiator:proof(seed)})
  return {transaction,auth:{"x-formola-initiator":seed}}
 }))
 await sleep(1150)
 for(const [index,{transaction,auth}] of starts.entries()){
  await send(accounts,"/v1/poll",{transaction},auth,index===3?429:200)
  if(index<3)await send(accounts,"/v1/cancel",{transaction},auth)
 }
 console.log("hourly account allowance persists after cancellation and sign-out")
 const { accountControls }=await import("./account-controls.mjs")
 await accountControls({mf,workers,clients,accounts,relay,send,compete,sweep,
  as:(id,profile={})=>{providerAccount=id;providerProfile=profile}})
 if(accountFlag!==-1) {
  // Two earlier owners have one active space each. Eight synthetic accounts
  // fill sixteen unconfirmed slots. The last two compete for place nineteen.
  const logins=[]
  for(let i=0;i<10;i++) {
   const seed=secret()
   const {transaction}=await send(accounts,"/v1/device",{initiator:proof(seed)})
   logins.push({transaction,auth:{"x-formola-initiator":seed}})
  }
  await sleep(1150)
  const participants=[]
  const reserve=()=>({op:secret(16),slot:secret(16),digest:proof(secret())})
  for(const [i,{transaction,auth}] of logins.entries()) {
   providerAccount=700+i
   const identity=await send(accounts,"/v1/poll",{transaction},auth)
   assert.equal(identity.account,String(providerAccount))
   const {session}=await send(accounts,"/v1/confirm",{transaction,account:identity.account},auth)
   const access={"x-formola-session":session}
   if(i<8) {
    for(let count=0;count<2;count++) await send(accounts,"/v1/reserve",reserve(),access)
   } else participants.push({auth:access,input:reserve()})
  }
  const [last,blocked]=await compete("/v1/reserve",participants,429)
  assert.deepEqual(await send(accounts,"/v1/reserve",last.input,last.auth),last.value)
  await send(accounts,"/v1/reserve",blocked.input,blocked.auth,429)
  assert.deepEqual(await send(accounts,"/v1/capacity",{}),{available:false})
  for(const {auth} of participants) {
   assert.deepEqual((await send(accounts,"/v1/discover",{},auth)).workspaces,[])
   await send(accounts,"/v1/signout",{},auth)
  }
  console.log("concurrent final-slot requests, exact replay, capacity refusal and hidden reservations passed")
 }
}
try {
 await run()
} catch {
 // Do not print requests, dynamic callback parameters or assertion payloads.
 console.error("Synthetic Worker integration failed")
 process.exitCode=1
} finally {
 await mf.dispose()
}
