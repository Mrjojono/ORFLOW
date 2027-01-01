"""README screenshots: a fictional project, a fake Claude, the real app."""
import os,pathlib
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("A=root/'A'","A=root/'demo-shop'").replace("drv=subprocess","setup()\ndrv=subprocess",1)
def setup():
    for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
    fake=root/'claude'; fake.write_text('''#!/usr/bin/bash
p="$(cat)"; p="${p%%$'\\n'*}"
if [ -e slow ]; then
echo '{"type":"system","subtype":"init","model":"claude-opus-5-6"}'; I=0
use() { I=$((I+1)); echo '{"type":"assistant","message":{"id":"m'$I'","usage":{"input_tokens":1800,"cache_read_input_tokens":'$((I*5200))'},"content":[{"type":"text","text":"'"$4"'"},{"type":"tool_use","id":"t'$I'","name":"'$1'","input":{"'$2'":"'"$3"'"}}]}}'; }
end() { echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t'$I'","is_error":'${1:-false}'}]}}'; }
use Read file_path "$PWD/src/cart/total.ts" "I start with how the total is computed."; sleep .3; end
use Grep pattern "applyDiscount" "Is there already something about discounts?"; sleep .2; end
use Edit file_path "$PWD/src/cart/total.ts" "I add the discount before taxes."; sleep .4; end
use Bash command "npm test -- cart" "I check the cart tests."; sleep .6; end true
use Edit file_path "$PWD/src/cart/discount.ts" "An expired code must be refused."; while [ -e slow ]; do sleep .1; done; end
else sleep 1.2; fi
case "$p" in *"Summarize"*) t="The cart was emptied before the payment was confirmed. It is now kept until the order exists. One test added: a refused payment keeps the cart." c=0.0231;; *"Plan how"*) t="Plan: 3 files to change, 2 tests to add." c=0.0412;; *) t="Added the discount code field, its validation and 2 tests." c=0.1876;; esac
echo '{"type":"assistant","message":{"content":[{"type":"text","text":"'"$t"'"}]}}'
echo '{"type":"result","subtype":"success","is_error":false,"result":"'"$t"'","total_cost_usd":'$c',"session_id":"demo","modelUsage":{"claude-opus-5-6":{"inputTokens":21000,"outputTokens":1300,"costUSD":'$c'}}}'
'''); fake.chmod(0o755)
    data.mkdir(parents=True,exist_ok=True); (data/'settings.json').write_text(json.dumps({"claude_cli_path":str(fake),"theme":"dark","notifications_enabled":False}))
    for n,d in (('planner','Turns a request into a short, checkable plan'),('test-writer','Writes focused tests for the code that changed')):
        (A/'.claude/agents'/f'{n}.md').write_text(f'---\nname: {n}\ndescription: {d}\n---\n\nYou are the {n} of this project.\n')
    def n(i,name,t,c,x,y,**k): return {"id":i,"name":name,"type":t,"instructions":c,"position":{"x":x,"y":y},**k}
    W=330
    nodes=[n('plan','Plan the change','ai-task','Plan how to add discount codes to the cart.',0,120,agent='planner'),
     n('code','Write the code','ai-task','Implement this plan: {output.plan}',W,120,retry={"max":2,"delay":5}),
     n('checks','Checks','parallel','',2*W,120,children=['tests','lint']),
     n('tests','Unit tests','shell','echo "42 tests passed"; sleep 1',3*W,20),
     n('lint','Lint','shell','echo "No problem found"',3*W,240),
     n('review','Review before commit','approval-gate','',2*W,360),
     n('commit','Commit','git','echo "[main 4f2a9c1] Add discount codes"',3*W,460),
     n('clean','Undo the changes','shell','echo restored',W,360)]
    e=lambda a,b,c=None: {"id":f"{a}-{b}","from":a,"to":b,**({"condition":c} if c else {})}
    pf('Feature to commit').parent.mkdir(parents=True,exist_ok=True)
    pf('Feature to commit').write_text(json.dumps({"name":"Feature to commit","format":2,"max_cost_usd":2,"nodes":nodes,"edges":[e('plan','code'),e('code','checks'),e('checks','review','success'),e('checks','clean','failure'),e('review','commit')]}))
src=src.replace("setup()\n","""setup()
(A/'.claude/pipelines/Fix a bug.pipeline.json').write_text(json.dumps({"name":"Fix a bug","format":6,"variables":{"task":""},"nodes":[{"id":i,"name":n,"type":t,"instructions":c,"position":{"x":330*k,"y":0}} for k,(i,n,t,c) in enumerate([('fix','Find and fix','ai-task','Fix this: $task'),('tests','Unit tests','shell','echo "43 tests passed"'),('sum','Summary','ai-task','Summarize the fix for the reviewer')])],"edges":[{"id":"1","from":"fix","to":"tests"},{"id":"2","from":"tests","to":"sum"}]}))
B=root/'mobile-app'; (B/'.claude/pipelines').mkdir(parents=True); (B/'.claude/agents').mkdir()
(B/'.claude/pipelines/Nightly checks.pipeline.json').write_text(json.dumps({"name":"Nightly checks","format":2,"nodes":[{"id":"i","name":"Install","type":"shell","instructions":"true","position":{"x":0,"y":0}},{"id":"e","name":"End-to-end tests","type":"shell","instructions":"sleep 60","position":{"x":330,"y":0}}],"edges":[{"id":"x","from":"i","to":"e"}]}))
(A/'docs').mkdir(exist_ok=True); (A/'docs/cart.md').write_text('# Cart'); (A/'docs/api.md').write_text('# API')
(A/'.claude/agentflow.json').write_text(json.dumps({"instructions":"An online shop, in TypeScript.\\nEvery price is in cents. Add a test for each change.\\nNever change the files of the payment folder.","documents":[{"path":"docs/cart.md","about":"How the cart and the discounts work"},{"path":"docs/api.md","about":"Addresses used by the mobile app"}],"model":"claude-opus-5-6"}))
seed(A,B); (data/'recent_projects.json').write_text(json.dumps({"projects":[{"path":str(B),"name":"mobile-app","last_opened":1},{"path":str(A),"name":"demo-shop","last_opened":1}]}))
""",1)
src=src.replace('stderr=subprocess.DEVNULL','stderr=open(E2E+"app.err","w")'); exec(src,globals())
OUT=pathlib.Path(os.path.expanduser('@SUITE@/images')); OUT.mkdir(parents=True,exist_ok=True)
def snap(n): (OUT/f'{n}.png').write_bytes(base64.b64decode(call('GET',S+'/screenshot')))
fit=lambda: (js('document.querySelector(".react-flow__controls-fitview")?.click()'),time.sleep(.7))
try:
    time.sleep(.8); start(); time.sleep(.3)
    js('const s=document.createElement("style"); s.textContent="*,*::before,*::after{animation:none!important;transition:none!important}"; document.head.append(s)')
    openp('Feature to commit'); click('Advanced'); time.sleep(.5); fit(); snap('canvas')
    def project(n):
        js('press(document.querySelector(`button[aria-label^="Project:"]`))'); time.sleep(.3); click('/'+n,False); wait(lambda: n in js('return document.querySelector(`button[aria-label^="Project:"]`)?.innerText ?? ""'),n); time.sleep(.5)
    project('mobile-app'); openp('Nightly checks'); run(); time.sleep(.6); project('demo-shop'); openp('Feature to commit'); time.sleep(.5); fit()
    run(); wait(lambda:'Approval required for' in text(),'approval',20); time.sleep(.8); fit(); snap('approval')
    go('Monitor'); time.sleep(.6); snap('monitor'); go('Studio'); click('Approve'); status('SUCCESS'); time.sleep(1)
    (A/'slow').write_text(''); run(); go('Monitor'); wait(lambda: js('const b=document.querySelector(`button[aria-label="Details of Plan the change"]`); if(!b) return false; b.click(); return true'),'agent'); wait(lambda:'discount.ts' in text(),'at work'); time.sleep(3); snap('agent'); (A/'slow').unlink()
    go('Studio'); wait(lambda:'Approval required for' in text(),'approval again',20); click('Approve'); status('SUCCESS'); time.sleep(.6)
    go('History'); click('Usage'); t0=time.time(); wait(lambda:'Loading usage' not in text(),'usage loaded',12); print('usage after',round(time.time()-t0,2)); time.sleep(.4); snap('usage')
    click('Runs'); time.sleep(.5); click('Details',last=False); wait(lambda:'Timeline' in text(),'run'); time.sleep(.8); snap('history')
    tab=lambda l: (js('const b=[...document.querySelectorAll("[role=tab]")].find(b=>b.innerText.trim().startsWith(arguments[0])); b.dispatchEvent(new MouseEvent("mousedown",{bubbles:true,button:0})); b.click()',l),time.sleep(.6))
    def api(c,**k): call('POST',S+'/execute/sync',{"script":'window.__TAURI_INTERNALS__.invoke(arguments[0],arguments[1])',"args":[c,{'projectPath':str(A),**k}]}); time.sleep(.2)
    for who,said in (('Lea, by mail','My cart is empty after a refused payment\nI had to add everything again, twice.'),('Support, ticket 212','Cart lost when the bank refuses the card'),('Noah, store review','Please let me pay with a gift card')): api('add_feedback',text=said,source=who)
    for t in ('Send the invoice by mail','Show the delivery date in the cart','Translate the payment page'): api('add_task',title=t,details='')
    api('add_task',title='Refuse an expired discount code',details=''); api('add_task',title='Load the product photos faster',details='')
    project('mobile-app'); project('demo-shop')
    go('Projects'); tab('Feedback'); wait(lambda:'gift card' in text(),'feedback')
    js('[...document.querySelectorAll("[data-feedback]")].find(d=>d.innerText.includes("Lea")).querySelectorAll("button").forEach(b=>b.innerText.trim()==="Make a task"&&b.click())'); wait(lambda:'Asked by users' in text(),'task'); tab('Feedback'); click('Add to a task'); click('My cart is empty after a refused payment'); time.sleep(.4); snap('feedback'); tab('Tasks')
    move=lambda t,s: (js('[...document.querySelectorAll("[data-task]")].find(c=>c.innerText.startsWith(arguments[0])).focus()',t),[(call('POST',S+'/element/'+list(call('GET',S+'/element/active').values())[0]+'/value',{"text":"\ue00a\ue014"}),time.sleep(.3)) for _ in range(s)])
    move('Refuse an expired',3); move('Load the product',1)
    js('press([...document.querySelectorAll("[data-task]")].find(c=>c.innerText.startsWith("My cart")))'); time.sleep(.3); click('Run a pipeline'); click('Fix a bug'); wait(lambda: js('const b=document.querySelector("[role=dialog] button[type=submit]"); if(!b) return false; b.click(); return true'),'run'); wait(lambda:'Mark as done' in text() and 'emptied before' in text(),'result',25)
    time.sleep(7); snap('tasks'); tab('Overview'); time.sleep(.6); snap('project'); tab('Instructions and documents'); snap('project-context'); tab('Secrets and rules'); snap('project-access'); openp('Feature to commit')
    click('Agents',False); time.sleep(.6)
    el=call('POST',S+'/execute/sync',{"script":'return [...document.querySelectorAll(".react-flow__node")].find(n=>n.textContent.includes("Write the code"))',"args":[]})
    call('POST',S+f'/element/{list(el.values())[0]}/click',{}); time.sleep(.8); snap('step')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
