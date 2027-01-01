"""Drive the real app on the engine: old links, two approvals, cancel, process tree, quit, interrupted, resume, error log."""
import json,os,subprocess,sys,time,urllib.request,urllib.error,shutil,tempfile,pathlib,sqlite3,base64
BIN=os.path.expanduser('@APP@'); E2E=os.path.expanduser('@SUITE@/')
root=pathlib.Path(tempfile.mkdtemp(prefix='af-sty-eng-')); home=root/'home'; home.mkdir(); A=root/'A'; data=home/'d/io.github.mrjojono.agentflow'
def pf(n): return A/'.claude/pipelines'/f'{n}.pipeline.json'
def mk(name,nodes,edges=(),fmt=1):
    f=pf(name); f.parent.mkdir(parents=True,exist_ok=True); (A/'.claude/agents').mkdir(exist_ok=True)
    f.write_text(json.dumps({"name":name,"format":fmt,"nodes":[{"id":i,"name":i,"type":t,"instructions":c,"position":{"x":300*k,"y":100},**(x[0] if x else {})} for k,(i,t,c,*x) in enumerate(nodes)],
      "edges":[{"id":f"{a}-{b}","from":a,"to":b,**({"condition":c[0]} if c else {})} for a,b,*c in edges]}))
mk('anciens liens',[('t','shell','false'),('d','shell','echo deploye >> deploy')],[('t','d')],0)
mk('deux portes',[('g1','approval-gate',''),('g2','approval-gate',''),('fin','shell','echo fin >> fin')],[('g1','fin')])
mk('long',[('a','shell','echo a >> ran; echo VALEUR'),('l','loop','x\ny',{"children":["c"]}),('c','shell','echo $LOOP_ITEM >> items'),
  ('b','shell','echo b >> ran; test -f ok && echo "recu:{output.a}" > recu || { sleep 60 & echo $! > pid; wait; }')],[('a','b')])
def seed(*projects):
    data.mkdir(parents=True,exist_ok=True); fake=root/'claude'
    if not fake.exists(): fake.write_text('#!/usr/bin/bash\necho \'{"type":"result","result":"ok"}\'\n'); fake.chmod(0o755)
    (data/'settings.json').write_text(json.dumps({"claude_cli_path":str(fake),"theme":"dark","notifications_enabled":False}))
    (data/'project_access.json').write_text(json.dumps({os.path.realpath(p):{"trusted":True} for p in projects}))
seed(A)
# The app may look for claude by itself: it must find a fake one, never the real one
(root/'bin').mkdir(); (root/'bin/claude').write_text('#!/usr/bin/bash\necho "0.0.0 (fake)"\n'); (root/'bin/claude').chmod(0o755)
env={**os.environ,'HOME':str(home),'XDG_DATA_HOME':str(home/'d'),'XDG_CONFIG_HOME':str(home/'c'),'XDG_CACHE_HOME':str(home/'k'),'GDK_BACKEND':'x11','PATH':f'{root}/bin:/usr/bin','TAURI_AUTOMATION':'true','TAURI_WEBVIEW_AUTOMATION':'true'}
env.pop('WAYLAND_DISPLAY',None)
drv=subprocess.Popen(['WebKitWebDriver','--port=4777'],env=env,cwd=A,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
S=None; bad=0
def call(m,p,b=None):
    r=urllib.request.Request('http://127.0.0.1:4777'+p,method=m,data=None if b is None else json.dumps(b).encode(),headers={'Content-Type':'application/json'})
    try: return json.load(urllib.request.urlopen(r,timeout=12))['value']
    except urllib.error.HTTPError as e: raise RuntimeError(e.read().decode()[:400])
PRESS=r'''const press=b=>{const o={bubbles:true,cancelable:true,button:0,pointerType:"mouse"}; b.dispatchEvent(new PointerEvent("pointerdown",o)); b.dispatchEvent(new MouseEvent("mousedown",o)); b.dispatchEvent(new PointerEvent("pointerup",o)); b.dispatchEvent(new MouseEvent("mouseup",o)); b.click()};'''
js=lambda s,*a: call('POST',S+'/execute/sync',{"script":PRESS+s,"args":list(a)})
text=lambda: js('return document.body.innerText')
dialog=lambda: js('return document.querySelector("[role=alertdialog]")?.innerText ?? ""')
def wait(f,what,t=8):
    end=time.time()+t; err=''
    while time.time()<end:
        try:
            v=f()
            if v: return v
        except Exception as e: err=e
        time.sleep(.1)
    shot('fail'); raise SystemExit(f'FAIL timeout: {what} {err}\n'+text()[-900:])
def shot(n): open(E2E+f'engine-{n}.png','wb').write(base64.b64decode(call('GET',S+'/screenshot')))
def check(c,msg):
    global bad; print(('ok   ' if c else 'FAIL '),msg); bad|=not c
def click(label,exact=True,last=True):
    wait(lambda: js('''const l=[...document.querySelectorAll('button,[role=menuitem],[role=option]')].filter(b=>arguments[1]?b.innerText.trim()===arguments[0]:b.innerText.includes(arguments[0]));
      const b=arguments[2]?l.pop():l[0]; if(!b) return false; press(b); return true''',label,exact,last),f'button {label}')
def key(k): js('for(const t of ["keydown","keyup"]) window.dispatchEvent(new KeyboardEvent(t,{key:arguments[0],ctrlKey:true,bubbles:true}))',k)
def run():
    key('r'); wait(lambda: js('''const b=[...document.querySelectorAll('button[type=submit]')].find(b=>b.innerText.startsWith('Run')); if(!b) return false; b.click(); return true'''),'run window')
def start():
    global S; S='/session/'+call('POST','/session',{"capabilities":{"alwaysMatch":{"webkitgtk:browserOptions":{"binary":BIN,"args":[]}}}})['sessionId']
    wait(lambda:'Select a pipeline or create a new one' in text(),'started',15)
def go(l): js('document.querySelector(`nav button[aria-label="${arguments[0]}"]`).click()',l); time.sleep(.25)
def openp(n):
    go('Studio')
    js('''[...document.querySelectorAll('button')].find(b=>b.querySelector('span.max-w-\\\\[200px\\\\]')).click()'''); click(n,False)
    wait(lambda: js('''return document.querySelector('span.max-w-\\\\[200px\\\\]')?.innerText''')==n,f'open {n}'); time.sleep(.4)
rd=lambda f: (A/f).read_text() if (A/f).exists() else ''
status=lambda s: wait(lambda: s in text(),f'status {s}',12)
alive=lambda pid: os.path.exists(f'/proc/{pid}')
def close_window():
    w=subprocess.run(['xdotool','search','--onlyvisible','--name','AgentFlow|agent-flow'],capture_output=True,text=True,env=env).stdout.split()
    subprocess.run(['python3',E2E+'wmclose.py',w[-1]])
gone=lambda: subprocess.run(['pgrep','-f','^'+BIN],capture_output=True).returncode!=0
try:
    time.sleep(.8); start()
    openp('anciens liens'); wait(lambda:'Links without a condition' in dialog(),'old links question'); shot('liens'); check(True,'2.1.2 an older file asks what its links mean')
    click('Only after a success'); time.sleep(.3); key('s'); time.sleep(.8); check(json.loads(pf('anciens liens').read_text())['format']==7,'2.1.2 the answer is saved')
    run(); status('FAILED'); check(rd('deploy')=='','2.1.2 nothing runs after a failure'); check(not dialog(),'2.1.2 asked once')
    openp('deux portes'); run(); wait(lambda: text().count('Approval required for')==2,'two approvals'); shot('portes'); check(True,'2.2.3 both approvals are shown')
    click('Approve',last=False); wait(lambda: text().count('Approval required for')==1,'one left'); time.sleep(.5); check(True,'2.2.3 one answered, the other still waits')
    click('Approve',last=False); status('SUCCESS'); check(rd('fin')=='fin\n','2.2.3 the run goes on once both are answered')
    run(); wait(lambda: text().count('Approval required for')==2,'two approvals again'); click('Cancel'); status('CANCELLED'); check('Approval required' not in text(),'2.2.1 cancel ends a run that waits for an approval')
    openp('long'); run(); pid=wait(lambda: rd('pid').strip(),'background process'); click('Cancel'); status('CANCELLED'); time.sleep(.3); check(not alive(pid),'2.2.2 cancel stops the whole process tree')
    check(rd('items')=='x\ny\n','2.1.1 one execution per item')
    (A/'pid').unlink(); (A/'ran').unlink(); run(); pid=wait(lambda: rd('pid').strip(),'background process 2')
    close_window(); wait(lambda:'A run is in progress' in dialog(),'close question'); click('Keep running'); time.sleep(.3); check(alive(pid),'2.2.2 closing asks first')
    close_window(); wait(lambda:'A run is in progress' in dialog(),'close question'); js('''const b=[...document.querySelectorAll('button')].find(b=>b.innerText.trim()==='Stop and close'); setTimeout(()=>press(b),150)'''); wait(gone,'app closed'); check(not alive(pid),'2.2.2 closing stops the process tree')
    db=lambda q: sqlite3.connect(next(data.rglob('agentflow.db'))).execute(q).fetchall()
    check(db("select status from runs order by started_at desc limit 1")[0][0] in ('running','interrupted'),'      closing is not recorded as a failure')
    try: call('DELETE',S)
    except Exception: pass
    (A/'ok').write_text(''); time.sleep(.5); start()
    # a run started from another pipeline is resumed while a different one is open
    openp('anciens liens'); go('History'); wait(lambda:'interrupted' in text() and 'long' in text(),'interrupted'); shot('historique')
    check(True,'2.2.5 the run cut short is marked as interrupted')
    js('''const r=[...document.querySelectorAll('[data-run]')].filter(d=>d.innerText.includes('long')&&d.innerText.includes('interrupted')).pop(); [...r.querySelectorAll('button')].find(b=>b.innerText==='Resume').click()''')
    wait(lambda: rd('recu'),'resumed'); time.sleep(.6)
    check(rd('recu')=='recu:VALEUR\n' and rd('ran')=='a\nb\nb\n','2.1.5 resume: right workflow, previous outputs, nothing repeated'); check(rd('items')=='x\ny\nx\ny\n','2.1.5 finished loop iterations are not repeated')
    check(db("select status,pipeline_name from runs order by started_at desc limit 1")[0]==('success','long'),'      resumed run recorded as success')
    # hard kill: nothing can be recorded, the next start must notice
    (A/'ok').unlink(); (A/'pid').unlink(); openp('long'); run(); pid=wait(lambda: rd('pid').strip(),'background process 3')
    subprocess.run(['pkill','-9','-f','^'+BIN+'( |$)']); wait(gone,'killed'); check(db("select status from runs order by started_at desc limit 1")[0][0]=='running','      hard kill leaves the run as running')
    subprocess.run(['kill',pid])
    try: call('DELETE',S)
    except Exception: pass
    time.sleep(.5); start()
    check(db("select status from runs order by started_at desc limit 1")[0][0]=='interrupted','2.2.5 the next start corrects it')
    logs=list(home.rglob('agentflow.log')); check(len(logs)==1 and 'interrupted' in logs[0].read_text(),'2.2.7 the log file has the expected name')
    openp('long'); click('Errors',False); time.sleep(.5); print('      tabs:',js("return [...document.querySelectorAll('button')].map(b=>b.innerText.trim()).filter(t=>/log|session|file/i.test(t)).join(' | ')"))
    click('Log File',False); time.sleep(.8); shot('journal'); check('were interrupted' in text(),'2.2.7 the error log shows its content')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
