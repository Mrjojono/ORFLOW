"""The canvas: several steps at once, undo, settings without a button, keyboard, large pipelines."""
import os
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Petit',[('a','shell','echo a'),('b','shell','echo {output.a}'),('c','shell','echo c')],[('a','b'),('b','c')],2)
W=16
mk('Grand',[(f'n{i}','shell','sleep 0.2; echo ok') for i in range(300)],[(f'n{i-W}',f'n{i}') for i in range(W,300)],2)
mk('Groupe',[('l','loop','x',{"children":["g","d"]}),('g','shell','echo g'),('d','shell','echo d')],[],2)
p=json.loads(pf('Groupe').read_text())
for n,x,y in zip(p['nodes'],(600,0,1200),(0,200,200)): n['position']={'x':x,'y':y}
pf('Groupe').write_text(json.dumps(p))
seed(A)
""",1)
exec(src,globals())
read=lambda n: json.loads(pf(n).read_text())
K=dict(esc='\ue00c',enter='\ue007',right='\ue014',down='\ue015',delete='\ue017')
CTRL='\ue009'
def keys(*ks): call('POST',S+'/actions',{"actions":[{"type":"key","id":"k","actions":[x for k in ks for x in ({"type":"keyDown","value":K.get(k,k)},{"type":"keyUp","value":K.get(k,k)})]}]}); time.sleep(.25)
def snap(n): open(E2E+f'views/canvas-{n}.png','wb').write(base64.b64decode(call('GET',S+'/screenshot')))
box=lambda sel: js('const r=document.querySelector(arguments[0])?.getBoundingClientRect(); return r&&[r.x,r.y,r.width,r.height]',sel)
of=lambda id: f'.react-flow__node[data-id="{id}"]'
mid=lambda id: (lambda b:(b[0]+b[2]/2,b[1]+b[3]/2))(box(of(id)))
def mouse(x,y,u=None,v=None,ctrl=False):
    mv=lambda x,y,d=80: {"type":"pointerMove","duration":d,"x":int(x),"y":int(y),"origin":"viewport"}
    acts=[mv(x,y,0),{"type":"pointerDown","button":0}]+([mv((x+u)/2,(y+v)/2),mv(u,v)] if u is not None else [])+[{"type":"pointerUp","button":0}]
    p=[{"type":"pointer","id":"m","parameters":{"pointerType":"mouse"},"actions":acts}]
    if ctrl: p.append({"type":"key","id":"k","actions":[{"type":"keyDown","value":CTRL},{"type":"pause","duration":150}]+[{"type":"pause"}]*len(acts)+[{"type":"keyUp","value":CTRL}]})
    if ctrl: p[0]["actions"]=[{"type":"pause"},{"type":"pause","duration":150}]+acts
    call('POST',S+'/actions',{"actions":p}); time.sleep(.35)
count=lambda: js('return document.querySelectorAll(".react-flow__node").length')
chosen=lambda: js('return [...document.querySelectorAll(".react-flow__node.selected")].map(n=>n.dataset.id)')
aside=lambda: js('return document.querySelector("aside")?.innerText ?? ""')
fit=lambda: (js('document.querySelector(".react-flow__controls-fitview")?.click()'),time.sleep(.5))
def field(label): return list(call('POST',S+'/execute/sync',{"script":'const l=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()===arguments[0]); return document.getElementById(l.htmlFor)',"args":[label]}).values())[0]
value=lambda label: js('const l=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()===arguments[0]); return document.getElementById(l.htmlFor).value',label)
send=lambda label,t: call('POST',S+f'/element/{field(label)}/value',{"text":t})
places=lambda n,*ids: [tuple(x['position'].values()) for i in ids for x in read(n)['nodes'] if x['id']==i]
def save(): key('s'); time.sleep(.6)
try:
    time.sleep(.8); start(); openp('Petit'); click('Advanced'); fit()
    js('window.errs=[]; for(const k of ["error","warn"]){const o=console[k]; console[k]=(...a)=>{window.errs.push(a.map(String).join(" ").slice(0,200)); o(...a)}}')
    mouse(*mid('a')); send('Name',' neuf'); time.sleep(.7)
    check('a neuf' in js(f'return document.querySelector(arguments[0]).innerText',of('a')) and 'Apply' not in aside(),'a setting is applied by itself, without a button'); snap('settings')
    send('Inputs','x, '); time.sleep(.8); check(value('Inputs')=='x, ','what is half typed stays as it is: '+repr(value('Inputs')))
    js('document.activeElement.blur()'); time.sleep(1.1); key('z'); time.sleep(.3); check(value('Inputs')=='' and value('Name')=='a neuf','Ctrl+Z takes it back, in the panel too'); key('z'); time.sleep(.3); check(value('Name')=='a','one Ctrl+Z for a whole word')
    send('Name','!'); save(); check(read('Petit')['nodes'][0]['name']=='a!','saving at once loses nothing')
    keys('esc'); fit(); mouse(*mid('a')); 0 and js('window.mods=[]; for(const t of ["keydown","pointerdown","mousedown","mouseup","click","keyup"]) window.addEventListener(t,e=>window.mods.push(t+":"+(e.key||"")+e.ctrlKey),true)'); mouse(*mid('b'),ctrl=True); check(sorted(chosen())==['a','b'] and '2 steps selected' in aside(),'Ctrl+click selects several steps: '+str(chosen())); snap('several')
    save(); before=places('Petit','a','b','c'); (x,y)=mid('b'); mouse(x,y,x+60,y+90); save(); after=places('Petit','a','b','c'); d=lambda i:(after[i][0]-before[i][0],after[i][1]-before[i][1])
    check(d(0)==d(1)!=(0,0) and d(2)==(0,0),f'they move together and both places are saved: {d(0)} {d(1)}')
    key('z'); time.sleep(.3); save(); check(places('Petit','a','b','c')==before,'Ctrl+Z puts them back')
    check(sorted(chosen())==['a','b'],'they are still selected'); key('c'); key('v'); time.sleep(.3); check(count()==5 and len(chosen())==2 and 'a' not in chosen(),'Ctrl+C, Ctrl+V copies them with their link'); save(); p=read('Petit')
    check(len(p['edges'])==3 and p['nodes'][4]['instructions']=='echo {output.%s}'%p['nodes'][3]['id'],'the copy uses the copy, not the original'); snap('pasted')
    key('a'); keys('delete'); check(count()==0,'Ctrl+A then Delete empties the canvas'); key('z'); time.sleep(.3); check(count()==5,'and a single Ctrl+Z brings everything back'); save(); check(len(read('Petit')['edges'])==3,'links included')
    keys('esc'); keys('esc'); js('document.querySelector(arguments[0]).focus()',of('c')); check(js('return document.activeElement.getAttribute("aria-label")')=='Shell: c','a step has a name for a screen reader'); keys('enter'); time.sleep(.3); check(js('return !!document.querySelector("aside h2")') and value('Name')=='c','Enter opens its settings')
    js('document.querySelector(arguments[0]).focus()',of('c')); save(); a=places('Petit','c'); keys('right','right'); save(); b=places('Petit','c'); check(b[0][0]>a[0][0],f'the arrows move it: {a} to {b}')
    n=count(); js('document.querySelector("[title^=\\"Drag to add Shell\\"]").focus()'); keys('enter'); time.sleep(.3); check(count()==n+1 and len(chosen())==1,'Enter in the palette adds a step')
    r=box(of(chosen()[0])); c=box('.react-flow'); check(c[0]<=r[0] and r[0]+r[2]<=c[0]+c[2] and c[1]<=r[1]<=c[1]+c[3],'in view'); snap('added')
    save(); kept=places('Petit','a','b','c'); openp('Grand'); time.sleep(1.5); fit(); openp('Petit'); time.sleep(.4); save(); check(places('Petit','a','b','c')==kept,'steps are where they were when the pipeline is opened again')
    openp('Grand'); time.sleep(.6); fit(); time.sleep(.5); full=count(); links=js('return document.querySelectorAll(".react-flow__edge-path").length'); snap('large')
    check(full==300 and links==284,f'the whole of a large pipeline is shown: {full} steps and {links} links drawn')
    js('''const p=document.querySelector(".react-flow__pane"), r=p.getBoundingClientRect(); window.steps=[]; let i=0; const f=()=>{const t=performance.now(); p.dispatchEvent(new WheelEvent("wheel",{deltaY:-120,clientX:r.x+r.width/2,clientY:r.y+r.height/2,bubbles:true,cancelable:true})); requestAnimationFrame(()=>setTimeout(()=>{window.steps.push(performance.now()-t); if(++i<24) f()}))}; f()'''); time.sleep(4)
    near=count(); z=js('return document.querySelectorAll(".af-handle").length>0'); med=lambda a: sorted(a)[len(a)//2]; ts=js('return window.steps'); check(near<80 and z,f'from close, only {near} steps are drawn, with their details; zoom {med(ts):.0f} ms per image, at most {max(ts):.0f}'); check(js('return document.querySelectorAll(".react-flow__edge-path").length')>=near-2,'and their links'); snap('near'); fit()
    def smooth(name):
        js("window.halt=false; window.gaps=[]; let last=performance.now(); const f=()=>{const n=performance.now(); window.gaps.push(n-last); last=n; if(!window.halt) requestAnimationFrame(f)}; f()"); time.sleep(.6); idle=js('const g=window.gaps; window.gaps=[]; return g')
        run(); time.sleep(.3)
        if name=='canvas alone': js('document.querySelector("section[aria-label=\\"Run output\\"] button[aria-label*=Close]")?.click()')
        time.sleep(.6); js('window.gaps=[]'); snap('running-'+name.replace(' ','-')); t=time.time(); end=t+40
        while time.time()<end and js('return document.querySelectorAll(".react-flow__node .text-success").length')<300: time.sleep(.4)
        js('window.halt=true'); g=js('return window.gaps.slice(2)'); print(f'      {name}: at rest {med(idle):.0f} ms, during the run {med(g):.0f} ms per image, 95% under {sorted(g)[int(len(g)*.95)]:.0f}, {len(g)} images, {js("return document.querySelectorAll(arguments[0]).length",".react-flow__node .text-success")} done'); return med(g)
    a=smooth('canvas alone'); time.sleep(1); b=smooth('with the output'); check(a<50 and b<100,'the canvas stays smooth while 300 steps run'); fit(); snap('large-run')
    openp('Groupe'); fit(); time.sleep(.3); check(js('return document.querySelectorAll("[data-id^=_synth] .react-flow__edge-path").length')==2,'a loop is linked to its steps')
    js('document.querySelector("section[aria-label=\\"Run output\\"] button[aria-label*=Close]")?.click()'); time.sleep(.3)
    for _ in range(6):
        keys('esc'); fit(); (x,y),(u,v)=mid('g'),mid('l'); w=box(of('l'))[2]
        if x>u-1.3*w: mouse(x,y,max(box('.react-flow')[0]+90,x-w),y)
    keys('esc'); fit(); l,g=box(of('l')),box(of('g')); e=box('[data-id="_synth_l_g"] .react-flow__edge-path')
    check(g[0]+g[2]<l[0] and e and abs(e[0]-g[0]-g[2])<14 and abs(e[0]+e[2]-l[0])<14,f'a step moved to the left of its loop is linked by the left: {e and round(e[0])} to {e and round(e[0]+e[2])}, between {round(g[0]+g[2])} and {round(l[0])}'); snap('group')
    print('     console:',js('return [...new Set(window.errs)]'))
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
