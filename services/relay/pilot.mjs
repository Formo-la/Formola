// The built Workers on this computer. Every outbound request goes to the caller's fixture.
import { createHash,randomBytes } from "node:crypto"
import { readFileSync, readdirSync } from "node:fs"
import { resolve } from "node:path"
import { Miniflare } from "miniflare"

export const secret = (n=32) => randomBytes(n).toString("hex")
export const proof = s => createHash("sha256").update(Buffer.from(s,"hex")).digest("hex")
export const accounts="https://accounts.invalid", relay="https://relay.invalid"
export const settings = (slots, operator) => ({PILOT_SLOTS:String(slots),ADMISSION:"open",ENABLE:"open",
 LOGIN_MODE:"fixture",TESTER_IDS:"",CLIENT_ID:"synthetic",CLIENT_SECRET:secret(),APP_ORIGIN:"https://app.invalid",CALLBACK:accounts+"/v1/callback",
 OPERATOR_DIGEST:proof(operator)})

function worker(service, vars, provider) {
 const root=resolve(import.meta.dirname,"..",service,".cloudflare/output/v1/workers/default")
 const config=JSON.parse(readFileSync(resolve(root,"worker.config.json"),"utf8"))
 const bundle=resolve(root,"bundle")
 const modules={}
 for(const filename of readdirSync(bundle,{recursive:true})){
 if(filename.endsWith(".wasm"))modules[filename]={type:"wasm",contents:readFileSync(resolve(bundle,filename))}
 if(filename.endsWith(".js"))modules[filename]={type:"esm",contents:readFileSync(resolve(bundle,filename),"utf8")}
 }
 config.manifest={modules,mainModule:config.manifest.mainModule}
 for(const key of Object.keys(config.env))if(key in vars)config.env[key]={type:"text",value:vars[key]}
 const dev={outboundService:{type:"fetcher",handler:provider}}
 return {config,dev}
}
/** Accounts, relay and publication, in that order. */
export function pilot(vars, provider) {
 const workers=["accounts","relay","publication"].map(name=>worker(name,vars,provider))
 const options={workers,unsafeInspectDurableObjects:true,cf:false,host:"127.0.0.1",port:0,enableDevRegistry:false,logRequests:false}
 return {mf:new Miniflare(options),workers,options}
}
