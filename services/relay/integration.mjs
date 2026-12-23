// Run after all three staging builds. Every outbound subrequest has an in-memory fixture.
import assert from "node:assert/strict"
import { createHash,randomBytes } from "node:crypto"
import { readFileSync } from "node:fs"
import { resolve } from "node:path"
import { setTimeout as sleep } from "node:timers/promises"
import { Response as Result } from "miniflare"
import { accounts,pilot,proof,relay,secret,settings } from "./pilot.mjs"

const sha = bytes => createHash("sha256").update(bytes).digest("hex")
const fixture=JSON.parse(readFileSync(resolve(import.meta.dirname,"../../contracts/hosted/relay.json"),"utf8"))
const publish="https://publish.invalid",view="https://public.invalid"
const operator=secret()
const smallPilot=process.argv[2]==="--publication-fixture"
const configVars=settings(smallPilot?1:19,operator)
let revoked=0,providerAccount=123,providerProfile={},trouble={}
const reply=x=>Result.json(x)
async function provider(req) {
 const uri=new URL(req.url)
 // The next request for this path gets something else, or no answer at all.
 if(uri.pathname===trouble.path) {
  const {answer}=trouble
  trouble={}
  const status=await answer()
  if(status) return new Result(null,{status})
 }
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
const measure=process.argv.includes("--measure")
const startup=performance.now()
const {mf,workers}=pilot(configVars,provider)
async function run(){
 const clients=new Map()
 for(const [i,origin] of [accounts,relay,publish,view].entries()){
 clients.set(origin,await mf.getWorker(workers[Math.min(i,2)].config.name))
 }
 if(measure) console.log("Miniflare startup ms",Math.round(performance.now()-startup))
 async function sweep(service,passes=true){
  let timer
  try {
   const result=await Promise.race([
    clients.get(service).scheduled({scheduledTime:new Date(),cron:"17 * * * *"}),
    new Promise((_,reject)=>{timer=setTimeout(()=>reject(new Error("sweep deadline")),20000)})
   ])
   assert.equal(result.outcome==="ok",passes)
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
  await send(accounts,"/v1/reserve",{op:secret(16),slot:secret(16),digest:proof(secret())},headers,413)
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
 assert(Math.abs(Date.parse(res.headers.get("date"))-Date.now())<5000)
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
 assert.deepEqual({...a.header,after:fixture.cases.append.header.prev},b.header)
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
 const directory=await mf.unsafeGetDurableObjectStorage(workers[0].config.name,"Directory",{name:"directory-v1"})
 await generation(guestHeaders,403)
 const nextBearer=secret()
 const nextSlot=secret(16)
 const owner={slot,digest:proof(bearer),alias:reservation.alias}
 // One asynchronously accepted link. Delivery crosses the same owner
 // transition as a live invitation and cannot itself confer membership.
 const enrollmentLink={handle,ticket:secret()}
 const inspect={...enrollmentLink,owner:slot,action:"inspect"}
 const expires=Math.floor(Date.now()/1000)+600
 const offer={...inspect,action:"open",expires}
 const collect={...enrollmentLink,slot:nextSlot,action:"check"}
 const claim={...collect,action:"apply",ref:secret(),payload:"held_request-1"}
 const answer={...inspect,action:"deliver",payload:"held_reply-1"}
 const applicant={...guestHeaders,authorization:"Bearer "+nextBearer}
 const enroll=(input,auth=device,status=200)=>send(accounts,"/v1/enroll",input,auth,status)
 await enroll({...offer,extra:true},device,400)
 await enroll(offer,headers,403)
 await enroll(offer,{...device,...guestHeaders},403)
 await enroll({...offer,expires:expires+604800},device,403)
 await enroll(offer)
 await enroll({...offer,expires:expires+1},device,403)
 assert.deepEqual(await enroll(inspect),{})
 await enroll(claim,applicant,403)
 await send(accounts,"/v1/request",{ref:claim.ref,slot:nextSlot,digest:proof(nextBearer),expires},guestHeaders)
 await enroll({...claim,payload:"a".repeat(12001)},applicant,400)
 await enroll({...claim,payload:"="},applicant,400)
 await enroll({...claim,ref:secret()},applicant,403)
 await enroll(claim,{...applicant,...headers},403)
 await enroll(claim,{...applicant,authorization:"Bearer "+secret()},403)
 const otherClaim={...claim,slot:secret(16),ref:secret(),payload:"competing_request"}
 const otherBearer=secret()
 await send(accounts,"/v1/request",{ref:otherClaim.ref,slot:otherClaim.slot,digest:proof(otherBearer),expires},headers)
 const [won]=await compete("/v1/enroll",[{input:claim,auth:applicant},{input:otherClaim,auth:{...headers,authorization:"Bearer "+otherBearer}}],403)
 assert.deepEqual(await enroll(inspect),{payload:won.input.payload})
 const replacement={...offer,ticket:secret()}
 await enroll(replacement)
 await enroll(claim,applicant,403)
 await enroll({...inspect,action:"close"},device,403)
 await directory.exec("UPDATE enrollments SET expires=0 WHERE handle=?",handle)
 await enroll({...inspect,ticket:replacement.ticket},device,403)
 await sweep(accounts)
 assert.equal((await directory.exec("SELECT count(*) n FROM enrollments WHERE handle=?",handle))[0].n,0)
 // Reopening on another signed-in session of the same account works.
 // A prior application may already have consumed the first registration.
 claim.ref=secret()
 const heldDevice={ref:claim.ref,slot:nextSlot,digest:proof(nextBearer),expires}
 const replacementSession=secret()
 const replacementHeaders={"x-formola-session":replacementSession}
 await directory.exec("INSERT INTO sessions SELECT ?,account,issued,expires FROM sessions WHERE digest=?",proof(replacementSession),proof(guest.session))
 await send(accounts,"/v1/request",heldDevice,guestHeaders)
 await send(accounts,"/v1/request",heldDevice,headers,403)
 await send(accounts,"/v1/request",heldDevice,replacementHeaders)
 // A retry after receipt loss must preserve the first ciphertext.
 enrollmentLink.ticket=secret()
 for(const message of [inspect,offer,claim,answer,collect])message.ticket=enrollmentLink.ticket
 await enroll(offer)
 await enroll(claim,{...applicant,...replacementHeaders})
 await send(accounts,"/v1/request",heldDevice,replacementHeaders)
 await enroll({...claim,payload:"retry"},applicant)
 assert.equal((await directory.exec("SELECT count(*) n FROM requests WHERE ref=?",proof(claim.ref)))[0].n,0)
 await enroll(offer)
 assert.deepEqual(await enroll(inspect),{payload:claim.payload})
 assert.deepEqual(await enroll(collect,applicant),{})
 await enroll(answer,device,403)
 await enroll(collect,{...applicant,...headers},403)
 await enroll(collect,{...applicant,authorization:"Bearer "+secret()},403)
 const [heldRequest]=await directory.exec("SELECT ticket,ref,digest FROM enrollments WHERE handle=?",handle)
 assert.deepEqual([heldRequest.ticket,heldRequest.ref,heldRequest.digest],[proof(enrollmentLink.ticket),proof(claim.ref),proof(nextBearer)])
 assert.deepEqual(await send(accounts,"/v1/discover",{},guestHeaders),{workspaces:[],invitations:[]})
 // The explicit claim survives sign-out. No signed-out session can
 // collect its answer. Approval still needs the owner's device and cut.
 await send(accounts,"/v1/signout",{},guestHeaders)
 await send(accounts,"/v1/signout",{},replacementHeaders)
 await enroll(collect,applicant,401)
 const heldGrant=await send(accounts,"/v1/invite",{ref:claim.ref,handle,owner:slot},device)
 const now=Math.floor(Date.now()/1000)
 guestHeaders["x-formola-session"]=applicant["x-formola-session"]=secret()
 await directory.exec("INSERT INTO sessions VALUES(?,?,?,?)",proof(guestHeaders["x-formola-session"]),guest.account,now,now+3600)
 await send(accounts,"/v1/request",heldDevice,guestHeaders)
 await enroll(claim,applicant)
 // Each invitation ends the one before, also when two are made at once.
 const offers=await Promise.all([1,2].map(async()=>{
  const input={handle,owner:slot,recipient:guest.account,ref:secret()}
  return {input,value:await send(accounts,"/v1/invite",input,device)}
 }))
 const [{ref:kept}]=await directory.exec("SELECT ref FROM invites WHERE handle=?",handle)
 const {input:invitation,value:grant}=offers.find(o=>proof(o.input.ref)===kept)
 assert.equal(grant.alias,heldGrant.alias)
 const ended=offers.find(o=>proof(o.input.ref)!==kept).input
 await send(accounts,"/v1/pair",{ref:ended.ref,slot:nextSlot,digest:proof(nextBearer)},guestHeaders,403)
 await send(accounts,"/v1/receive",{ref:ended.ref},headers,403)
 const registration={ref:invitation.ref,slot:nextSlot,digest:proof(nextBearer)}
 // The owner waits here for the invited device. Nobody writes before it has paired.
 for(const auth of [headers,guestHeaders]){
  assert.deepEqual(await send(accounts,"/v1/receive",{ref:invitation.ref},auth),{messages:[]})
  await send(accounts,"/v1/send",{ref:invitation.ref,seq:0,payload:"0102"},auth,403)
 }
 await send(accounts,"/v1/pair",registration,headers,403)
 await send(accounts,"/v1/pair",{...registration,slot},guestHeaders,403)
 const {seconds,...place}=await send(accounts,"/v1/pair",registration,guestHeaders)
 assert.deepEqual(place,{handle,alias:grant.alias})
 assert(seconds>290 && seconds<=300)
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
 // Whoever is being let in waits for the copy. Whoever is being removed is out.
 await op("head",{gen},undefined,true,gen===1?409:403)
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
 await enroll(answer)
 await enroll({...answer,payload:"retry"})
 const freshSession=secret()
 await directory.exec("INSERT INTO sessions SELECT ?,account,issued,expires FROM sessions WHERE digest=?",proof(freshSession),proof(guestHeaders["x-formola-session"]))
 const again={...applicant,"x-formola-session":freshSession}
 assert.deepEqual(await enroll(collect,again),{payload:answer.payload})
 await send(accounts,"/v1/signout",{},again)
 await enroll(collect,again,401)
 assert.deepEqual(await enroll(collect,applicant),{payload:answer.payload})
 const page=await op("checkpoint",{gen:2,index:0},undefined,true)
 assert.equal(page.frames.at(-1).kind,"welcome")
 await op("recovery",{gen:2,index:0},undefined,true,403)
 await op("recovery",{gen:2,index:0},undefined,false,403)
 assert.equal((await op("recovery",{gen:2,index:0,slot:secret(16)})).total,2)
 }else await op("head",{gen:3},undefined,true,403)
 await op("cleanup",{gen:gen+1})
 }
 await enroll(collect,applicant,403)
 await enroll(answer,device,403)
 await enroll({...inspect,action:"close"})
 await enroll({...inspect,action:"close"})
 await enroll(claim,applicant,403)
 console.log("sealed enrollment claim race, first answer, account continuity, expiry and removal passed")
 // Seven authenticated owner lookups above, including both unpublished states.
 if(Math.floor((Date.now()+120_000)/86_400_000)===firstDay){
 for(let i=7;i<24;i++)assert.deepEqual(await generation(),{gen:3})
 const {retryAfter}=await generation(headers,429)
 assert(retryAfter>0 && Math.floor((Date.now()/1000+retryAfter+60)/86400)===firstDay+1)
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
 await send(accounts,"/v1/discover",{},guestHeaders,401)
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
 // Nothing says that the workspace is off already. Its page comes first.
 await op("retire",{gen:3},undefined,false,409)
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
 // An account that is closing keeps out a page whose permit was used before.
 const publications=await mf.unsafeGetDurableObjectStorage(workers[2].config.name,"Publications",{name:"publications-v1"})
 await publications.exec("INSERT INTO retiring VALUES(?,?)",account,Math.floor(Date.now()/1000)+60)
 await write(await authorize("create",copy,0,fresh(16),fresh()),403)
 await publications.exec("DELETE FROM retiring")
 const badgeRef=fresh(),badge=JSON.stringify({count:12,observed:Math.floor(Date.now()/1000),seq:1})
 const posted=await write(await authorize("badge",badge,0,fresh(16),badgeRef))
 assert.equal((await send(view,"/p/"+posted.link)).fields.count,12)
 await write(await authorize("badge",badge,1,fresh(16),badgeRef),409)
 await send(view,"/v1/report",{link:posted.link,reason:"privacy"})
 const opHeaders={"x-operator":operator}
 await send(publish,"/v1/queue",{unexpected:true},opHeaders,400)
 const queue=await send(publish,"/v1/queue",{},opHeaders)
 assert.deepEqual(queue.reports.map(({link,reason})=>({link,reason})),[{link:posted.link,reason:"privacy"}])
 assert(!JSON.stringify(queue).includes(account))
 await send(publish,"/v1/moderate",{link:posted.link,action:"remove"},opHeaders)
 await send(view,"/p/"+posted.link,undefined,{},404)
 // Taking the page down first does not get its author around a block.
 const gone=fresh(),reported=await write(await authorize("create",copy,0,fresh(16),gone))
 await send(view,"/v1/report",{link:reported.link,reason:"abuse"})
 await write(await authorize("withdraw","{}",1,fresh(16),gone))
 await send(publish,"/v1/moderate",{link:reported.link,action:"block"},opHeaders)
 assert.deepEqual((await send(publish,"/v1/queue",{},opHeaders)).reports,[])
 await write(await authorize("create",copy,0,fresh(16),fresh()),403)
 await publications.exec("DELETE FROM blocked WHERE account=?",account)
 const revokedPermit=await authorize("create",copy,0,fresh(16),fresh())
 const disabled=secret(16)
 await send(relay,"/v1/policy",{handle,slot,revision:disabled,expected:policy,enabled:false,members:false},device)
 await write(revokedPermit,403)
 await send(relay,"/v1/policy",{handle,slot,revision:policy,expected:disabled,enabled:true,members:false},device)
 // Advance just this synthetic row past the 24 h removal deadline. The
 // actual public route and scheduled sweep must independently enforce expiry.
 const expiring=await write(await authorize("create",copy,0,fresh(16),fresh()))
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
 await generation(headers,401)
 console.log("fresh owner generation pinning, staged and finalized cuts, member and signed-out denials passed")
 await write(pending,403)
 await transfer("read",binary,401)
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
  const {retryAfter}=await send(accounts,"/v1/poll",{transaction},auth,index===3?429:200)
  assert(index===3 ? retryAfter>3000 && retryAfter<=3600 : retryAfter===undefined)
  if(index<3)await send(accounts,"/v1/cancel",{transaction},auth)
 }
 console.log("hourly account allowance persists after cancellation and sign-out")
 const { accountControls }=await import("./account-controls.mjs")
 await accountControls({mf,workers,clients,accounts,relay,send,compete,sweep,
  as:(id,profile={})=>{providerAccount=id;providerProfile=profile},
  disturb:(path,answer)=>{trouble={path,answer}}})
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
  const [last,blocked]=await compete("/v1/reserve",participants,413)
  assert.deepEqual(await send(accounts,"/v1/reserve",last.input,last.auth),last.value)
  await send(accounts,"/v1/reserve",blocked.input,blocked.auth,413)
  assert.deepEqual(await send(accounts,"/v1/capacity",{}),{available:false})
  for(const {auth} of participants) {
   assert.deepEqual((await send(accounts,"/v1/discover",{},auth)).workspaces,[])
   await send(accounts,"/v1/signout",{},auth)
  }
  console.log("concurrent final-slot requests, exact replay, capacity refusal and hidden reservations passed")
 }
}
// Start separately with the real device-only policy. Changing a secret must also
// fence an already issued session and a verified but unconfirmed sign-in.
async function restrictedTrial() {
 const vars={...settings(4,secret()),LOGIN_MODE:"private-device",TESTER_IDS:"123,456"}
 const {mf,workers,options}=pilot(vars,provider)
 const directory=()=>mf.unsafeGetDurableObjectStorage(workers[0].config.name,"Directory",{name:"directory-v1"})
 const post=async(route,body,status,headers={})=>{
  const res=await mf.dispatchFetch(accounts+"/v1/"+route,{method:"POST",body:JSON.stringify(body),
   headers:{"content-type":"application/json",...headers},redirect:"manual"})
  assert.equal(res.status,status,route)
  return res.json()
 }
 const start=async()=>{
  const proofKey=secret()
  const {transaction}=await post("device",{initiator:proof(proofKey)},200)
  const headers={"x-formola-initiator":proofKey}
  return {
   poll:status=>post("poll",{transaction},status,headers),
   confirm:status=>post("confirm",{transaction,account:"123"},status,headers),
  }
 }
 try {
  await post("web",{initiator:secret()},403,{origin:vars.APP_ORIGIN})
  const callback=await mf.dispatchFetch(accounts+"/v1/callback?state="+secret()+"&code=synthetic")
  assert.equal(callback.status,403)
  await callback.arrayBuffer()
  const [denied,owner,pending]=await Promise.all([start(),start(),start()])
  await sleep(1150)
  providerAccount=1234
  const before=revoked
  assert.deepEqual(await denied.poll(403),{error:"denied",v:1})
  assert.equal(revoked,before+1)
  await denied.confirm(403)
  const db=await directory()
  for(const table of ["users","sessions","login_rate"]) assert.deepEqual(await db.exec("SELECT * FROM "+table),[])
  providerAccount=123
  await owner.poll(200)
  await pending.poll(200)
  const {session}=await owner.confirm(200)
  const auth={"x-formola-session":session}
  const slot=fixture.cases.activate.header.slot,bearer=secret()
  const {handle}=await post("reserve",{op:secret(16),slot,digest:proof(bearer)},200,auth)
  const {ticket}=await post("initialize",{handle,confirmed:true},200,auth)
  const activate=async()=>{
   const meta=fixture.cases.activate
   const body=Buffer.from(Buffer.from(meta.hex,"hex").toString("latin1").replace(meta.header.handle,handle),"latin1")
   const res=await (await mf.getWorker(workers[1].config.name)).fetch(relay+meta.route,{method:"POST",
    headers:{...auth,"content-type":"application/octet-stream",authorization:"Bearer "+bearer,"x-formola-ticket":ticket},body})
   await res.arrayBuffer()
   return res.status
  }
  assert.equal(await activate(),200)
  await post("sessions",{},200,auth)
  // Exercise the operator's real action with the same SQLite Durable Objects.
  workers[0].config.env.TESTER_IDS.value="456"
  await mf.setOptions(options)
  await pending.poll(403)
  await pending.confirm(403)
  await post("discover",{},401,auth)
  assert.equal(await activate(),401)
  const changed=await directory()
  assert.equal((await changed.exec("SELECT COUNT(*) n FROM sessions"))[0].n,1)
  const hour=Math.floor(Date.now()/3600000)
  // Include the next hour so crossing the boundary during the check is harmless.
  for(const key of [hour,hour+1]) await changed.exec("INSERT OR REPLACE INTO device_starts VALUES(?,24)",key)
  const {retryAfter}=await post("device",{initiator:secret()},429)
  assert(retryAfter>=1 && retryAfter<=3600)
  console.log("private tester identities, device-only login, start budget, directory and relay exclusion passed")
 } finally {await mf.dispose()}
}
try {
 try {await run()} finally {await mf.dispose()}
 if(!smallPilot)await restrictedTrial()
} catch {
 // Do not print requests, dynamic callback parameters or assertion payloads.
 console.error("Synthetic Worker integration failed")
 process.exitCode=1
}
