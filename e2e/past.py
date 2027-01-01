"""The whole history: search, pages, one run in detail, comparison, run again from a step, costs by model, budgets."""
import os
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Correctif',[('preparer','shell','echo prepare >> fait; echo panier $VERSION'),('corriger','ai-task','corriger {output.preparer}'),('tour','loop','un\\ndeux',{'children':['essai']}),('essai','shell','sleep .2; echo $LOOP_ITEM'),('verifier','shell','sleep .3; rm -f vieux.txt; echo verifie >> fait; test -f bon && echo tout va bien')],[('preparer','corriger'),('corriger','tour'),('tour','verifier')],6)
d=json.loads(pf('Correctif').read_text()); d['variables']={'VERSION':'1'}; pf('Correctif').write_text(json.dumps(d))
(A/'src').mkdir(); (A/'src/panier.ts').write_text('a'); (A/'vieux.txt').write_text('x')
(A/'.gitignore').write_text('fait\\n')
fake=root/'claude'; fake.write_text('''#!/usr/bin/bash
p="$(cat)"; echo "corriger" >> fait; echo "// corrige $RANDOM$RANDOM" >> src/panier.ts; echo "$p" > src/neuf.ts
echo '{"type":"system","subtype":"init","model":"claude-opus-5-6"}'
echo '{"type":"assistant","message":{"id":"m","usage":{"input_tokens":10},"content":[{"type":"tool_use","id":"t","name":"Edit","input":{"file_path":"'"$PWD"'/src/panier.ts"}}]}}'
echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t"}]}}'; sleep .5
echo '{"type":"result","is_error":false,"result":"corrige","total_cost_usd":1.5,"session_id":"s","modelUsage":{"claude-opus-5-6":{"inputTokens":18000,"outputTokens":900,"costUSD":1.2},"claude-haiku-5-5":{"inputTokens":4000,"outputTokens":100,"costUSD":0.3}}}'
'''); fake.chmod(0o755)
seed(A)
""",1)
exec(src,globals())
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/past-'),globals())
db=lambda q: sqlite3.connect(data/'agentflow.db').execute(q).fetchall()
count=lambda: js('return document.querySelectorAll("main [data-run]").length')
def setv(sel,v): js("""const e=document.querySelector(arguments[0]); e.focus(); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,arguments[1]); e.dispatchEvent(new Event('input',{bubbles:true}));""",sel,v)
def blur(): js('document.activeElement.blur()')
def choose(l,v): js('press(document.querySelector(`button[role=combobox][aria-label="${arguments[0]}"]`))',l); time.sleep(.25); click(v); time.sleep(.4)
def details(i): js('press([...document.querySelectorAll("main [data-run] button")].filter(b=>b.innerText==="Details")[arguments[0]])',i); wait(lambda:'Timeline' in aside(),'details')
def inside(sel,l): wait(lambda: js('const b=[...document.querySelectorAll(arguments[0]+" button")].find(b=>b.innerText.trim()===arguments[1]); if(!b) return false; press(b); return true',sel,l),f'{l} in {sel}')
try:
    time.sleep(.8); start(); openp('Correctif'); run(); status('FAILED'); time.sleep(.8)
    go('History'); wait(lambda: count()==1,'one run'); details(0); wait(lambda:'src/panier.ts' in aside(),'files'); a=aside(); snap('run')
    check(all(w in a for w in ('at “verifier”','$1.50','23.0k tokens','essai (turn 1)','essai (turn 2)')),'a run in detail: where it stopped, its cost, its turns')
    bars=js('return [...document.querySelectorAll("aside [data-step]")].map(e=>{const b=e.querySelector("span.absolute").getBoundingClientRect(),t=e.querySelector("span.relative").getBoundingClientRect(); return [e.dataset.step,(b.left-t.left)/t.width,(b.right-t.left)/t.width]})')
    order=[b[0] for b in bars]; print('     ',bars); check(order==['preparer','corriger','tour','tour[0]/essai','tour[1]/essai','verifier'],'steps are in the order in which they started'); check(all(-.01<=x<=y<=1.01 for _,x,y in bars) and bars[1][2]<=bars[2][1]+.01 and bars[5][2]>.9,'and placed in time')
    files=js('return [...document.querySelectorAll("aside section:nth-of-type(3) li")].map(e=>e.innerText.replace(/\\n+/g," "))'); print('     ',files)
    check(files==['Changed src/panier.ts corriger','Created src/neuf.ts','Deleted vieux.txt'],'files that changed, and the agent that said so; not those git ignores')
    js('document.querySelector("aside [data-step=corriger] button").click()'); time.sleep(.3); check('Run again from here' in aside() and 'corrige' in aside(),'a step opens on its result'); snap('step')

    (A/'bon').write_text(''); js('document.querySelector("aside [data-step=corriger] button").click()'); js('document.querySelector("aside [data-step=verifier] button").click()'); time.sleep(.3); inside('aside','Run again from here')
    wait(lambda:'their results of' in text(),'run window'); snap('again'); check('The steps from “verifier” on will run.' in text(),'the window says what will run, and with which results')
    js('[...document.querySelectorAll("button[type=submit]")].find(b=>b.innerText.startsWith("Run")).click()'); status('SUCCESS'); check(rd('fait').split()==['prepare','corriger','verifie','verifie'],'only that step ran again')
    time.sleep(1); check(json.loads(db("select how_json from runs order by started_at desc limit 1")[0][0])['after']==db("select id from runs order by started_at limit 1")[0][0],'with the results of the run that was read')

    d=json.loads(pf('Correctif').read_text()); d['nodes'][0]['instructions']='echo prepare >> fait; echo nouveau panier'; pf('Correctif').write_text(json.dumps(d)); time.sleep(1.5)
    run(); wait(lambda: len(db("select 1 from runs where status='success'"))==2,'third run'); time.sleep(1); go('History'); wait(lambda: count()==3,'three runs'); details(0); inside('aside','Compare')
    wait(lambda:'Changes of the pipeline' in text(),'comparison'); js('press(document.querySelector(`button[role=combobox][aria-label="Other run"]`))'); time.sleep(.3); js('press([...document.querySelectorAll("[role=option]")].pop())'); time.sleep(.8)
    pairs=js('return Object.fromEntries([...document.querySelectorAll("[data-pair]")].map(e=>[e.dataset.pair,e.innerText.replace(/\\n+/g," ")]))'); print('     ',pairs); js('document.querySelector("[data-pair=preparer] button").click()'); time.sleep(.3); snap('compare')
    check('different' in pairs['preparer'] and 'same result' in pairs['corriger'] and 'different' in pairs['verifier'],'two runs are compared step by step'); check('Node "preparer": instructions updated' in text() and 'nouveau panier' in text(),'with what changed in the pipeline and in the results')
    js('press(document.querySelector("[role=dialog] button[aria-label=Close]"))'); time.sleep(.3)

    c=sqlite3.connect(data/'agentflow.db'); pid=c.execute('select id from projects').fetchone()[0]
    for i in range(130): c.execute("insert into runs (id,pipeline_name,started_at,finished_at,status,project_id,how_json) values (?,?,?,?,?,?,?)",(f'vieux-{i}','Déploiement' if i==129 else 'Ancien',f'2026-05-01T10:{i//60:02}:{i%60:02}+00:00','2026-05-01T11:00:00+00:00','failed' if i%2 else 'success',pid,'{"by":"schedule"}' if i<3 else None))
    c.commit(); c.close(); go('Studio'); go('History'); wait(lambda: count()==50,'a page'); check('50 of 133 runs' in text(),'the history is read page by page')
    click('Show more'); wait(lambda: count()==100,'two pages'); click('Show more'); wait(lambda: count()==133,'all'); check('Show more' not in text() and len(set(js('return [...document.querySelectorAll("main [data-run]")].map(e=>e.dataset.run)')))==133,'to its end, without doubles')
    setv('[aria-label="Search runs"]','DEPLOI'); wait(lambda: count()==1,'search'); check('Déploiement' in text(),'an old run is found by its name, without its accent'); snap('search'); setv('[aria-label="Search runs"]',''); wait(lambda: count()==50,'back')
    choose('Cause','Scheduled'); wait(lambda: count()==3,'scheduled'); check('3 of 3 runs' in text(),'or by what started it'); choose('Cause','Any cause'); choose('Period','Last 7 days'); wait(lambda: count()==3,'period'); choose('Result','Failed'); wait(lambda: count()==1,'failed'); check(True,'by date and result'); snap('filters')

    go('Settings'); wait(lambda:'Budget per Month' in text(),'settings'); limit=lambda: js('return [...document.querySelectorAll("input[placeholder=\'No limit\']")].at(-1).id'); setv(f'[id="{limit()}"]','100'); blur(); time.sleep(.3); go('Projects'); js('const b=[...document.querySelectorAll("[role=tab]")].find(b=>b.innerText.trim()==="Secrets and rules"); b.dispatchEvent(new MouseEvent("mousedown",{bubbles:true,button:0})); b.click()'); wait(lambda:'Budget per Month' in text(),'page of the project'); setv(f'[id="{limit()}"]','3,5'); blur(); wait(lambda:'Budget nearly used up: $3.00 of $3.50 spent this month in A' in text(),'warning'); check(True,'a budget nearly used up is told'); snap('settings')
    check(json.loads((data/'settings.json').read_text())['month_budget_usd']==100 and db('select month_budget_usd from projects')==[(3.5,)],'both are saved'); setv(f'[id="{limit()}"]','-2'); blur(); time.sleep(.4); check('above zero' in text() and db('select month_budget_usd from projects')==[(3.5,)],'an impossible one is refused')
    openp('Correctif'); key('r'); wait(lambda:'Cost Estimate' in text(),'window'); time.sleep(.4); check('Budget nearly used up' in js('return document.querySelector("[role=dialog]").innerText'),'and recalled before a run'); js('[...document.querySelectorAll("button[type=submit]")].find(b=>b.innerText.startsWith("Run")).click()'); wait(lambda:'Budget used up: $4.50 of $3.50' in text(),'over',12); check(True,'then when nothing is left')
    go('Monitor'); wait(lambda:'See usage' in text(),'monitor'); snap('monitor'); click('See usage'); wait(lambda:'Models' in text(),'usage'); time.sleep(.5); u=js('return document.querySelector("main").innerText'); snap('usage')
    check('Opus 5.6' in u and '$3.60' in u and 'Haiku 5.5' in u and '$0.90' in u,'costs by model'); check(js('return [...document.querySelectorAll("[data-budget]")].map(e=>e.dataset.budget).join()')=='fine,over','budgets are in the usage'); choose('Project','All projects'); wait(lambda:'Projects' in js('return document.querySelector("main").innerText'),'projects'); snap('usage-all')
    js('press([...document.querySelectorAll("main button")].find(b=>b.innerText==="corriger"))'); wait(lambda:'Timeline' in aside(),'from a cost'); check(True,'a cost leads to its run')
    js('location.reload()'); time.sleep(2.5); check('Budget used up' not in text(),'the same warning is not repeated')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
