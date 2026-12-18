// Only a trusted local fixture executable may be supplied. Never forward child output.
import { spawn } from "node:child_process"
import { createServer } from "node:http"
import { once } from "node:events"
import { resolve } from "node:path"
import { createInterface } from "node:readline"

function requireCheck(ok) {
 if (!ok) throw new Error("synthetic account fixture failed")
}

export async function accountFixture(executable,dispatch,relay) {
 requireCheck(typeof executable==="string" && executable.length>0 && !executable.startsWith("-"))
 // Only forward the exact binary test sequence to the in-memory Worker.
 const operations=["capabilities","head","activate","stage","publish","head","recovery"]
 let next=0,port,session,index=0,receipt,request
 const server=createServer({requestTimeout:15000},async(req,res)=>{
  try {
   const op=operations[next++]
   requireCheck(op && req.method==="POST" && req.url==="/v1/"+op && req.headers.host==="127.0.0.1:"+port)
   requireCheck(index===(op==="recovery"?13:11))
   const headers={"content-type":"application/octet-stream"}
   requireCheck(req.headers["content-type"]===headers["content-type"])
   for(const key of ["authorization","x-formola-ticket","x-formola-session"]) {
    const value=req.headers[key]
    const needed=key==="authorization"?!["capabilities","recovery"].includes(op):
      key==="x-formola-ticket"?op==="activate":op!=="capabilities"
    if(!needed) requireCheck(value===undefined)
    else {
     requireCheck(typeof value==="string" && (key==="authorization"?/^Bearer [0-9a-f]{64}$/:/^[0-9a-f]{64}$/).test(value))
     if(key==="x-formola-session") requireCheck(value===session)
     headers[key]=value
    }
   }
   const chunks=[]
   let n=0
   for await(const chunk of req) {
    n+=chunk.length
    requireCheck(n<=557060)
    chunks.push(chunk)
   }
   const body=Buffer.concat(chunks)
   requireCheck(!body.includes("checkpoint sky orchard"))
   const response=await relay(req.url,{method:"POST",headers,body,redirect:"manual"})
   const result=Buffer.from(await response.arrayBuffer())
   requireCheck(next===2?[403,404].includes(response.status):response.status===200)
   requireCheck(result.length<=557060 && !result.includes("checkpoint sky orchard"))
   res.writeHead(response.status,{"content-type":response.headers.get("content-type")??"","content-length":result.length})
   res.end(result)
  } catch {
   next=-100
   res.destroy()
  }
 })
 server.listen(0,"127.0.0.1")
 await once(server,"listening")
 port=server.address().port
 const child=spawn(resolve(executable),[],{env:{},stdio:["pipe","pipe","ignore"]})
 const exit=once(child,"exit").then(([code])=>code,()=>null)
 const timer=setTimeout(()=>child.kill(),90000)
 child.stdin.on("error",()=>child.kill())
 const pairing=process.argv.includes("--account-pairing")
 child.stdin.write((pairing?"account-v3 ":"account-v2 ")+port+"\n")
 const expected=["device","poll","confirm","discover","reserve","reserve","recovery-info","initialize","recovery-info","discover","initialize","discover","recovery-info","signout"]
 if(pairing) expected.splice(-1,0,"invite","pair","send","receive","send","receive","send","receive","send","receive","send","receive","send","receive","abort")
 try {
  for await(const line of createInterface({input:child.stdout})) {
   requireCheck(line.length<=65536)
   const req=JSON.parse(line)
   const op=expected[index++]
   requireCheck(op && req.path==="/v1/"+op && req.content_type==="application/json" && req.body.length<=(op==="send"?33792:32768) && !req.body.includes("checkpoint sky orchard"))
   const headers={"content-type":req.content_type}
   if(op==="device") requireCheck(req.credential===null)
   else {
    const [key,value]=req.credential
    requireCheck(key===(["poll","confirm"].includes(op)?"x-formola-initiator":"x-formola-session"))
    requireCheck(/^[a-f0-9]{64}$/.test(value))
    if(key==="x-formola-session") requireCheck(value===session)
    headers[key]=value
   }
   if(op==="invite"){
    requireCheck(typeof req.authorization==="string" && /^Bearer [0-9a-f]{64}$/.test(req.authorization))
    headers.authorization=req.authorization
   } else requireCheck(req.authorization===undefined)
   const response=await dispatch(req.path,{method:"POST",headers,body:req.body,redirect:"manual"})
   const text=await response.text()
   requireCheck(text.length<=(op==="receive"?24*33792:32768) && !text.includes("only-synthetic") && !text.includes("checkpoint sky orchard"))
   requireCheck(response.status===(op==="recovery-info" && index<13?403:200))
   if(op==="confirm") session=JSON.parse(text).session
   if(op==="signout") requireCheck(next===operations.length)
   if(op==="reserve") {
    if(receipt!==undefined) requireCheck(receipt===text && request===req.body)
    receipt=text
    request=req.body
   }
   child.stdin.write(JSON.stringify([response.status,text])+"\n")
  }
  requireCheck(await exit===0 && index===expected.length && next===operations.length)
  if(pairing) console.log("Real Rust TLS comparison on hosted mailbox and cancellation before admission passed")
  console.log("Rust device login, identical reservation retry, kit readback, unpublished denial, encrypted activation, verified recovery fork and sign-out passed")
 } catch {
  throw new Error("synthetic account exchange failed")
 } finally {
  server.close()
  server.closeAllConnections()
  clearTimeout(timer)
  if(child.exitCode===null) child.kill()
 }
}
