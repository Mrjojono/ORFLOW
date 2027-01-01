"""Triggers, pause, a part of a pipeline and test data, in the real app."""
import os,datetime
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
actions=open(os.path.expanduser('@SUITE@/actions.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Veille',[('debut','trigger',''),('travail','shell','echo "{output.debut.started_by} {output.debut.files}" >> journal; echo x > notes/fait.md')],[('debut','travail')],6)
mk('Lent',[('a','shell','touch parti; while [ ! -e go ]; do sleep 0.05; done'),('b','shell','echo b >> suite')],[('a','b')],6)
mk('Essai',[('lire','shell','echo lire >> fait; echo VRAI'),('traiter','shell','echo "traiter {output.lire}" >> fait; echo T'),('finir','shell','echo finir >> fait')],[('lire','traiter'),('traiter','finir')],6)
(A/'notes').mkdir(); seed(A)
""",1).replace("4777","4011")
exec(src,globals())
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/triggers-'),globals())
exec(actions[actions.index('def fill'):],globals())
db=lambda q: sqlite3.connect(data/'agentflow.db').execute(q).fetchall()
label=lambda t: js('const e=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()===arguments[0]); return e?document.getElementById(e.htmlFor)?.getAttribute("data-state"):null',t)
def part(choice):
    wait(lambda: js('const b=document.querySelector("aside button[title=\'Run a part of the pipeline\']"); if(!b||b.disabled) return false; press(b); return true'),'part menu'); click(choice)
go_run=lambda: wait(lambda: js('const b=[...document.querySelectorAll("button[type=submit]")].find(b=>b.innerText.startsWith("Run")); if(!b) return false; b.click(); return true'),'run window')
try:
    time.sleep(.8); start(); openp('Veille'); click('Advanced'); node('debut')
    check('Start by itself' not in aside(),'a trigger that only waits for Run has nothing to turn on')
    pick('Start','When files change'); fill('Files to watch','notes/*.md'); check(label('Start by itself')=='unchecked','nothing starts by itself until it is turned on')
    (A/'notes/avant.md').write_text('1'); time.sleep(2.2); check(rd('journal')=='','a change does nothing before that')
    js('press(document.getElementById("starts-by-itself"))'); wait(lambda: label('Start by itself')=='checked','on'); check(read('Veille')['nodes'][0]['config']=={'when':'files','paths':'notes/*.md'},'turning it on saves the pipeline'); wait(lambda:'Waiting for a file' in aside(),'waits'); snap('panel')
    check('On' in js('return document.querySelector(".react-flow__node[data-id=debut]").innerText'),'the canvas says that it is on')
    time.sleep(1.5); (A/'notes/a.md').write_text('1'); wait(lambda: rd('journal'),'started by a file',12); check(rd('journal')=='files notes/a.md\n','a changed file starts the pipeline, which knows which one: '+rd('journal'))
    time.sleep(4); check(rd('journal').count('\n')==1 and (A/'notes/fait.md').exists(),'what the run itself writes does not start it again')
    pick('Start','Every … minutes'); fill('How many between two starts','1'); wait(lambda:'without your last changes' in aside(),'unsaved'); check(True,'it says that it follows the saved version'); click('Save'); wait(lambda:'Next start: today at' in aside() or 'Next start: tomorrow at' in aside(),'next start'); snap('schedule')
    go('Monitor'); wait(lambda:'Start by themselves' in text(),'planned'); check('Next: ' in text() and 'files changed' in text(),'the monitor shows the next start, and why the last run started'); snap('monitor')
    call('DELETE',S); time.sleep(.8); c=sqlite3.connect(data/'agentflow.db'); old=c.execute('select checked_at from triggers').fetchone()[0]
    c.execute('update triggers set checked_at=?',((datetime.datetime.now(datetime.timezone.utc)-datetime.timedelta(seconds=52)).isoformat(),)); c.commit(); c.close(); start()
    wait(lambda:'schedule' in rd('journal'),'started by the clock',20); check(True,'after a restart of the app, it starts at the time that was set'); wait(lambda: db("select status from runs order by started_at desc limit 1")[0][0]=='success','recorded')
    check(json.loads(db("select how_json from runs order by started_at desc limit 1")[0][0])=={'by':'schedule'},'the history knows that the clock started it')
    openp('Veille'); node('debut'); pick('Start','At a set time'); fill('Time','09:30'); [click(d) for d in ('Fri','Mon')]; p=saved('Veille',lambda p: len(p['nodes'][0]['config'].get('days',[]))==2,'days'); c=p['nodes'][0]['config']; check((c['when'],c['at'],c['days'])==('day','09:30',['mon','fri']),'days are chosen with a click'); wait(lambda:'09:30' in aside() or '9:30' in aside(),'time'); snap('days')
    go('Monitor'); click('Turn off'); wait(lambda:'Start by themselves' not in text(),'off'); check(db('select count(*) from triggers')==[(0,)],'turned off from the monitor')

    openp('Lent'); run(); wait(lambda:(A/'parti').exists(),'first step'); click('Pause'); status('PAUSED'); (A/'go').write_text(''); time.sleep(1); check(states()['a']=='Success' and rd('suite')=='','paused: the step in progress ends, the next one waits'); snap('paused')
    go('Monitor'); check('Continue' in text(),'the monitor can go on with it'); snap('monitor-paused'); click('Continue'); wait(lambda: rd('suite')=='b\n','goes on'); check(True,'then it goes on')

    openp('Essai'); run(); status('SUCCESS'); check(rd('fait')=='lire\ntraiter VRAI\nfinir\n','      the whole pipeline first'); (A/'fait').unlink()
    node('traiter'); part('This step only'); wait(lambda:'Only “traiter” will run.' in text(),'window'); snap('part'); go_run(); wait(lambda: rd('fait'),'one step'); time.sleep(.6); check(rd('fait')=='traiter VRAI\n','one step runs alone, with the last results of the others'); (A/'fait').unlink()
    node('lire'); click('Keep the last result'); wait(lambda:'Replace with the last result' in aside(),'kept'); fill('Result','GARDE'); p=saved('Essai',lambda p: p['nodes'][0].get('sample',{}).get('output')=='GARDE','sample'); check(True,'a result is kept as test data, and can be changed'); snap('sample')
    check(js('return !!document.querySelector(".react-flow__node[data-id=lire] [aria-label=\'Has test data\']")'),'the canvas marks the step')
    node('traiter'); part('From this step'); wait(lambda:'Use the test data of 1 step' in text(),'offered'); snap('samples'); go_run(); wait(lambda:'finir' in rd('fait'),'from'); check(rd('fait')=='traiter GARDE\nfinir\n','test data replaces the step: '+rd('fait')); (A/'fait').unlink(); time.sleep(.5)
    js('document.querySelector(".react-flow__pane").click()'); run(); wait(lambda:'finir' in rd('fait'),'normal'); check(rd('fait').startswith('lire\ntraiter VRAI'),'a normal run does not use it')
    go('History'); wait(lambda:'one step' in text(),'badges'); check(all(w in text() for w in ('scheduled','files changed','a part','test data')),'the history tells these runs apart'); snap('history')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
