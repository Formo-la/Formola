// Sign-in places, invitations, interrupted reservations and closing, against the
// built Workers. Every account here is synthetic. The pilot ends as it began.
import assert from "node:assert/strict"
import { createHash,randomBytes } from "node:crypto"
import { setTimeout as sleep } from "node:timers/promises"

const sha = bytes => createHash("sha256").update(bytes).digest("hex")
const secret = (n=32) => randomBytes(n).toString("hex")
const proof = s => sha(Buffer.from(s,"hex"))
const clock = () => Math.floor(Date.now()/1000)

export async function accountControls({mf,workers,clients,accounts,relay,send,compete,sweep,as,disturb}) {
 const open=(index,type,name)=>mf.unsafeGetDurableObjectStorage(workers[index].config.name,type,{name})
 const directory=await open(0,"Directory","directory-v1")
 const publications=await open(2,"Publications","publications-v1")
 const rows=(query,...values)=>directory.exec(query,...values)
 const tables=(await rows("SELECT name FROM sqlite_master WHERE type='table'")).map(t=>t.name).filter(n=>!/^(_cf|sqlite)_/.test(n))
 // Every request is counted, so the daily counter is the one row that may change.
 async function snapshot() {
  const all={}
  for(const name of tables) if(name!=="usage") all[name]=await rows(`SELECT * FROM ${name}`)
  return all
 }
 async function forgotten(...names) {
  const stored=JSON.stringify(await snapshot())
  for(const name of names) assert(!stored.includes(name))
 }
 const count=async()=>(await rows("SELECT COUNT(*) n FROM spaces"))[0].n
 const begun=await rows("SELECT * FROM spaces ORDER BY handle")

 // Start every device flow together, because each has to wait before its first poll.
 const flows=await Promise.all(Array.from({length:32},async()=>{
  const seed=secret()
  const {transaction}=await send(accounts,"/v1/device",{initiator:proof(seed)})
  return {transaction,auth:{"x-formola-initiator":seed}}
 }))
 await sleep(1150)
 async function identify(id,profile) {
  // Filling eight places takes more sign-ins than one hour allows. That limit has its own test.
  await rows("DELETE FROM login_rate WHERE github=?",String(id))
  const flow=flows.pop()
  const poll=()=>send(accounts,"/v1/poll",{transaction:flow.transaction},flow.auth)
  as(id,profile)
  const seen=await poll()
  const input=replace=>({transaction:flow.transaction,account:String(id),replace})
  return {seen,poll,input,auth:flow.auth,confirm:(replace,expected)=>send(accounts,"/v1/confirm",input(replace),flow.auth,expected)}
 }
 const race=(...requests)=>Promise.all(requests.map(async([path,input,{auth}])=>{
  const response=await mf.dispatchFetch(accounts+path,{method:"POST",headers:{"content-type":"application/json",...auth},body:JSON.stringify(input)})
  await response.text()
  return response.status
 }))
 const place=({session,account})=>({account,stored:proof(session),name:proof(proof(session)),auth:{"x-formola-session":session}})
 const signIn=async id=>place(await (await identify(id)).confirm())
 const age=(who,by)=>rows("UPDATE sessions SET issued=issued-? WHERE digest=?",by,who.stored)
 const close=(who,expected)=>send(accounts,"/v1/close",{},who.auth,expected)
 async function blocked(who,reasons) {
  const before=await snapshot()
  assert.deepEqual(await close(who,202),{closed:false,owned:0,copies:false,fresh:true,...reasons})
  assert.deepEqual(await snapshot(),before)
 }

 const person=await identify(801,{login:"octo-cat",name:"  Synthetic Person ",email:"canary@invalid.example"})
 assert.deepEqual(person.seen,{account:"801",revoked:true,login:"octo-cat",name:"Synthetic Person"})
 assert.deepEqual(await person.poll(),{account:"801",revoked:true})
 const unshown=async()=>{
  const stored=JSON.stringify(await snapshot())
  assert(stored.includes('"801"') && !/octo-cat|Synthetic Person|canary/.test(stored))
 }
 await unshown()
 assert.deepEqual(Object.keys(await person.confirm()).sort(),["account","expires","session"])
 await unshown()
 const unusual=await identify(802,{login:"-octo",name:"bell\u0007"})
 assert.deepEqual(unusual.seen,{account:"802",revoked:true})
 const outsider=place(await unusual.confirm())
 console.log("one-time login and name, absent from storage and from later polls passed")

 // GitHub fails now and then. A sign-in that never got a code keeps no place, and one
 // whose code still counts goes on. A code that was used up without a name is over.
 const flowing=async()=>(await rows("SELECT COUNT(*) n FROM login"))[0].n
 const waiting=await flowing()
 const silence=()=>{throw new Error("no answer")}
 for(const [answer,expected] of [[silence,503],[()=>502,503],[()=>404,403]]) {
  disturb("/login/device/code",answer)
  await send(accounts,"/v1/device",{initiator:proof(secret())},{},expected)
 }
 assert.equal(await flowing(),waiting)
 const shaky=flows.pop()
 const ask=(flow,expected)=>send(accounts,"/v1/poll",{transaction:flow.transaction},flow.auth,expected)
 const due=()=>rows("UPDATE login SET after=? WHERE transaction_id=?",clock(),shaky.transaction)
 as(811)
 for(const answer of [silence,()=>502,()=>429]) {
  disturb("/login/oauth/access_token",answer)
  await ask(shaky,503)
  await due()
 }
 // A caller that hung up asks again while GitHub is still busy with its first question.
 let arrive,go
 const arrived=new Promise(done=>{arrive=done}),released=new Promise(done=>{go=done})
 disturb("/login/oauth/access_token",()=>{arrive();return released})
 const asking=ask(shaky,503)
 await arrived
 assert.deepEqual(await ask(shaky,202),{pending:true,interval:1})
 go(502)
 await asking
 // The service restarted in the middle of a question. Nothing waits for that one for ever.
 await rows("UPDATE login SET busy=1,after=0 WHERE transaction_id=?",shaky.transaction)
 assert.deepEqual(await ask(shaky),{account:"811",revoked:true})
 const spent=flows.pop()
 disturb("/user",()=>500)
 await ask(spent,503)
 await ask(spent,403)
 assert.equal(await flowing(),waiting-1)
 console.log("a sign-in outlasts a GitHub that fails and a second question at the same time passed")

 // The first place gets the latest time, so the order cannot come from insertion.
 const places=[]
 for(let i=0;i<8;i++) {
  places.push(await signIn(803))
  await age(places[i],10*i)
 }
 const listed=()=>Promise.all(places.map(async p=>({id:p.name,...(await rows("SELECT issued,expires FROM sessions WHERE digest=?",p.stored))[0]})))
 const sessions=async who=>(await send(accounts,"/v1/sessions",{},who.auth)).sessions
 const full=await listed()
 assert.deepEqual(await sessions(places[3]),full.map((s,i)=>({...s,current:i===3})))
 await send(accounts,"/v1/sessions",{unexpected:true},places[3].auth,400)
 // Neither the public name nor the stored digest is a credential.
 for(const guess of [places[0].name,places[0].stored]) await send(accounts,"/v1/sessions",{},{"x-formola-session":guess},401)
 const ninth=await identify(803)
 for(const replace of [undefined,secret(),places[0].stored,outsider.name]) assert.deepEqual(await ninth.confirm(replace,202),{sessions:full})
 await ninth.confirm("unnamed",400)
 await send(accounts,"/v1/confirm",ninth.input(places[7].name),{"x-formola-initiator":secret()},403)
 assert.deepEqual(await listed(),full)
 await sessions(outsider)
 const last=places.pop()
 places.unshift(place(await ninth.confirm(last.name)))
 await send(accounts,"/v1/sessions",{},last.auth,401)
 assert.deepEqual((await sessions(places[0])).map(s=>s.id),places.map(p=>p.name))
 await ninth.confirm(places[7].name,403)
 // Two sign-ins name the same place. One takes it and the other has to choose again.
 const rivals=[await identify(803),await identify(803)]
 const [won,asked]=await compete("/v1/confirm",rivals.map(r=>({input:r.input(places[7].name),auth:r.auth})),202)
 places.pop()
 places.unshift(place(won.value))
 assert.deepEqual(new Set(asked.value.sessions.map(s=>s.id)),new Set(places.map(p=>p.name)))
 // An expired place is neither listed nor counted.
 await rows("UPDATE sessions SET expires=? WHERE digest=?",clock(),places.pop().stored)
 assert.equal((await sessions(places[0])).length,7)
 const spare=await rivals.find(r=>r.auth===asked.auth).confirm()
 places.unshift(place(spare))

 const [current,other]=places
 await send(accounts,"/v1/revoke",{session:current.name},current.auth,403)
 for(const input of [{},{session:"x"},{session:other.name,extra:1}]) await send(accounts,"/v1/revoke",input,current.auth,400)
 await send(accounts,"/v1/revoke",{session:other.name},{},403)
 // Ending a place needs no recent sign-in. Unknown and foreign names look the same.
 await age(current,86400)
 for(const session of [other.name,other.name,secret(),places[2].stored,outsider.name]) assert.deepEqual(await send(accounts,"/v1/revoke",{session},current.auth),{revoked:true})
 await send(accounts,"/v1/sessions",{},other.auth,401)
 assert.deepEqual(new Set((await sessions(current)).map(s=>s.id)),new Set(places.filter(p=>p!==other).map(p=>p.name)))
 await sessions(outsider)
 console.log("places listed newest first, replaced at eight without losing the sign-in, and ended by name passed")

 async function packet(space,op,header={},data=Buffer.alloc(0),{expected=200,by=space,slot=space.slot,bearer=space.bearer,ticket}={}) {
  const meta=Buffer.from(JSON.stringify({v:1,handle:space.handle,slot,...header}))
  const size=Buffer.alloc(4);size.writeUInt32BE(meta.length)
  const headers={...by.auth,authorization:"Bearer "+bearer,"content-type":"application/octet-stream",...(ticket?{"x-formola-ticket":ticket}:{})}
  const response=await clients.get(relay).fetch(relay+"/v1/"+op,{method:"POST",body:Buffer.concat([size,meta,data]),headers})
  assert.equal(response.status,expected,op)
  const reply=Buffer.from(await response.arrayBuffer())
  return JSON.parse(response.ok?reply.subarray(4,4+reply.readUInt32BE(0)):reply)
 }
 const registration=(bearer=secret())=>({op:secret(16),slot:secret(16),digest:proof(bearer)})
 async function reserve(who,expected) {
  const bearer=secret(),input=registration(bearer)
  const receipt=await send(accounts,"/v1/reserve",input,who.auth,expected)
  return {receipt,input,bearer,handle:receipt.handle,slot:input.slot,auth:who.auth,gen:1,cut:secret(16)}
 }
 const initialize=async(space,expected)=>(await send(accounts,"/v1/initialize",{handle:space.handle,confirmed:true},space.auth,expected)).ticket
 const activate=(space,ticket,expected)=>packet(space,"activate",{gen:1,cut:space.cut},undefined,{ticket,expected})
 async function publish(space,cut,welcome=[]) {
  const kinds=["manifest","descriptor","archive",...welcome],parts=kinds.map(()=>randomBytes(8))
  const frames=kinds.map((kind,i)=>({id:secret(16),kind,size:8,digest:sha(parts[i])}))
  await packet(space,"stage",{gen:space.gen,cut,index:0,frames},Buffer.concat(parts))
  await packet(space,"publish",{gen:space.gen,cut,total:frames.length})
  if(space.gen>1) await packet(space,"cleanup",{gen:space.gen})
 }
 async function workspace(who) {
  const space=await reserve(who)
  await activate(space,await initialize(space))
  await publish(space,space.cut)
  return space
 }
 // Changing the roster starts a new generation. It stays pending until published.
 async function change(space,roster,refusal) {
  const {head,prev}=await packet(space,"head",{gen:space.gen}),cut=secret(16),commit=randomBytes(16)
  const base={gen:space.gen,head,prev,cut}
  await packet(space,"pause",base)
  const transition={...base,roster,frames:[{id:cut,size:16,digest:sha(commit)}]}
  if(refusal) {
   assert.equal((await packet(space,"transition",transition,commit,{expected:403})).error,refusal)
   // All zeros give the change up, so that everyone can write again.
   await packet(space,"pause",{...base,cut:"0".repeat(32)})
   return
  }
  await packet(space,"transition",transition,commit)
  space.gen++
  return cut
 }
 const invite=async(space,who,expected)=>{
  const ref=secret()
  const input={handle:space.handle,ref,recipient:who.account,owner:space.slot}
  return {ref,...await send(accounts,"/v1/invite",input,{...space.auth,authorization:"Bearer "+space.bearer},expected)}
 }
 const discover=who=>send(accounts,"/v1/discover",{},who.auth)
 const invited=async who=>(await discover(who)).invitations

 const owner=await signIn(804),member=await signIn(805),guest=await signIn(806)
 const space=await workspace(owner)
 const first=await invite(space,member)
 assert.deepEqual(await discover(member),{workspaces:[],invitations:[{handle:space.handle,expires:first.expires}]})
 for(const who of [owner,guest]) assert.deepEqual(await invited(who),[])
 // The owner's next invitation ends this one, whomever it was for.
 const rival=await invite(space,guest)
 const join=async(ref,who,expected)=>{
  const made={slot:secret(16),bearer:secret()}
  return {...made,reply:await send(accounts,"/v1/pair",{ref,slot:made.slot,digest:proof(made.bearer)},who.auth,expected)}
 }
 await join(first.ref,member,403)
 assert.deepEqual([await invited(member),await invited(guest)],[[],[{handle:space.handle,expires:rival.expires}]])
 const chosen=await invite(space,member)
 assert.deepEqual([await invited(member),await invited(guest)],[[{handle:space.handle,expires:chosen.expires}],[]])
 const device=await join(chosen.ref,member)
 assert.equal(device.reply.handle,space.handle)
 assert(device.reply.seconds>290 && device.reply.seconds<=300)
 assert.deepEqual(await discover(member),{workspaces:[],invitations:[]})
 await send(accounts,"/v1/send",{ref:chosen.ref,seq:0,payload:"0102"},owner.auth)
 // The exchange ends on time. Whoever paired before that can still be let in for ten minutes.
 const later=by=>rows("UPDATE invites SET expires=expires-? WHERE handle=?",by,space.handle)
 const invitedAs=()=>rows("SELECT applied FROM invites WHERE handle=?",space.handle)
 await later(301)
 for(const who of [owner,member]) await send(accounts,"/v1/receive",{ref:chosen.ref},who.auth,403)
 await sweep(accounts)
 assert.deepEqual(await invitedAs(),[{applied:1}])
 assert.deepEqual(await rows("SELECT * FROM mailbox WHERE ref=?",proof(chosen.ref)),[])
 const listing=[
  {slot:space.slot,digest:proof(space.bearer),alias:space.receipt.alias},
  {slot:device.slot,digest:proof(device.bearer),alias:chosen.alias},
 ]
 await publish(space,await change(space,listing),["welcome"])
 assert.deepEqual(await discover(member),{workspaces:[{handle:space.handle,alias:chosen.alias,slots:[{slot:device.slot,owner:false}]}],invitations:[]})
 // After that the relay names the reason, so the owner's device can withdraw the change.
 const slow=await invite(space,member),tablet=await join(slow.ref,member)
 await later(901)
 await change(space,[...listing,{slot:tablet.slot,digest:proof(tablet.bearer),alias:chosen.alias}],"invitation")
 await sweep(accounts)
 assert.deepEqual(await invitedAs(),[])
 assert.deepEqual((await discover(member)).workspaces.map(w=>w.handle),[space.handle])
 // The hidden rows below still exist, so the reply has to filter them itself.
 const stored=()=>rows("SELECT applied,expires FROM invites WHERE handle=? AND recipient=?",space.handle,guest.account)
 // Eight workspaces are the most for one account. Waiting makes no room, so the reply is no throttle.
 for(let i=0;i<8;i++) await rows("INSERT INTO links VALUES(?,?,?)",guest.account,`filler-${i}`,secret(16))
 const crowded=await snapshot()
 assert.equal((await invite(space,guest,413)).error,"capacity")
 assert.deepEqual(await snapshot(),crowded)
 await rows("DELETE FROM links WHERE handle LIKE 'filler-%'")
 const late=await invite(space,guest)
 assert.deepEqual(await invited(guest),[{handle:space.handle,expires:late.expires}])
 const passed=clock()
 await rows("UPDATE invites SET expires=? WHERE handle=?",passed,space.handle)
 assert.deepEqual(await invited(guest),[])
 assert.deepEqual(await stored(),[{applied:0,expires:passed}])
 const next=await invite(space,guest)
 const visible=[{handle:space.handle,expires:next.expires}]
 assert.deepEqual(await invited(guest),visible)
 const cut=await change(space,listing)
 assert.deepEqual(await invited(guest),[])
 await publish(space,cut)
 assert.deepEqual(await invited(guest),[])
 assert.deepEqual(await stored(),[{applied:0,expires:next.expires}])
 console.log("invitations reach only their recipient, one at a time, and admit a paired device late but not forever passed")

 const head=(by,expected)=>packet(space,"head",{gen:space.gen},undefined,{by,expected})
 const laptop=await signIn(804)
 await head(laptop)
 await send(accounts,"/v1/revoke",{session:laptop.name},owner.auth)
 // Both say that the sign-in ended. Neither may look like a removed device.
 await send(accounts,"/v1/discover",{},laptop.auth,401)
 await head(laptop,401)
 await head(owner)
 console.log("an ended place loses the directory and the relay while the one that ended it keeps both passed")

 const stuck=await signIn(807)
 const held=async who=>{
  const [spaces,links]=await Promise.all(["SELECT handle FROM spaces WHERE owner=?","SELECT handle FROM links WHERE account=?"].map(q=>rows(q,who.account)))
  assert.deepEqual(new Set(links.map(r=>r.handle)),new Set(spaces.map(r=>r.handle)))
  return new Set(spaces.map(r=>r.handle))
 }
 const holds=async(who,...expected)=>assert.deepEqual(await held(who),new Set(expected.map(s=>s.handle)))
 const older=(space,by)=>rows("UPDATE spaces SET expires=expires-? WHERE handle=?",by,space.handle)
 const deadline=(at,...spaces)=>Promise.all(spaces.map(s=>rows("UPDATE spaces SET deadline=? WHERE handle=?",at,s.handle)))
 const refused=async(who,expected=413)=>{
  const before=await snapshot()
  await reserve(who,expected)
  assert.deepEqual(await snapshot(),before)
 }
 const a=await reserve(stuck),b=await reserve(stuck)
 await older(b,60)
 const c=await reserve(stuck)
 await holds(stuck,a,c)
 await forgotten(b.handle)
 for(const kept of [a,c]) assert.deepEqual(await send(accounts,"/v1/reserve",kept.input,stuck.auth),{...kept.receipt})
 await send(accounts,"/v1/reserve",{...a.input,slot:secret(16)},stuck.auth,409)
 await holds(stuck,a,c)
 // The older one reaches the relay. The other only ever gets a ticket.
 await older(a,60)
 await activate(a,await initialize(a))
 const ticket=await initialize(c)
 await refused(stuck)
 await deadline(clock()-10,a,c)
 await refused(stuck)
 await deadline(clock()-60,a,c)
 // An empty relay object cannot overrule a workspace the directory saw active.
 await rows("UPDATE spaces SET active=1 WHERE handle=?",c.handle)
 await refused(stuck)
 await rows("UPDATE spaces SET active=0 WHERE handle=?",c.handle)
 const d=await reserve(stuck)
 await holds(stuck,a,d)
 await initialize(c,403)
 await activate(c,ticket,403)
 // An unreadable relay object settles nothing.
 const object=await open(1,"Workspace",a.handle)
 const [{value:state}]=await object.exec("SELECT CAST(value AS TEXT) value FROM records WHERE key='state'")
 const store=value=>object.exec("UPDATE records SET value=CAST(? AS BLOB) WHERE key='state'",value)
 await store("{")
 await refused(stuck,503)
 await store(state)
 // A ticket issued while the relay is being asked keeps its reservation.
 for(let i=0;i<4;i++) {
  const [idle]=await rows("SELECT handle FROM spaces WHERE owner=? AND handle!=?",stuck.account,a.handle)
  const outcome=await race(["/v1/reserve",registration(),stuck],["/v1/initialize",{handle:idle.handle,confirmed:true},stuck])
  assert(["200,403","413,200"].includes(outcome.join()))
  assert.equal((await held(stuck)).has(idle.handle),outcome[0]===413)
  await rows("UPDATE spaces SET deadline=? WHERE owner=?",clock()-60,stuck.account)
 }
 // Identical requests at the limit give up one reservation between them.
 const again=registration()
 const [e,same]=await Promise.all([1,2].map(()=>send(accounts,"/v1/reserve",again,stuck.auth)))
 assert.deepEqual(e,same)
 await holds(stuck,a,e)
 // A full pilot still lets an account exchange its own reservation. Beyond the ceiling nothing changes.
 const fill=async n=>{for(let i=0;i<n;i++) await rows("INSERT INTO spaces(handle,owner,op,slot,digest,expires,active) VALUES(?,'filler',?,'','',?,1)",secret(),secret(16),clock()+1800)}
 await fill(19-await count())
 const f=await reserve(stuck)
 await holds(stuck,a,f)
 assert.equal(await count(),19)
 await refused(guest)
 await fill(1)
 await refused(stuck)
 await rows("DELETE FROM spaces WHERE owner='filler'")
 // A session that ends while the relay is being asked cannot reserve any more. Any order
 // is fine. The trigger turns a reservation written without a session into a 503.
 await rows("CREATE TRIGGER signed_out BEFORE INSERT ON spaces WHEN NOT EXISTS(SELECT 1 FROM sessions WHERE account=NEW.owner) BEGIN SELECT RAISE(ABORT,'signed out'); END")
 for(let i=0;i<3;i++) {
  const leaver=await signIn(808)
  if(!i) for(let n=0;n<2;n++) await reserve(leaver)
  const requests=Array.from({length:6},()=>["/v1/reserve",registration(),leaver])
  const statuses=await race(...requests,["/v1/signout",{},leaver])
  assert(statuses.every(status=>[200,401,413].includes(status)))
 }
 await rows("DROP TRIGGER signed_out")
 assert.deepEqual(await close(await signIn(808)),{closed:true})
 console.log("interrupted reservations exchanged oldest first, never with a live ticket or relay state passed")

 // Signing up again gets around neither a block, nor an open report, nor today's allowance.
 let author=await signIn(810)
 const {account:number}=author,forever=Number.MAX_SAFE_INTEGER
 const record=async()=>(await rows("SELECT closed FROM users WHERE account=?",number))[0]?.closed
 const over=()=>rows("UPDATE users SET closed=1 WHERE account=?",number)
 const tomorrow=(Math.floor(clock()/86400)+1)*86400
 const reasons=[
  ["INSERT INTO spend VALUES(?,?,3)",tomorrow/86400-1,tomorrow],
  ["INSERT INTO reports(account,at,link,reason) VALUES(?,?,'gone','abuse')",tomorrow,tomorrow+30*86400],
  ["INSERT INTO blocked SELECT ? WHERE ? IS NULL",null,forever],
 ]
 for(const [reason,at,until] of reasons) {
  await publications.exec(reason,number,at)
  assert.deepEqual(await close(author),{closed:true})
  assert.equal(await record(),until)
  // A write whose permit was used before can still arrive. It finds the account closing.
  const [fence]=await publications.exec("SELECT until FROM retiring WHERE subject=?",number)
  assert(fence.until>clock()+50)
  await send(accounts,"/v1/discover",{},author.auth,401)
  author=await signIn(810)
  assert.deepEqual([author.account,await record()],[number,0])
  assert.deepEqual(await discover(author),{workspaces:[],invitations:[]})
 }
 assert.deepEqual(await close(author),{closed:true})
 // Nothing is dropped before the publisher was asked once more.
 await over()
 await sweep(accounts)
 assert.equal(await record(),forever)
 for(const table of ["blocked","spend","reports"]) await publications.exec(`DELETE FROM ${table} WHERE ${table==="spend"?"owner":"account"}=?`,number)
 await over()
 await sweep(accounts)
 await forgotten(number)
 console.log("a closed account opens as it was while a block, a report or today's allowance holds it passed")

 // Relay state alone keeps both of these, before the directory has seen them active.
 const second=await workspace(owner)
 await rows("UPDATE spaces SET active=0,ticket=?,deadline=?,expires=? WHERE owner=?",secret(),clock()-600,clock()-600,owner.account)
 await refused(owner)
 await send(accounts,"/v1/release",{handle:second.handle},owner.auth,403)
 await discover(owner)
 await refused(owner)
 await blocked(owner,{owned:2})
 const unused=await reserve(guest)
 await send(accounts,"/v1/release",{handle:unused.handle},guest.auth,403)
 await older(unused,1860)
 assert.deepEqual(await send(accounts,"/v1/release",{handle:unused.handle},guest.auth),{released:true})
 await forgotten(unused.handle)

 // A member closes with a device in one roster, another one invited beside it
 // and an exchange under way in a second workspace.
 const added=await invite(space,member),joining=await invite(second,member)
 await send(accounts,"/v1/pair",{ref:joining.ref,slot:secret(16),digest:proof(secret())},member.auth)
 await send(accounts,"/v1/send",{ref:joining.ref,seq:0,payload:"0304"},owner.auth)
 assert.equal((await rows("SELECT * FROM mailbox WHERE ref=?",proof(joining.ref))).length,1)
 const both=await discover(member)
 assert.deepEqual(both.workspaces.map(w=>w.handle),[space.handle])
 assert.deepEqual(both.invitations,[{handle:space.handle,expires:added.expires}])
 const phone=await signIn(805)
 await age(member,300)
 await blocked(member,{fresh:false})
 await age(member,-300)
 const link=secret()
 await publications.exec("INSERT INTO pages(ref,link,handle,account,edition,payload) VALUES(?,?,?,?,1,'{}')",secret(),link,space.handle,member.account)
 await blocked(member,{copies:true})
 await publications.exec("DELETE FROM pages WHERE link=?",link)
 const seat={by:member,slot:device.slot,bearer:device.bearer}
 await packet(space,"head",{gen:space.gen},undefined,seat)
 const others=async()=>[await rows("SELECT * FROM spaces ORDER BY handle"),await rows("SELECT * FROM links WHERE account!=? ORDER BY handle,account",member.account)]
 const untouched=await others()
 assert.deepEqual(await close(member),{closed:true})
 assert.deepEqual(await others(),untouched)
 await forgotten(member.account,first.alias,joining.alias,proof(added.ref),proof(joining.ref))
 // The hourly sign-in allowance belongs to the GitHub number, so closing cannot reset it.
 assert.equal((await rows("SELECT * FROM login_rate WHERE github='805'")).length,1)
 for(const who of [member,phone]) await send(accounts,"/v1/discover",{},who.auth,401)
 await packet(space,"head",{gen:space.gen},undefined,{...seat,expected:401})
 // The owner's roster keeps the departed alias until the owner changes it.
 const roster=async()=>JSON.parse((await (await open(1,"Workspace",space.handle)).exec("SELECT CAST(value AS TEXT) value FROM records WHERE key='state'"))[0].value).roster.map(d=>d.alias)
 await sweep(accounts)
 assert.deepEqual(await roster(),listing.map(d=>d.alias))
 assert.deepEqual((await discover(owner)).workspaces.map(w=>w.handle).sort(),[space.handle,second.handle].sort())
 await head(owner)
 const returned=await signIn(805)
 assert.notEqual(returned.account,member.account)
 assert.deepEqual(await discover(returned),{workspaces:[],invitations:[]})
 await packet(space,"head",{gen:space.gen},undefined,{...seat,by:returned,expected:403})
 await invite(second,returned)
 await publish(space,await change(space,listing.slice(0,1)))
 assert.deepEqual(await roster(),[listing[0].alias])
 await head(owner)
 assert.deepEqual(await close(returned),{closed:true})
 console.log("closing a member's account leaves other people's workspaces working passed")

 // A blocked request releases nothing. Closing takes along what nothing can activate.
 await blocked(stuck,{owned:1})
 await object.exec("DELETE FROM records")
 assert.deepEqual(await close(stuck),{closed:true})
 await forgotten(stuck.account,a.handle,f.handle)
 // Turning a workspace off for good resolves it at once. Its place in the pilot and
 // the closed owner's GitHub number stay taken until the sweep has drained it.
 await packet(space,"retire",{gen:space.gen})
 await blocked(owner,{owned:1})
 await packet(second,"retire",{gen:second.gen})
 assert.deepEqual(await close(owner),{closed:true})
 await send(accounts,"/v1/discover",{},owner.auth,401)
 assert.equal(await count(),begun.length+2)
 const early=await identify(804)
 const retired=await Promise.all([space,second].map(s=>open(1,"Workspace",s.handle)))
 const erasing=()=>Promise.all(retired.map(async o=>(await o.exec("SELECT 1 FROM sqlite_master WHERE name='drain'")).length))
 // An unreadable workspace fails the sweep, so that it runs again, and holds up no other.
 const damaged=await open(1,"Workspace",begun[0].handle)
 const [{value:intact}]=await damaged.exec("SELECT CAST(value AS TEXT) value FROM records WHERE key='state'")
 const write=value=>damaged.exec("UPDATE records SET value=CAST(? AS BLOB) WHERE key='state'",value)
 await write("{")
 await early.confirm(undefined,409)
 await sweep(accounts,false)
 await write(intact)
 // The relay starts erasing only what the directory has already noted as closing.
 assert.deepEqual((await rows("SELECT handle FROM closing")).map(r=>r.handle).sort(),[space.handle,second.handle].sort())
 assert.deepEqual(await erasing(),[0,0])
 await sweep(accounts)
 assert.deepEqual(await erasing(),[1,1])
 await early.confirm(undefined,409)
 for(const object of retired) await object.exec("UPDATE drain SET started=started-86400")
 await sweep(accounts)
 await forgotten(owner.account,space.handle,second.handle)
 const anew=place(await early.confirm())
 assert.notEqual(anew.account,owner.account)
 for(const who of [anew,guest]) assert.deepEqual(await close(who),{closed:true})
 assert.deepEqual(await rows("SELECT * FROM spaces ORDER BY handle"),begun)
 as(123)
 console.log("closing waits for workspaces in use, leaves retired ones to the sweep and releases unused reservations passed")
}
