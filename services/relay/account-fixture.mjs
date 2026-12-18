// Only a trusted local fixture executable may be supplied. Never forward child output.
import { spawn } from "node:child_process"
import { once } from "node:events"
import { resolve } from "node:path"
import { createInterface } from "node:readline"

function requireCheck(ok) {
 if (!ok) throw new Error("synthetic account fixture failed")
}

export async function accountFixture(executable,dispatch) {
 requireCheck(typeof executable==="string" && executable.length>0 && !executable.startsWith("-"))
 const child=spawn(resolve(executable),[],{env:{},stdio:["pipe","pipe","ignore"]})
 const exit=once(child,"exit").then(([code])=>code,()=>null)
 const timer=setTimeout(()=>child.kill(),90000)
 child.stdin.on("error",()=>child.kill())
 child.stdin.write("account-fixture-v1\n")
 const expected=["device","poll","confirm","discover","reserve","reserve","recovery-info","initialize","recovery-info","discover","signout"]
 let index=0,receipt,request
 try {
  for await(const line of createInterface({input:child.stdout})) {
   requireCheck(line.length<=65536)
   const req=JSON.parse(line)
   const op=expected[index++]
   requireCheck(op && req.path==="/v1/"+op && req.content_type==="application/json" && req.body.length<=32768)
   const headers={"content-type":req.content_type}
   if(op==="device") requireCheck(req.credential===null)
   else {
    const [key,value]=req.credential
    requireCheck(key===(["poll","confirm"].includes(op)?"x-formola-initiator":"x-formola-session"))
    requireCheck(/^[a-f0-9]{64}$/.test(value))
    headers[key]=value
   }
   const response=await dispatch(req.path,{method:"POST",headers,body:req.body,redirect:"manual"})
   const text=await response.text()
   requireCheck(text.length<=32768 && !text.includes("only-synthetic"))
   requireCheck(response.status===(op==="recovery-info"?403:200))
   if(op==="reserve") {
    if(receipt!==undefined) requireCheck(receipt===text && request===req.body)
    receipt=text
    request=req.body
   }
   child.stdin.write(JSON.stringify([response.status,text])+"\n")
  }
  requireCheck(await exit===0 && index===expected.length)
  console.log("Rust device login, identical reservation retry, kit readback, unpublished recovery denial and sign-out passed")
 } catch {
  throw new Error("synthetic account exchange failed")
 } finally {
  clearTimeout(timer)
  if(child.exitCode===null) child.kill()
 }
}
