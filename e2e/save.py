"""Drive the real app: accents, rename, delete dialog, external change, project switch, close."""
import json,os,subprocess,sys,time,urllib.request,shutil,tempfile,pathlib
BIN=os.path.expanduser('@APP@')
root=pathlib.Path(tempfile.mkdtemp(prefix='af-sty-e2e-')); home=root/'home'; home.mkdir()
A,B=root/'A',root/'B'
def pf(p,n): return p/'.claude/pipelines'/f'{n}.pipeline.json'
def mk(p,name):
    f=pf(p,name); f.parent.mkdir(parents=True,exist_ok=True); (p/'.claude/agents').mkdir(exist_ok=True)
    f.write_text(json.dumps({"name":name,"nodes":[{"id":"n1","name":"Etape","type":"shell","instructions":"old","position":{"x":0,"y":0}}],"edges":[]}))
mk(A,'Déploiement été'); mk(A,'second'); mk(B,'autre')
rp=home/'d/io.github.mrjojono.agentflow'; rp.mkdir(parents=True); (rp/'recent_projects.json').write_text(json.dumps({'projects':[{'path':str(B),'name':'B','last_opened':1}]}))
(rp/'project_access.json').write_text(json.dumps({os.path.realpath(p):{'trusted':True} for p in (A,B)}))
(root/'bin').mkdir(); (root/'bin/claude').write_text('#!/usr/bin/bash\necho "0.0.0 (fake)"\n'); (root/'bin/claude').chmod(0o755)
env={**os.environ,'HOME':str(home),'XDG_DATA_HOME':str(home/'d'),'XDG_CONFIG_HOME':str(home/'c'),'XDG_CACHE_HOME':str(home/'k'),'GDK_BACKEND':'x11','PATH':f'{root}/bin:/usr/bin','TAURI_AUTOMATION':'true','TAURI_WEBVIEW_AUTOMATION':'true'}
env.pop('WAYLAND_DISPLAY',None)
drv=subprocess.Popen(['WebKitWebDriver','--port=4777'],env=env,cwd=A,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
def call(m,p,b=None):
    r=urllib.request.Request('http://127.0.0.1:4777'+p,method=m,data=None if b is None else json.dumps(b).encode(),headers={'Content-Type':'application/json'})
    try: return json.load(urllib.request.urlopen(r,timeout=12))['value']
    except urllib.error.HTTPError as e: raise RuntimeError(e.read().decode()[:400])
def wait(f,what,t=8):
    end=time.time()+t
    while time.time()<end:
        try:
            v=f()
            if v: return v
        except Exception as e: err=e
        time.sleep(.1)
    raise SystemExit(f'FAIL timeout: {what}\n'+(js('return document.body.innerText')[:1] if S else ''))
S=None; ok=0
def check(c,msg):
    global ok
    print(('ok   ' if c else 'FAIL '),msg); ok+=bool(c)
    if not c: global bad; bad=1
bad=0
try:
    time.sleep(.8)
    S='/session/'+call('POST','/session',{"capabilities":{"alwaysMatch":{"webkitgtk:browserOptions":{"binary":BIN,"args":[]}}}})['sessionId']
    PRESS=r'''const press=b=>{const o={bubbles:true,cancelable:true,button:0,pointerType:"mouse"}; b.dispatchEvent(new PointerEvent("pointerdown",o)); b.dispatchEvent(new MouseEvent("mousedown",o)); b.dispatchEvent(new PointerEvent("pointerup",o)); b.dispatchEvent(new MouseEvent("mouseup",o)); b.click()};'''
    js=lambda s,*a: call('POST',S+'/execute/sync',{"script":PRESS+s,"args":list(a)})
    text=lambda: js('return document.body.innerText')
    def click(label,exact=True):
        wait(lambda: js('''const b=[...document.querySelectorAll('button,[role=menuitem],[role=option]')].filter(b=>arguments[1]?b.innerText.trim()===arguments[0]:b.innerText.includes(arguments[0])).pop();
          if(!b) return false; press(b); return true''',label,exact),f'button {label}')
    dialog=lambda: js('return document.querySelector("[role=alertdialog]")?.innerText ?? ""')
    def pick(name): js('document.querySelector("header button, .relative > button.flex.items-center.gap-2.rounded.px-3.py-1").click()'); click(name,False)
    def key(k): js('window.dispatchEvent(new KeyboardEvent("keydown",{key:arguments[0],ctrlKey:true,bubbles:true}))',k)
    def setval(sel,v): js('''const e=document.querySelector(arguments[0]); const p=e.tagName=='TEXTAREA'?HTMLTextAreaElement:HTMLInputElement;
        Object.getOwnPropertyDescriptor(p.prototype,'value').set.call(e,arguments[1]); e.dispatchEvent(new Event('input',{bubbles:true})); e.focus(); e.blur()''',sel,v)
    # the selector button shows the current pipeline name
    def selector(): js('''[...document.querySelectorAll('button')].find(b=>b.querySelector('span.max-w-\\\\[200px\\\\]')).click()''')
    def openp(name): selector(); click(name,False)
    name=lambda: js('''return document.querySelector('span.max-w-\\\\[200px\\\\]')?.innerText''')
    wait(lambda:'Select a pipeline or create a new one' in text(),'U9 message'); check(True,'U9: existing pipelines are recognised at startup')
    openp('Déploiement'); wait(lambda:name()=='Déploiement été','opened'); time.sleep(1); check('unsaved' not in text(),'opening a pipeline does not mark it unsaved')
    def node():
        e=list(call('POST',S+'/element',{"using":"css selector","value":".react-flow__node"}).values())[0]
        call('POST',S+f'/element/{e}/click',{}); return True
    def edit(v):
        wait(node,'node'); wait(lambda: js('return !!document.querySelector("textarea")'),'instructions field'); setval('textarea',v); time.sleep(.6)
    rd=lambda p,n: json.loads(pf(p,n).read_text())
    edit('écrit 🎉'); key('s'); time.sleep(1)
    d=rd(A,'Déploiement été'); check(d['nodes'][0]['instructions']=='écrit 🎉' and d.get('id'),'D1: accented pipeline saved, with an identity')
    check((A/'.claude/pipelines/.backup').exists(),'D7: previous version kept')
    # rename from the settings panel, together with text typed in a node
    edit('avant renommage 2')
    click('Variables',False); wait(lambda: js('return !!document.querySelector("#pipeline-name")'),'name field'); setval('#pipeline-name','Mise en prod é'); time.sleep(.3); key('s'); time.sleep(1)
    check(not pf(A,'Déploiement été').exists() and rd(A,'Mise-en-prod-é')['nodes'][0]['instructions']=='avant renommage 2' and rd(A,'Mise-en-prod-é')['id']==d['id'],'D1: rename keeps edits and identity')
    # unsaved + switch pipeline
    edit('not saved'); openp('second'); wait(lambda:'Unsaved changes' in dialog(),'unsaved dialog'); check(True,'unsaved changes: question shown')
    open(root/'shot.b64','w').write(call('GET',S+'/screenshot'))
    click('Cancel'); time.sleep(.3); check(name()=='Mise en prod é' and not dialog(),'cancel stays on the pipeline')
    # external change while dirty
    d=rd(A,'Mise-en-prod-é'); d['nodes'][0]['instructions']='from git'; pf(A,'Mise-en-prod-é').write_text(json.dumps(d))
    wait(lambda:'Changed by another program' in dialog(),'external change'); check('instructions updated' in dialog(),'D9: outside change detected, differences listed')
    click('Keep mine'); time.sleep(.3); key('s'); time.sleep(1)
    check(rd(A,'Mise-en-prod-é')['nodes'][0]['instructions']=='not saved','D9: "Keep mine" then save')
    d['nodes'][0]['instructions']='from git 2'; pf(A,'Mise-en-prod-é').write_text(json.dumps(d))
    wait(lambda:'has been reloaded' in text(),'reload toast'); check(True,'D9: reloaded when nothing to lose')
    # delete: cancel really cancels
    selector(); js('''[...document.querySelectorAll('.group')].find(g=>g.innerText.includes('second')).querySelectorAll('button')[1].click()''')
    wait(lambda:'Delete pipeline' in dialog(),'delete dialog'); click('Cancel'); time.sleep(.6)
    check(pf(A,'second').exists(),'D10: cancelling a deletion keeps the file')
    js('document.body.dispatchEvent(new MouseEvent("mousedown",{bubbles:true}))')
    # undo isolation
    edit('zz'); key('s'); time.sleep(1); openp('second'); wait(lambda:name()=='second','second'); key('z'); time.sleep(.3); check(name()=='second','D2: undo stays in the document')
    # project switch with unsaved work
    def toB(): js('press(document.querySelector(`button[aria-label^="Project:"]`))'); click(str(B),False)
    edit('for A only'); toB(); wait(lambda:'Unsaved changes' in dialog(),'switch dialog'); click('Save')
    wait(lambda:'Running now' in text(),'page of B'); js('document.querySelector(`nav button[aria-label="Studio"]`).click()'); wait(lambda:name()=='No pipeline' and 'Select a pipeline' in text(),'project B'); check(rd(A,'second')['nodes'][0]['instructions']=='for A only' and len(list((B/'.claude/pipelines').glob('*.json')))==1,'D3: switching project saves in the right one and closes the pipeline')
    key('s'); time.sleep(.5); check(len(list((B/'.claude/pipelines').glob('*.json')))==1,'D3: nothing leaks into the new project')
    openp('autre'); wait(lambda:name()=='autre','autre'); time.sleep(.5)
    # window close with unsaved work
    edit('closing')
    w=subprocess.run(['xdotool','search','--onlyvisible','--name','AgentFlow|agent-flow'],capture_output=True,text=True,env=env).stdout.split()
    if w:
        subprocess.run(['python3',os.path.expanduser('@SUITE@/wmclose.py'),w[-1]]); wait(lambda:'Unsaved changes' in dialog(),'close dialog'); check(True,'closing the window asks first')
        click('Save'); time.sleep(1.5); check(rd(B,'autre')['nodes'][0]['instructions']=='closing','saved on close')
        check(subprocess.run(['pgrep','-f',BIN],capture_output=True).returncode!=0,'the window then closes')
    else: check(False,'window not found')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)'])
    if (root/'shot.b64').exists():
        import base64; open(os.path.expanduser('@SUITE@/shot.png'),'wb').write(base64.b64decode((root/'shot.b64').read_text()))
    shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
