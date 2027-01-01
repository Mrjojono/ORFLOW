"""Tasks: from what a user said to a result that was checked, without leaving the project."""
import os
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Corriger',[('coder','ai-task','Fais ceci : $task'),('verifier','shell','echo "verifie: $task" | tee -a verif; [ -e ok ]')],[('coder','verifier')],6)
mk('Muet',[('dit','shell','while [ ! -e go ]; do sleep 0.1; done; echo muet')],[],6)
mk('Demande',[('porte','approval-gate','Regarder')],[],6)
v=json.loads(pf('Corriger').read_text()); v['variables']={'task':'','branche':'main'}; pf('Corriger').write_text(json.dumps(v))
B=root/'boutique'; (B/'.claude/pipelines').mkdir(parents=True); (B/'.claude/agents').mkdir()
fake=root/'claude'; fake.write_text('''#!/usr/bin/bash
cat >> recu; echo "=====" >> recu
echo '{"type":"result","is_error":false,"result":"Panier corrige","total_cost_usd":0.25,"session_id":"s"}'
'''); fake.chmod(0o755)
seed(A,B); (data/'recent_projects.json').write_text(json.dumps({"projects":[{"path":str(B),"name":"boutique","last_opened":1}]}))
""",1)
exec(src,globals())
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/tasks-'),globals())
main=lambda: js('return document.querySelector("main")?.innerText ?? ""')
def tab(l): wait(lambda: js('const b=[...document.querySelectorAll("[role=tab]")].find(b=>b.innerText.trim().startsWith(arguments[0])); if(!b) return false; b.dispatchEvent(new MouseEvent("mousedown",{bubbles:true,button:0})); b.click(); return true',l),'tab '+l); time.sleep(.3)
def typein(label,v):
    p=S+'/element/'+elem('return document.getElementById([...document.querySelectorAll("label")].find(l=>l.innerText.trim()===arguments[0])?.htmlFor) ?? document.querySelector(`[aria-label="${arguments[0]}"]`)',label); call('POST',p+'/value',{"text":"\ue009a\ue000\ue017"}); call("POST",p+"/value",{"text":v.replace("\n","\ue007")}); time.sleep(.15)
column=lambda s: js('return [...document.querySelectorAll(`[data-column="${arguments[0]}"] [data-task] > span:first-child`)].map(e=>e.innerText)',s)
field=lambda l: js('return document.getElementById([...document.querySelectorAll("[role=dialog] label")].find(x=>x.innerText.trim()===arguments[0])?.htmlFor)?.value',l)
def at(title,dy=.5): return js('const c=[...document.querySelectorAll("[data-task]")].find(c=>c.innerText.startsWith(arguments[0])).getBoundingClientRect(); return [Math.round(c.x+c.width/2),Math.round(c.y+c.height*arguments[1])]',title,dy)
def mouse(*steps): call('POST',S+'/actions',{"actions":[{"type":"pointer","id":"m","parameters":{"pointerType":"mouse"},"actions":list(steps)}]})
mv=lambda p,d=60: {"type":"pointerMove","duration":d,"x":p[0],"y":p[1],"origin":"viewport"}
down,up={"type":"pointerDown","button":0},{"type":"pointerUp","button":0}
def carry(title,to,release=True):
    a=at(title); mouse(mv(a,0),down,mv(((a[0]+to[0])//2,(a[1]+to[1])//2)),mv((to[0],to[1]+1)),mv(to),*([up] if release else [])); time.sleep(.3)
col=lambda s: js('const c=document.querySelector(`[data-column="${arguments[0]}"]`).getBoundingClientRect(); return [Math.round(c.x+c.width/2),Math.round(c.bottom-12)]',s)
card=lambda t: js('press([...document.querySelectorAll("[data-task]")].find(c=>c.innerText.startsWith(arguments[0])))',t) or time.sleep(.4)
db=lambda q: sqlite3.connect(next(data.rglob('agentflow.db'))).execute(q).fetchall()
def launch(name): click('Run a pipeline'); click(name); wait(lambda: js('return !!document.querySelector("[role=dialog] button[type=submit]")'),'run window'); time.sleep(.2)
submit=lambda: js('document.querySelector("[role=dialog] button[type=submit]").click()')
try:
    time.sleep(.8); start(); go('Projects'); wait(lambda:'No task yet' in main(),'overview'); check(True,'a project without tasks says what they are for')
    # What a user said becomes a task
    tab('Feedback'); typein('What a user said','Le panier se vide quand je paie\nsur mon telephone $(touch PIEGE)'); typein('From','Lea, par mail'); click('Keep it'); wait(lambda:'Lea, par mail' in main(),'feedback'); typein('What a user said','Pareil pour moi'); click('Keep it'); wait(lambda:'Pareil pour moi' in main(),'second'); snap('feedback')
    check(js('return document.querySelector("[aria-label=\'2 to look at\']")!==null'),'the tab counts what nobody has looked at')
    js('[...document.querySelectorAll("[data-feedback]")].find(d=>d.innerText.includes("Lea")).querySelectorAll("button").forEach(b=>b.innerText.trim()==="Make a task"&&b.click())'); wait(lambda: column('todo')==['Le panier se vide quand je paie'],'task made'); check('Asked by users' in aside() and 'Lea, par mail' in aside(),'it opens as a task, with the words of the user')
    tab('Feedback'); click('Add to a task'); click('Le panier se vide quand je paie'); wait(lambda:'Everything was looked at' in main(),'attached'); check(True,'another user is added to the same task')
    # Order and states
    tab('Tasks')
    for t in ('Ecrire la doc','Changer le logo'): typein('New task',t+'\ue007'); wait(lambda: t in column('todo'),t)
    check(column('todo')==['Le panier se vide quand je paie','Ecrire la doc','Changer le logo'],'tasks are added one after the other')
    carry('Changer le logo',at('Ecrire la doc',.2),False); snap('drag'); mouse(up); wait(lambda: column('todo')==['Le panier se vide quand je paie','Changer le logo','Ecrire la doc'],'reordered'); check(True,'a card is put between two others with the mouse')
    carry('Ecrire la doc',col('done')); wait(lambda: column('done')==['Ecrire la doc'],'dropped'); check(db("select state from tasks where title='Ecrire la doc'")==[('done',)],'and in another column'); check('Ecrire la doc' not in aside(),'without being opened')
    a=at('Changer le logo'); mouse(mv(a,0),down,mv((a[0]+200,a[1]))); js('window.dispatchEvent(new KeyboardEvent("keydown",{key:"Escape",bubbles:true}))'); mouse(up); time.sleep(.3); check(column('todo')[1]=='Changer le logo','Escape gives up')
    js('[...document.querySelectorAll("[data-task]")].find(c=>c.innerText.startsWith("Changer")).focus()'); el=S+'/element/'+list(call('GET',S+'/element/active').values())[0]; call('POST',el+'/value',{"text":"\ue00a\ue014"}); wait(lambda: column('doing')==['Changer le logo'],'keyboard'); check(js('return document.activeElement.innerText')=='Changer le logo','Alt and an arrow move it, the keyboard stays on it')
    # From the task to its result
    card('Le panier'); typein('Details',"Garder le panier\n$(touch PIEGE) `touch PIEGE` '\""); launch('Corriger'); t=field('task'); check(t.startswith('Le panier se vide quand je paie\n\nGarder le panier') and field('branche')=='main','the window is filled with the task, as it was just typed'); snap('run')
    submit(); wait(lambda:'Stopped at' in aside() and 'Resume' in aside(),'failed',15); t=aside(); check('verifier' in t and 'verifie: Le panier' in t and column('doing')[-1].startswith('Le panier'),'a failure is told in the task, which stays in progress'); snap('failed')
    check('Fais ceci : Le panier se vide quand je paie' in rd('recu') and 'Garder le panier' in rd('recu'),'the agent received the task'); check(not (A/'PIEGE').exists(),'nothing written by a user was run')
    (A/'ok').write_text(''); click('Resume'); wait(lambda: column('review')!=[],'to check',15); check(rd('recu').count('=====')==1,'it goes on from the task, without paying twice'); wait(lambda: aside().count('Corriger')==2,'two runs'); snap('review')
    check('Mark as done' in aside() and '$0.25' in aside(),'then it waits for the user, with its result and its cost'); click('Mark as done'); wait(lambda:'Le panier se vide quand je paie' in column('done'),'done'); check(column('done')[0].startswith('Le panier'),'only the user says it is done')
    # A pipeline that is busy, one that is not told, one that asks
    card('Changer'); launch('Muet'); check('is not told what the task is' in text(),'a pipeline that does not ask for the task says so'); submit(); wait(lambda:'running' in aside(),'running'); launch('Muet'); submit(); wait(lambda:'waits for its turn' in aside(),'queued'); check(True,'asked twice, the second one waits instead of stopping the first'); (A/'go').write_text('')
    wait(lambda: column('review')==['Changer le logo'],'both done',15); launch('Demande'); submit(); wait(lambda:'needs your answer' in aside(),'asks'); snap('asks'); click('Answer'); wait(lambda:'Regarder' in main(),'monitor'); click('Approve',last=False); go('Projects'); wait(lambda: column('review')==['Changer le logo'],'approved'); check(True,'a question leads to the monitor')
    # The rest of the app knows
    js('press([...document.querySelectorAll("aside li button")].find(b=>b.innerText.trim()==="Details"))'); wait(lambda:'For the task Changer le logo' in aside(),'run details'); check(True,'the history tells which task a run was for'); go('Projects'); tab('Overview'); wait(lambda:'Activity' in main(),'activity'); click('Show more'); time.sleep(.5); t=main()
    check(all(x in t for x in ['A user said: Le panier','Task made from feedback: Le panier','Corriger: failed, for Le panier','Le panier se vide quand je paie: done','New task: Changer le logo']),'the activity tells the whole story'); snap('overview')
    # Deleting, and the list
    tab('Tasks'); click('List'); pick_=js('return [...document.querySelectorAll("main [data-task]")].map(e=>e.innerText.split("\\n")[0])'); check(pick_==['Changer le logo'],'the list shows what is not done'); typein('Search the tasks','doc'); wait(lambda:'No task here' in main(),'search'); typein('Search the tasks',' '); snap('list')
    card('Changer'); click('Delete'); click('Confirm'); wait(lambda:'No task here' in main(),'deleted'); check(db("select count(*) from runs where pipeline_name in ('Muet','Demande')")[0][0]==3,'the runs of a deleted task stay')
    js('press(document.querySelector(`button[aria-label^="Project:"]`))'); click(str(B),False); wait(lambda:'No task yet' in main(),'other project'); check('Le panier' not in main(),'another project has its own tasks')
    tab('Feedback'); check('Lea' not in main() and 'Nothing yet' in main(),'and its own feedback'); key('k'); time.sleep(.3); check('Tasks of this project' in text() and 'Feedback of users' in text(),'both are in the command palette')
except (Exception,SystemExit) as e:
    bad=1
    snap('error'); print('FAIL',repr(e)[:600]); print(main()[:900]); print(aside()[:900])
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
