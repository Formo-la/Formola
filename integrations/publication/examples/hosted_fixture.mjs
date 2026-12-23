// This driver accepts the relay integration's in-memory synthetic fixture only.
import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { createHash } from "node:crypto"
import { createInterface } from "node:readline"
import { resolve } from "node:path"

const sha = s => createHash("sha256").update(s).digest("hex")

export async function run({clients, mf, accounts, relay, publish, view, session, account, bearer, slot, handle, send}) {
    assert.deepEqual([accounts,relay,publish,view], [
        "https://accounts.invalid", "https://relay.invalid", "https://publish.invalid", "https://public.invalid",
    ])
    const target = process.env.CARGO_TARGET_DIR || resolve(import.meta.dirname, "../../../target")
    const bin = resolve(target, "debug/examples/hosted_fixture")
    const child = spawn(bin, ["--synthetic-pipe"], {env:{}, stdio:["pipe","pipe","inherit"],timeout:45000})
    const done = new Promise(resolve => {
        child.once("error",()=>resolve(-1))
        child.once("exit",code=>resolve(code))
    })
    const write = obj => child.stdin.write(JSON.stringify(obj)+"\n")
    let badge
    const expected = [
        "policy","permit","write","status","permit","write",
        "permit","write","permit","write","remove",
    ].map(op=>"/v1/"+op)
    try {
        write({fixture:"miniflare.synthetic.v1",session,account,bearer,slot,handle})
        for await(const line of createInterface({input:child.stdout})){
            const {uri,headers,body} = JSON.parse(line)
            const {origin,pathname} = new URL(uri)
            assert(uri===origin+pathname && pathname===expected.shift())
            const relayPost = ["/v1/policy","/v1/permit"].includes(pathname)
            const removal = pathname==="/v1/remove"
            assert(origin===(relayPost ? relay : removal ? accounts : publish))
            assert(!("cookie" in headers) && !("origin" in headers))
            if(relayPost||removal){
                assert(headers["x-formola-session"]===sha(session))
                headers["x-formola-session"]=session
            } else assert(!("x-formola-session" in headers))
            if(relayPost){
                assert(headers.authorization===sha("Bearer "+bearer))
                headers.authorization="Bearer "+bearer
            } else assert(!("authorization" in headers))
            const init={method:"POST",headers,body,redirect:"manual"}
            const response = removal
                ? await mf.dispatchFetch(uri,init)
                : await clients.get(origin).fetch(uri,init)
            assert.equal(response.status,200,pathname)
            const text=await response.text()
            if(pathname==="/v1/write"){
                const {link,withdrawn}=JSON.parse(text)
                const page=await send(view,"/p/"+link,undefined,{},withdrawn?404:200)
                const {action}=JSON.parse(body)
                if(action==="create") assert.deepEqual(page.fields,{title:"نص <tag>"})
                if(action==="update") assert.deepEqual(page.fields,{title:"نص <tag>",description:"Line 1\nLine 2"})
                if(action==="badge"){
                    assert.equal(page.fields.count,2)
                    badge=link
                }
            }
            if(removal){
                assert(badge)
                await send(view,"/p/"+badge,undefined,{},404)
            }
            write({status:response.status,type:response.headers.get("content-type"),
                cache:response.headers.get("cache-control"),body:text})
        }
        assert.equal(await done,0)
        assert.equal(expected.length,0)
        console.log("Rust policy, consent, lost write, status, update, withdrawal, badge and account removal passed")
    } finally {
        child.stdin.end()
        if(child.exitCode===null)child.kill()
    }
}
