"""A history of several years: 20 000 runs, 160 000 steps, 500 tasks. Everything must stay quick."""
import os,random
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Petit',[('a','shell','echo bonjour'),('b','shell','echo "{output.a}" >> sortie')],[('a','b')],6)
seed(A)
""",1)
exec(src,globals())
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/big-'),globals())
main=lambda: js('return document.querySelector("main")?.innerText ?? ""'); count=lambda: js('return document.querySelectorAll("main [data-run]").length')
def setv(sel,v): js("""const e=document.querySelector(arguments[0]); e.focus(); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,arguments[1]); e.dispatchEvent(new Event('input',{bubbles:true}));""",sel,v)
def choose(l,v): js('press(document.querySelector(`button[role=combobox][aria-label="${arguments[0]}"]`))',l); click(v)
def tab(l): wait(lambda: js('const b=[...document.querySelectorAll("[role=tab]")].find(b=>b.innerText.trim().startsWith(arguments[0])); if(!b) return false; b.dispatchEvent(new MouseEvent("mousedown",{bubbles:true,button:0})); b.click(); return true',l),'tab '+l)
def quick(what,limit,do,until):
    """From the gesture to the result on screen."""
    t=time.time(); do(); wait(until,what,30); ms=(time.time()-t)*1000; check(ms<limit,f'{what}: {ms:.0f} ms (limit {limit})')
def stop():
    close_window(); wait(gone,'closed')
    try: call('DELETE',S)
    except Exception: pass
    time.sleep(.4)
page=lambda p: js('document.querySelector(`nav button[aria-label="${arguments[0]}"]`).click()',p)
try:
    time.sleep(.8); start(); openp('Petit'); run(); status('SUCCESS'); time.sleep(.6); stop()
    f=data/'agentflow.db'; c=sqlite3.connect(f); pid=c.execute('select id from projects').fetchone()[0]; t=time.time(); random.seed(1); text_='ligne de sortie assez longue pour ressembler a un vrai resultat\n'*24
    now=time.time(); day=lambda s: time.strftime('%Y-%m-%dT%H:%M:%S+00:00',time.gmtime(s)); N=20000; runs,steps,costs=[],[],[]
    c.execute("insert into projects (path,created_at) values ('/ailleurs',?)",(day(0),)); other=c.execute("select id from projects where path='/ailleurs'").fetchone()[0]
    for i in range(N):
        at=now-3600-i*5000; p=pid if i%3 else other
        runs.append((f'r{i}','Aiguille' if i==N-3 else f'Workflow {i%40}',day(at),day(at+90),'failed' if i%7==0 else 'success',p,'{"by":"schedule"}' if i%5==0 else None))
        for k in range(8): steps.append((f'r{i}',f's{k}',f'etape {k}',day(at+k*10),day(at+k*10+9),'success',0,text_,1,.01 if k%4==0 else None,'claude-opus-5-6' if k%4==0 else None,f'h{i%500}-{k}',f's{k}',1000 if k%4==0 else None,100 if k%4==0 else None))
        costs.append((f'r{i}','claude-opus-5-6',.02,2000,200))
    c.executemany('insert into runs (id,pipeline_name,started_at,finished_at,status,project_id,how_json) values (?,?,?,?,?,?,?)',runs)
    c.executemany('insert into run_steps (run_id,node_id,node_name,started_at,finished_at,status,exit_code,log_output,attempt,cost_usd,model,instructions_hash,step_key,input_tokens,output_tokens) values (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)',steps)
    c.executemany('insert into model_costs (run_id,model,cost_usd,input_tokens,output_tokens) values (?,?,?,?,?)',costs)
    c.executemany("insert into tasks (project_id,title,details,state,rank,created_at,moved_at) values (?,?,?,?,?,?,?)",[(pid,f'Tache {i}','details '*40,['todo','doing','review','done'][i%4],i,day(now-i),day(now-i)) for i in range(500)])
    c.executemany("insert into activity (project_id,at,what,title) values (?,?,'added',?)",[(pid,day(now-i*600),f'Tache {i}') for i in range(5000)])
    c.commit(); c.close(); logs=data/'runs'; logs.mkdir(exist_ok=True); [(logs/f'r{i}.jsonl').write_text('{}\n') for i in range(3000)]
    print(f'       {N} runs, {len(steps)} steps, {f.stat().st_size/1e6:.0f} MB, written in {time.time()-t:.0f}s')
    t=time.time(); start(); ms=(time.time()-t)*1000; check(ms<4000,f'the app starts: {ms:.0f} ms (limit 4000)')
    quick('history',1000,lambda: page('History'),lambda: count()==50)
    quick('next page',1000,lambda: click('Show more'),lambda: count()==100)
    quick('the oldest run by its name',1500,lambda: setv('[aria-label="Search runs"]','aiguille'),lambda: count()==1)
    quick('a name that does not exist',1500,lambda: setv('[aria-label="Search runs"]','introuvable'),lambda: count()==0)
    quick('back to all',1500,lambda: setv('[aria-label="Search runs"]',''),lambda: count()==50)
    quick('by result',1500,lambda: choose('Result','Failed'),lambda: count()==50 and 'success' not in main().split('runs')[-1].lower()[:400]); choose('Result','Any result')
    time.sleep(.5); quick('one run in detail',1000,lambda: js('press([...document.querySelectorAll("main [data-run] button")].filter(b=>b.innerText==="Details")[3])'),lambda:'Timeline' in aside()); snap('history')
    quick('page of the project',1500,lambda: page('Projects'),lambda:'Activity' in main()); tab('Tasks'); quick('500 tasks',1500,lambda: None,lambda: js('return document.querySelectorAll("[data-task]").length')>300); snap('tasks')
    quick('monitor',1000,lambda: page('Monitor'),lambda:'Monitor' in main())
    page('History'); click('Usage'); quick('costs and models',2000,lambda: None,lambda:'Models' in main()); snap('usage')
    openp('Petit'); (A/'sortie').unlink(); quick('a run in this history',3000,run,lambda: rd('sortie')=='bonjour\n'); status('SUCCESS')
    page('Monitor'); page('History'); quick('it is at the top of the history',1500,lambda: None,lambda:'Petit' in main())
    stop(); t=time.time(); start(); ms=(time.time()-t)*1000; check(ms<4000,f'it starts again: {ms:.0f} ms')
except (Exception,SystemExit) as e:
    bad=1; snap('error'); print('FAIL',repr(e)[:700]); print(main()[:600])
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
