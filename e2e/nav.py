"""Modules, monitor, panels side by side, command palette."""
import os
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Déploiement',[('tests','shell','for i in 1 2 3; do echo ligne $i; done; test -f ok'),('mise','shell','echo mis >> fait')],[('tests','mise')],2)
mk('Porte',[('valider','approval-gate',''),('suite','shell','echo suite >> porte')],[('valider','suite')],2)
mk('Large',[(f'n{i}','shell',f'echo {i}') for i in range(6)],[(f'n{i}',f'n{i+1}') for i in range(5)],2)
B=root/'autre-projet'; (B/'.claude/pipelines').mkdir(parents=True); (B/'.claude/agents').mkdir()
(B/'.claude/pipelines/seul.pipeline.json').write_text(pf('Large').read_text().replace('"Large"','"seul"'))
seed(A,B); (data/'recent_projects.json').write_text(json.dumps({"projects":[{"path":str(B),"name":"autre-projet","last_opened":1}]}))
""",1).replace("4777","4666")
exec(src,globals())
K=dict(esc='\ue00c',enter='\ue007',down='\ue015',left='\ue012',delete='\ue017',ctrl='\ue009')
def keys(*ks): call('POST',S+'/actions',{"actions":[{"type":"key","id":"k","actions":[x for k in ks for x in ({"type":"keyDown","value":K.get(k,k)},{"type":"keyUp","value":K.get(k,k)})]}]}); time.sleep(.25)
def snap(n): open(E2E+f'views/nav-{n}.png','wb').write(base64.b64decode(call('GET',S+'/screenshot')))
def drag(x,y,u,v):
    mv=lambda x,y,d=80: {"type":"pointerMove","duration":d,"x":int(x),"y":int(y),"origin":"viewport"}
    call('POST',S+'/actions',{"actions":[{"type":"pointer","id":"m","parameters":{"pointerType":"mouse"},"actions":[mv(x,y,0),{"type":"pointerDown","button":0},mv((x+u)/2,(y+v)/2),mv(u,v),{"type":"pointerUp","button":0}]}]}); time.sleep(.3)
box=lambda sel: js('const r=document.querySelector(arguments[0])?.getBoundingClientRect(); return r&&[r.x,r.y,r.width,r.height]',sel)
def node(id):
    e=call('POST',S+'/element',{"using":"css selector","value":f'.react-flow__node[data-id="{id}"]'}); call('POST',S+f'/element/{list(e.values())[0]}/click',{}); time.sleep(.45)
h1=lambda: js('return document.querySelector("main h1")?.innerText ?? ""')
count=lambda: js('return document.querySelectorAll(".react-flow__node").length')
fit=lambda: (js('document.querySelector(".react-flow__controls-fitview")?.click()'),time.sleep(.4))
try:
    time.sleep(.8); start(); snap('start')
    seen=[]
    for m in ('Monitor','Projects','History','Integrations','Settings'): go(m); seen.append(h1())
    check(seen==['Monitor','A','History','Integrations','Settings'],'five modules and the settings open: '+', '.join(seen))
    go('Monitor'); check('No run yet' in text() and 'Nothing is running' in text(),'an empty monitor says so')
    openp('Déploiement'); fit(); run(); status('FAILED'); node('tests'); fit()
    check(js('return !!document.querySelector("aside h2") && document.querySelector("section[aria-label=\\"Run output\\"]").innerText.includes("ligne 3")'),'the settings of a step and its output are visible together'); snap('together')
    a,b=box('aside'),box('section[aria-label="Run output"]')
    drag(a[0],a[1]+200,a[0]-120,a[1]+200); drag(b[0]+200,b[1],b[0]+200,b[1]-90); a2,b2=box('aside'),box('section[aria-label="Run output"]')
    check(abs(a2[2]-a[2]-120)<3 and abs(b2[3]-b[3]-90)<3,f'both are resized with the mouse: {a[2]:.0f} to {a2[2]:.0f}, {b[3]:.0f} to {b2[3]:.0f}'); snap('resized')
    js('document.querySelector("aside [role=separator]").focus()'); keys('left'); check(abs(box('aside')[2]-a2[2]-24)<2,'and with the arrows')
    n=count(); go('Monitor'); wait(lambda:'stopped at “tests”' in text(),'failure listed'); check('Déploiement' in text(),'the monitor shows what stopped, and where'); snap('monitor-failed')
    keys('delete'); check(count()==n,'Delete on another page leaves the hidden canvas alone')
    (A/'ok').write_text(''); click('Resume'); wait(lambda:'no pipeline is stopped by a problem' in text(),'repaired'); time.sleep(.6); check(rd('fait')=='mis\n','it is resumed from there, and leaves the list')
    openp('Porte'); run(); wait(lambda:'Approval required for' in text(),'approval'); go('Projects'); check(js('return document.querySelector("nav [aria-label*=\\"waiting for your answer\\"]")?.innerText')=='1','a question is signalled from any page')
    go('Monitor'); check('Waiting for your answer' in text() and 'valider' in text(),'the monitor shows it'); snap('monitor-waiting'); click('Approve'); wait(lambda: rd('porte')=='suite\n','approved from the monitor'); check(True,'and answers it')
    openp('Large'); keys('esc'); keys('esc'); fit(); node('n5'); seen=lambda: (lambda n,c,t: (n[0]>=t and n[0]+n[2]<=c[0]+c[2]+1,t,n[0]))(box('.react-flow__node[data-id="n5"]'),box('.react-flow'),js('return document.querySelector("[title*=\\"Drag to add\\"]").parentElement.parentElement.getBoundingClientRect().right'))
    try: wait(lambda: seen()[0],'moved into view',3) # the canvas glides to it
    except SystemExit: pass
    ok_,tool,x=seen(); p=box('.react-flow__minimap'); check(ok_,f'the selected step stays visible, beside the palette, when its settings open: {tool:.0f} <= {x:.0f}'); snap('large')
    go('Monitor'); key('k'); time.sleep(.3); snap('palette'); js('0'); keys(*'deploiem'); check(js('return document.querySelectorAll("[role=option]").length')==1,'the palette finds a pipeline without its accents'); keys('enter'); wait(lambda: js('return document.querySelector("span.max-w-\\\\[200px\\\\]")?.innerText')=='Déploiement' and not h1(),'opened from the palette'); check(True,'and opens it in the studio')
    key('k'); time.sleep(.2); keys(*'history'); keys('enter'); check(h1()=='History','it goes to a page too'); check(all(x in text() for x in ('Déploiement','Porte','resumed')),'the history lists the runs'); snap('history')
    click('Usage'); time.sleep(.6); snap('usage')
    go('Projects'); snap('projects'); click('autre-projet',False); wait(lambda: 'autre-projet' in js('return document.querySelector(`button[aria-label^="Project:"]`).innerText'),'other project'); go('Monitor'); time.sleep(.5)
    check('No run yet' in text() and 'Déploiement' not in text(),'another project has its own history and monitor')
    go('Collapse'); check(box('nav')[2]<60,'the sidebar folds'); snap('folded')
    try: call('DELETE',S)
    except Exception: pass
    time.sleep(.6); start(); check(box('nav')[2]<60,'and stays so after a restart'); openp('Large'); node('n1'); check(abs(box('aside')[2]-a2[2]-24)<2,'as well as the size of the panels')
    call('POST',S+'/window/rect',{"width":900,"height":600}); time.sleep(.5); js('[...document.querySelectorAll("button")].find(b=>b.innerText==="Output").click()'); time.sleep(.4); c=box('.react-flow'); check(c[2]>200 and c[3]>100,f'in the smallest window the canvas keeps {c[2]:.0f} x {c[3]:.0f}'); snap('small'); check(js('const p=document.querySelector("[title*=\\"Drag to add\\"]").parentElement.parentElement.getBoundingClientRect(), a=document.querySelector(".react-flow").getBoundingClientRect(); return p.top>=a.top && getComputedStyle(document.querySelector(".react-flow__minimap")).display==="none"'),'and there the palette is whole, without the map')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
