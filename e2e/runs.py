"""Several runs at once, in two projects; the line; a reload; a forced stop; cleaning."""
import os
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
LONG='echo "ici $PWD"; sleep 300 & echo $! > pid; i=0; while [ ! -e go ]; do i=$((i+1)); echo "tour $i"; sleep 0.2; done; kill $!; echo x >> fini'
mk('Long',[('debut','shell','echo debut >> ran; echo VALEUR'),('boucle','shell',LONG),('fin','shell','echo "{output.debut}" > recu')],[('debut','boucle'),('boucle','fin')],2)
mk('Porte',[('valider','approval-gate',''),('suite','shell','echo suite >> porte')],[('valider','suite')],2)
mk('Troisième',[('t','shell','echo trois >> trois')],(),2)
B=root/'autre-projet'; (B/'.claude/pipelines').mkdir(parents=True); (B/'.claude/agents').mkdir(); shutil.copy(pf('Long'),B/'.claude/pipelines/Long.pipeline.json')
seed(A,B); (data/'recent_projects.json').write_text(json.dumps({"projects":[{"path":str(B),"name":"autre-projet","last_opened":1},{"path":str(A),"name":"A","last_opened":1}]}))
s=json.loads((data/'settings.json').read_text()); s['max_runs']=2; (data/'settings.json').write_text(json.dumps(s))
""",1).replace("4777","4333")
exec(src,globals())
def snap(n): open(E2E+f'views/runs-{n}.png','wb').write(base64.b64decode(call('GET',S+'/screenshot')))
def project(p):
    js('press(document.querySelector(`button[aria-label^="Project:"]`))'); time.sleep(.3); click(str(p),False)
    wait(lambda: p.name in js('return document.querySelector(`button[aria-label^="Project:"]`)?.innerText ?? ""'),f'project {p.name}'); time.sleep(.5)
def row(name,where=None): return js('''const l=[...document.querySelectorAll("main [data-run]")].filter(e=>e.innerText.includes(arguments[0])&&(!arguments[1]||e.innerText.includes(arguments[1]))); return l.map(e=>e.innerText)''',name,where)
q=lambda s: sqlite3.connect(data/'agentflow.db').execute(s).fetchall()
br=lambda f: (B/f).read_text() if (B/f).exists() else ''
output=lambda: js('return document.querySelector(`section[aria-label="Run output"]`)?.innerText ?? ""')
try:
    time.sleep(.8); start(); openp('Long'); run(); wait(lambda: rd('pid'),'A runs')
    project(B); openp('Long'); check('RUNNING' not in output() and js('return [...document.querySelectorAll("button")].some(b=>b.innerText.trim()==="Run")'),'another project opens during a run, and does not show it as its own')
    run(); wait(lambda: br('pid'),'B runs'); check(alive(rd('pid').strip()) and alive(br('pid').strip()),'both projects run at the same time')
    wait(lambda:'tour 3' in output(),'log of B'); check('ici '+str(B) in output() and 'ici '+str(A)+'\n' not in output(),'each shows its own logs'); snap('b')
    go('Monitor'); check(len(row('Long'))==2 and len(row('Long','A'))>=1,'the monitor shows both'); snap('two')
    project(A); openp('Porte'); run(); wait(lambda:'Waiting for its turn' in output(),'queued'); check(q("select count(*) from runs where status='queued'")==[(1,)],'the third waits for its turn'); snap('turn')
    go('Monitor'); check('Waiting for their turn' in text(),'and the monitor says so'); snap('line')
    # the window alone starts again
    js('window.__old=1; location.reload()'); wait(lambda: js('return !window.__old && !!document.querySelector("nav")'),'reloaded',15); time.sleep(1); go('Monitor'); time.sleep(.3)
    check(len(row('Long'))==2 and 'Waiting for their turn' in text(),'after a reload, all of them are found again')
    openp('Long'); click('Running'); wait(lambda:'tour ' in output(),'output'); time.sleep(.5); t=output(); lines=[l for l in t.splitlines() if l.startswith('tour ')]
    check('RUNNING' in t and 'VALEUR' in t,'with their results'); check(len(lines)>3 and len(set(lines))==len(lines),f'and logs neither lost nor repeated ({len(lines)} lines seen)'); snap('reloaded')
    # B ends: the one that waits takes its place, A goes on
    (B/'go').write_text(''); wait(lambda: br('recu')=='VALEUR\n','B done'); wait(lambda: q("select status from runs r join projects p on p.id=r.project_id where p.path like '%autre-projet'")==[('success',)],'B recorded'); check(alive(rd('pid').strip()),'one ends without the other')
    wait(lambda:'Long (autre-projet) is done' in text(),'toast'); check(True,'the user is told, wherever they are')
    wait(lambda: js('return document.querySelector("nav [aria-label*=\\"waiting for your answer\\"]")?.innerText')=='1','the waiting one started and asks'); project(B); go('Monitor'); check('Porte, in A' in text(),'a question tells which project it comes from'); snap('question')
    click('Approve'); wait(lambda: rd('porte')=='suite\n','approved'); check(True,'and can be answered from another one')
    # killed, with a command still running
    pid=rd('pid').strip(); subprocess.run(['pkill','-9','-f','^'+BIN+'( |$)']); wait(gone,'killed'); check(alive(pid),'(a forced stop leaves its command alone)')
    try: call('DELETE',S)
    except Exception: pass
    time.sleep(.5); start(); time.sleep(.5); check(not alive(pid),'the next start stops it')
    go('Monitor'); wait(lambda:'interrupted' in text(),'interrupted'); check(True,'and shows the run as interrupted'); snap('interrupted')
    click('Show'); wait(lambda:'INTERRUPTED' in output(),'shown'); time.sleep(.3); check('tour 3' in output() and 'VALEUR' in output(),'its logs and results are read from the disk'); snap('past')
    (A/'go').write_text(''); click('Resume'); wait(lambda: rd('recu')=='VALEUR\n','resumed',12); check(rd('ran')=='debut\n' and rd('fini')=='x\n','it goes on from there, repeating nothing')
    # history and cleaning
    go('History'); time.sleep(.7); check('step' in text() and 'resumed' in text(),'the history tells how many steps ran'); snap('history')
    n=len(list((data/'runs').glob('*.jsonl'))); c=sqlite3.connect(data/'agentflow.db'); c.execute("update runs set started_at='2025-01-01T00:00:00+00:00' where pipeline_name='Porte'"); c.commit(); c.close()
    go('Settings'); time.sleep(.4); check('Logs take' in text(),f'the settings tell the room taken ({n} logs)'); snap('settings')
    js('press(document.getElementById([...document.querySelectorAll("label")].find(l=>l.innerText==="Keep results and logs").htmlFor))'); time.sleep(.3); click('90 days'); wait(lambda:'older than 90 days' in dialog(),'question'); snap('clean'); check(len(list((data/'runs').glob('*.jsonl')))==n,'nothing is deleted before the answer')
    click('Delete'); wait(lambda: len(list((data/'runs').glob('*.jsonl')))==n-1,'cleaned'); check(q("select count(*) from runs where pipeline_name='Porte'")==[(1,)],'the old log is deleted, its run stays in the history')
    close_window(); wait(gone,'closes without a question when nothing runs'); check(True,'closing asks nothing when nothing runs')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
