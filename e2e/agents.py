"""Three agents at once: followed, one stopped, one started over, then read again from the history."""
import os
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Revue',[('relire','ai-task','relire le panier et dire ce qui ne va pas',{'agent':'relecteur'}),('tester','ai-task','tester le panier'),('apres-relire','shell','echo apres-relire >> fait'),('apres-tester','shell','echo apres-tester >> fait')],[('relire','apres-relire'),('tester','apres-tester')],6)
mk('Doc',[('rediger','ai-task','rediger la page du panier'),('accord','approval-gate','')],[('rediger','accord')],6)
(A/'.claude/agents/relecteur.md').write_text('---\\nname: relecteur\\ndescription: Cherche les erreurs avant les autres\\n---\\n\\nTu relis.\\n')
fake=root/'claude'; fake.write_text('''#!/usr/bin/bash
p="$(cat)"; n="${p%% *}"; echo "$n" >> lances; I=0
say() { echo "$1"; }
tool() { I=$((I+1)); say '{"type":"assistant","parent_tool_use_id":'"${4:-null}"',"message":{"id":"m'$I'","usage":{"input_tokens":4000,"cache_read_input_tokens":'$((I*1000))'},"content":[{"type":"text","text":"'"$3"'"},{"type":"tool_use","id":"t'$I'","name":"'$1'","input":{"file_path":"'"$2"'"}}]}}'; }
done_() { say '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t'$I'","is_error":'${1:-false}'}]}}'; }
say '{"type":"system","subtype":"init","model":"claude-opus-5-6"}'
tool Read "$PWD/src/panier.ts" "Je regarde le panier de $n."; sleep .3; done_
tool Grep "remise" "Je cherche les remises."; sleep .2; done_ true
tool Edit "$PWD/src/$n.ts" "Je corrige."; while [ ! -e "$n.go" ]; do sleep .05; done; done_
say '{"type":"result","is_error":false,"result":"fini: '$n'","total_cost_usd":0.12,"session_id":"s","modelUsage":{"claude-opus-5-6":{"inputTokens":18000,"outputTokens":900}}}'
'''); fake.chmod(0o755)
seed(A)
""",1)
exec(src,globals())
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/agents-'),globals())
db=lambda q: sqlite3.connect(data/'agentflow.db').execute(q).fetchall()
line=lambda n: js('return document.querySelector(`[data-agent="${arguments[0]}"]`)?.innerText.replace(/\\n+/g," | ") ?? ""',n)
def press(l): wait(lambda: js('const b=document.querySelector(`button[aria-label="${arguments[0]}"]`); if(!b) return false; press(b); return true',l),f'button {l}')
lances=lambda n: rd('lances').split().count(n)
title=lambda: js('return document.querySelector("aside h2")?.innerText')
try:
    time.sleep(.8); start(); openp('Revue'); run(); wait(lambda: lances('tester')==1,'first run'); openp('Doc'); run(); wait(lambda: lances('rediger')==1,'second run')
    go('Monitor'); wait(lambda: all('Edit src/%s.ts'%n in line(n) for n in ('relire','tester','rediger')),'three agents'); check('3 agents at work' in text(),'three agents of two pipelines are followed at once'); print('     ',line('relire'))
    check('relecteur' in line('relire') and '18.0k tokens' in line('relire'),'who it is, what it does and what it has read so far'); snap('list')

    press('Details of relire'); wait(lambda: title()=='relire','details'); a=aside(); snap('details')
    check(all(w in a for w in ('Cherche les erreurs avant les autres','Opus 5.6','relire le panier et dire','src/panier.ts','Je corrige.','Known at the end','Read so far')),'its role, model, task, tools and log')
    check(js('return [...document.querySelectorAll("aside li svg[aria-label]")].map(e=>e.getAttribute("aria-label")).join()')=='In progress,Failed,Done','tools in progress, failed and done are told apart, the last one first')

    press('Stop relire'); wait(lambda:'Stopped' in line('relire'),'stopped'); time.sleep(.6)
    check('Edit src/tester.ts' in line('tester') and 'Edit src/rediger.ts' in line('rediger') and '2 agents at work' in text(),'one is stopped, the two others go on'); check('Stopped by you' in aside(),'the log says who stopped it'); snap('stopped')
    press('Details of tester'); click('Start over'); wait(lambda: lances('tester')==2,'again'); wait(lambda:'Edit src/tester.ts' in line('tester') and 'Started over' in aside(),'at work again'); check(lances('rediger')==1 and lances('relire')==1,'another starts over, alone'); wait(lambda:'36.0k tokens' in line('tester'),'both attempts'); check('36.0k tokens' in line('tester'),'what both attempts read is counted: '+line('tester'))
    (A/'tester.go').write_text(''); (A/'rediger.go').write_text(''); wait(lambda:'Waiting for your answer' in text(),'question'); wait(lambda: rd('fait'),'after'); time.sleep(.5)
    check(rd('fait')=='apres-tester\n','what needs the stopped agent does not run'); check('36.9k tokens' in aside() and '$0.12' in aside() and 'fini: tester' in aside(),'at the end: tokens, cost and result'); snap('question')
    check('asked at' in text(),'the question says when it was asked'); click('Show',last=False); wait(lambda:'Approval required for' in text() and js('return document.querySelector("main") === null'),'studio'); check(True,'a question leads to its run'); click('Approve'); status('SUCCESS')
    check(js('return [...document.querySelectorAll("[data-node-id=rediger] li")].length')==3,'the output of a run lists the tools too'); snap('studio')
    check(db("select status from runs where pipeline_name='Revue'")==[('cancelled',)],'the run of the stopped agent can be resumed')
    (A/'relire.go').write_text(''); go('Monitor'); wait(lambda:'Revue' in text(),'monitor'); wait(lambda:js('const b=[...document.querySelectorAll("aside button")].find(b=>b.innerText.trim()==="Resume the run"); if(!b) return false; press(b); return true'),'resume'); wait(lambda:'apres-relire' in rd('fait'),'resumed'); time.sleep(.6)
    check(lances('tester')==2 and lances('relire')==2,'resuming runs only what is missing')
    # As after a crash of the window: everything comes from the disk
    openp('Doc'); (A/'rediger.go').unlink(); run(); wait(lambda: lances('rediger')==2,'third run'); time.sleep(1); js('location.reload()'); time.sleep(2); wait(lambda: js('return !!document.querySelector("nav")'),'reloaded'); go('Monitor'); wait(lambda:'Edit src/rediger.ts' in line('rediger'),'found again'); check(True,'after a reload, what the agent does is still there'); (A/'rediger.go').write_text('')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
