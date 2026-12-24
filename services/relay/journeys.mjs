// Runs a command against the built account and relay Workers over loopback, with an invented GitHub.
// The command finds them in TEST_ACCOUNTS and TEST_RELAY. A person approves a sign-in code there with
// POST {code,id,login?,name?} to TEST_GITHUB, or refuses it by leaving out the id. {handle,seconds} makes
// the invitation to that workspace so much older. Synthetic data only.
import { spawn } from "node:child_process"
import { randomInt } from "node:crypto"
import { once } from "node:events"
import { createServer } from "node:http"
import { Response as Result } from "miniflare"
import { accounts,pilot,relay,secret,settings } from "./pilot.mjs"

const restricted = process.argv[2] === "--trial"
const [executable,...args]=process.argv.slice(restricted ? 3 : 2)
if(!executable) throw new Error("Name a command to run")
const limit=2**20

// Each flow has its own codes, so several people can sign in at the same time.
const flows=[]
const reply=x=>Result.json(x)
async function github(req) {
 const uri=new URL(req.url)
 const input=req.method==="POST"||req.method==="DELETE"?await req.json():{}
 const granted=token=>flows.find(f=>f.token===token && f.person)
 switch(uri.origin+uri.pathname) {
 case "https://github.com/login/device/code": {
  const letters=()=>Array.from({length:4},()=>"BCDFGHJKLMNPQRSTVWXZ"[randomInt(20)]).join("")
  const flow={device:secret(),code:`${letters()}-${letters()}`,token:secret()}
  flows.push(flow)
  return reply({device_code:flow.device,user_code:flow.code,verification_uri:"https://github.com/login/device",interval:1,expires_in:600})
 }
 case "https://github.com/login/oauth/access_token": {
  const flow=flows.find(f=>f.device===input.device_code)
  if(flow?.refused) return reply({error:"access_denied"})
  return reply(flow?.person?{scope:"",access_token:flow.token}:{error:"authorization_pending"})
 }
 case "https://api.github.com/applications/synthetic/token": {
  const flow=granted(input.access_token)
  if(!flow) return new Result(null,{status:404})
  if(req.method==="DELETE") { flow.person=undefined; return new Result(null,{status:204}) }
  return reply({app:{client_id:"synthetic"},scopes:[],user:{id:flow.person.id}})
 }
 case "https://api.github.com/user": {
  const flow=granted(req.headers.get("authorization")?.replace("Bearer ",""))
  // GitHub always sends more than this. Nothing but these three may go further.
  return flow?reply({...flow.person,email:"canary@invalid.example"}):new Result(null,{status:401})
 }
 }
 throw new Error("outbound request refused")
}

const vars=settings(19,secret())
if(restricted) Object.assign(vars,{LOGIN_MODE:"private-device",TESTER_IDS:"123,456",PILOT_SLOTS:"4",ENABLE:"closed"})
const {mf,workers}=pilot(vars,github)
const servers=[]
async function front(answer) {
 const server=createServer(async(req,res)=>{
  try {
   const chunks=[]
   let size=0
   for await(const chunk of req) {
    size+=chunk.length
    if(size>limit) throw new Error("too large")
    chunks.push(chunk)
   }
   const {connection,host,"content-length":_,...headers}=req.headers
   const response=await answer(req.url,{method:req.method,headers,body:req.method==="POST"?Buffer.concat(chunks):undefined,redirect:"manual"})
   const body=Buffer.from(await response.arrayBuffer())
   // The service names the time itself. This server's own would hide a missing one.
   res.sendDate=false
   const date=response.headers.get("date")
   if(response.headers.has("cache-control"))res.setHeader("Cache-Control",response.headers.get("cache-control"))
   res.writeHead(response.status,{"content-type":response.headers.get("content-type")??"","content-length":body.length,...date&&{date}})
   res.end(body)
  } catch {
   res.destroy()
  }
 })
 server.listen(0,"127.0.0.1")
 await once(server,"listening")
 servers.push(server)
 return "http://127.0.0.1:"+server.address().port
}
let code=1
try {
 const inner=await mf.getWorker(workers[1].config.name)
 const directory=await mf.unsafeGetDurableObjectStorage(workers[0].config.name,"Directory",{name:"directory-v1"})
 const env={...process.env,TEST_RESTRICTED_TRIAL:restricted?"1":"0",
  TEST_ACCOUNTS:await front((path,init)=>mf.dispatchFetch(accounts+path,init)),
  TEST_RELAY:await front((path,init)=>inner.fetch(relay+path,init)),
  TEST_GITHUB:await front(async(_,{body})=>{
   const {code,handle,seconds,...person}=JSON.parse(body)
   if(handle) {
    await directory.exec("UPDATE invites SET expires=expires-? WHERE handle=?",seconds,handle)
    return new Result(null,{status:204})
   }
   const flow=flows.find(f=>f.code===code)
   if(!flow) return new Result(null,{status:404})
   // Five sign-ins an hour are not enough to fill an account. That limit has its own test.
   if(person.id) await directory.exec("DELETE FROM login_rate WHERE github=?",String(person.id))
   if(person.id) flow.person=person
   else flow.refused=true
   return new Result(null,{status:204})
  })}
 const child=spawn(executable,args,{env,stdio:"inherit"})
 for(const signal of ["SIGINT","SIGTERM"]) process.on(signal,()=>child.kill(signal))
 code=await new Promise(done=>child.on("exit",status=>done(status??1)).on("error",()=>done(127)))
} finally {
 for(const server of servers) { server.close(); server.closeAllConnections() }
 await mf.dispose()
}
process.exitCode=code
