"""An older database is brought up to date; history and costs by project; renamed sub-pipelines."""
import os
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Cible',[('x','shell','echo appele >> cible')],(),2)
mk('Appelant',[('appel','sub-pipeline','',{"pipeline_ref":"Cible"})],(),2)
mk('Payant',[('ia','ai-task','bonjour')],(),2)
B=root/'autre-projet'; (B/'.claude/pipelines').mkdir(parents=True); (B/'.claude/agents').mkdir()
(B/'.claude/pipelines/seul.pipeline.json').write_text(pf('Payant').read_text().replace('"Payant"','"seul"'))
seed(A,B); (data/'recent_projects.json').write_text(json.dumps({"projects":[{"path":str(B),"name":"autre-projet","last_opened":1}]}))
(root/'claude').write_text('#!/usr/bin/bash\\necho \\'{"type":"result","result":"ok","total_cost_usd":0.25}\\'\\n')
c=sqlite3.connect(data/'agentflow.db'); c.execute('pragma journal_mode=wal'); c.executescript('''
CREATE TABLE runs (id TEXT PRIMARY KEY, pipeline_name TEXT NOT NULL, started_at TEXT NOT NULL, finished_at TEXT, status TEXT NOT NULL DEFAULT 'running', trigger_input TEXT, resumed_from TEXT, failed_node_id TEXT, pipeline_hash TEXT, pipeline_json TEXT, project_path TEXT);
CREATE TABLE run_steps (id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT NOT NULL, node_id TEXT NOT NULL, node_name TEXT, started_at TEXT, finished_at TEXT, status TEXT NOT NULL DEFAULT 'pending', exit_code INTEGER, log_output TEXT, attempt INTEGER DEFAULT 1, cost_usd REAL, model TEXT, approval_state TEXT, instructions_hash TEXT, FOREIGN KEY (run_id) REFERENCES runs(id));
CREATE INDEX idx_run_steps_run_id ON run_steps(run_id);''')
for i,(name,path,cost) in enumerate([('TresAncien',None,1),('DeA',str(A),2),('DeB',str(B),4)]):
    c.execute('insert into runs values (?,?,?,?,?,null,null,null,?,?,?)',(f'o{i}',name,'2026-02-01T10:00:00+00:00','2026-02-01T10:01:00+00:00','failed','h',None if path is None else '{}',path))
    c.execute('insert into run_steps (run_id,node_id,node_name,status,cost_usd) values (?,?,?,?,?)',(f'o{i}','s','s','Success',cost))
c.commit(); c.close()
""",1).replace("4777","4555")
exec(src,globals())
def snap(n): open(E2E+f'views/history-{n}.png','wb').write(base64.b64decode(call('GET',S+'/screenshot')))
def setval(sel,v): js('''const e=document.querySelector(arguments[0]); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,arguments[1]); e.dispatchEvent(new Event('input',{bubbles:true}));''',sel,v)
def choose(v): js('press(document.querySelector(`button[role=combobox][aria-label="Project"]`))'); time.sleep(.3); click(v); time.sleep(.6)
rows=lambda: js('return [...document.querySelectorAll("[data-run] span:first-child")].map(e=>e.innerText)')
one=lambda q: sqlite3.connect(data/'agentflow.db').execute(q).fetchone()[0]
canvas=lambda: js('return document.querySelector(".react-flow").innerText')
try:
    time.sleep(.8); start(); time.sleep(.5)
    check(one('pragma user_version')==7 and (data/'agentflow.v0.db').exists(),'the older database is numbered, and copied first')
    check(sqlite3.connect(data/'agentflow.v0.db').execute('select count(*) from runs where project_path is not null').fetchone()[0]==2,'the copy is what it was before')
    go('History'); time.sleep(.6); t=text(); check('DeA' in t and 'DeB' not in t and 'TresAncien' not in t,'a project only shows its own runs'); snap('here')
    choose('Unsorted'); t=text(); check('TresAncien' in t and 'DeA' not in t and 'Resume' not in t,'runs without a project are apart'); snap('unsorted')
    click('Usage'); time.sleep(.6); check('$2.00' in text() and '$7.00' not in text(),'costs are those of the project'); snap('usage')
    choose('All projects'); check('$7.00' in text(),'or of all of them'); snap('usage-all')
    go('Studio'); openp('Appelant'); time.sleep(.5); check('Cible' in canvas(),'a step names the pipeline it calls')
    openp('Cible'); click('Variables',False); wait(lambda: js('return !!document.querySelector("#pipeline-name")'),'name'); setval('#pipeline-name','Nouveau nom'); time.sleep(.6); key('s'); time.sleep(1)
    ref=json.loads(pf('Appelant').read_text())['nodes'][0]['pipeline_ref']; check(ref==json.loads(pf('Nouveau-nom').read_text())['id'],'renaming it updates those that call it')
    openp('Appelant'); time.sleep(.6); check('Nouveau nom' in canvas(),'the canvas shows the new name'); snap('renamed'); run(); status('SUCCESS'); check(rd('cible')=='appele\n','and the call still works')
    pf('Nouveau-nom').unlink(); time.sleep(1.5); check('Pipeline not found' in canvas(),'a deleted one is signalled on the step'); run(); wait(lambda:'no longer exists' in text(),'refused'); check(rd('cible')=='appele\n','and the run is refused, with the reason'); snap('missing')
    openp('Payant'); run(); status('SUCCESS'); go('History'); time.sleep(.8); click('Usage'); time.sleep(.6); check('$2.25' in text(),'a new run adds to the costs of its project at once')
    check(one("select count(*) from workflow_snapshots")>=2 and one("select count(*) from runs where project_id is null")==1,'what ran is kept')
    call('DELETE',S); time.sleep(.8); c=sqlite3.connect(data/'agentflow.db'); c.execute('pragma user_version=99'); c.commit(); c.close(); start(); go('History'); time.sleep(.6)
    check('newer version of AgentFlow' in text(),'a newer database is left alone, and the page says why'); snap('newer'); check(one('pragma user_version')==99,'nothing was written in it')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
