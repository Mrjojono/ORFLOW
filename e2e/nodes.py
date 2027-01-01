"""Every kind of step comes from the engine: palette, settings, canvas, run."""
import os
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Attente',[('a','shell','echo avant >> trace')],[],2)
mk('Boucle',[('l','loop','x\\ny\\nz',{"children":["c"],"max_iterations":2}),('c','shell','echo $LOOP_ITEM >> items')],[],2)
mk('Futur',[('f','from-the-future','garde moi',{"config":{"x":1}})],[],2)
mk('Variable',[('w','wait','',{"config":{"seconds":"$PAUSE"}})],[],2)
seed(A)
""",1).replace("4777","4888")
exec(src,globals())
read=lambda n: json.loads(pf(n).read_text())
def snap(n): open(E2E+f'views/nodes-{n}.png','wb').write(base64.b64decode(call('GET',S+'/screenshot')))
def node(name):
    e=call('POST',S+'/execute/sync',{"script":'return [...document.querySelectorAll(".react-flow__node")].find(n=>n.textContent.includes(arguments[0]))',"args":[name]})
    call('POST',S+f'/element/{list(e.values())[0]}/click',{}); time.sleep(.4)
aside=lambda: js('return document.querySelector("aside")?.innerText ?? ""')
def fill(label,v):
    e=call('POST',S+'/execute/sync',{"script":'const l=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()===arguments[0]); return document.getElementById(l.htmlFor)',"args":[label]})
    p=S+f'/element/{list(e.values())[0]}'; call('POST',p+'/value',{"text":"\ue009a\ue000\ue017"}); call('POST',p+'/value',{"text":v}); time.sleep(.2)
fit=lambda: (js('document.querySelector(".react-flow__controls-fitview")?.click()'),time.sleep(.4))
saved=lambda n,f,what: wait(lambda: f(read(n)),what)
try:
    time.sleep(.8); start(); openp('Attente')
    labels=js('return [...document.querySelectorAll("[draggable=true]")].map(e=>e.title.replace(", or click",""))')
    check('Drag to add Wait' in labels and len(labels)==11,f'the palette lists what the engine offers: {len(labels)} simple ones')
    click('Advanced'); time.sleep(.3)
    labels=js('return [...document.querySelectorAll("[draggable=true]")].map(e=>e.title.replace("Drag to add ","").replace(", or click",""))'); check(len(labels)==14,'and all of them in advanced mode: '+', '.join(labels))
    js('''const t=document.querySelector(".react-flow"), r=t.getBoundingClientRect(), d=new DataTransfer(); d.setData("application/agentflow-node","wait");
      const item=document.querySelector('[title^="Drag to add Wait"]'); item.dispatchEvent(new DragEvent("dragstart",{bubbles:true,dataTransfer:d}));
      t.dispatchEvent(new DragEvent("drop",{bubbles:true,cancelable:true,dataTransfer:d,clientX:r.x+500,clientY:r.y+500}))''')
    wait(lambda:'unsaved' in text(),'dropped'); fit(); node('Wait'); wait(lambda:'Seconds' in aside(),'settings of the new step'); snap('wait-empty')
    run_blocked='"Seconds" is empty'
    key('r'); wait(lambda: run_blocked in text(),'explained'); check(True,'a missing setting is explained before the run')
    fill('Seconds','1'); fill('Name','Pause'); key('s'); saved('Attente',lambda p: any(n.get('config')=={"seconds":1} and n['name']=='Pause' for n in p['nodes']),'saved')
    check(True,'its setting is saved as a number'); fit(); check('Seconds: 1' in text(),'the canvas shows it'); snap('wait')
    t=time.time(); run(); status('SUCCESS'); check(time.time()-t>=1,f'the run waited: {time.time()-t:.1f}s'); check('Waiting 1s' in text(),'and says so'); snap('wait-run')
    openp('Boucle'); node('l'); a=aside()
    check(all(x in a for x in ('Items to repeat for','Steps to repeat','Items are separated by','At most','At once','Time limit for each turn')) and 'Retry' not in a,'a loop has its own settings, without a useless retry'); snap('loop')
    fill('At most','3'); key('s'); saved('Boucle',lambda p:p['nodes'][0].get('max_iterations')==3,'loop saved'); l=read('Boucle')['nodes'][0]
    check(l['children']==['c'] and l['instructions']=='x\ny\nz' and not l.get('loop_separator') and not l.get('config'),'changing one setting leaves the others as they were')
    run(); status('SUCCESS'); check(rd('items').split()==['x','y','z'],'the loop follows it')
    openp('Futur'); before=read('Futur')['nodes'][0]; node('f'); check('does not know this kind of step' in aside(),'an unknown type is shown, not a blank page'); snap('unknown')
    fill('Name','renomme'); key('s'); saved('Futur',lambda p:p['nodes'][0]['name']=='renomme','future saved'); after=read('Futur')['nodes'][0]
    check(after['config']==before['config'] and after['instructions']==before['instructions'],'its settings survive a save')
    key('r'); wait(lambda:'does not know the step type' in text(),'refused'); check(True,'and it is refused before the run')
    openp('Variable'); node('w'); check(js('return [...document.querySelectorAll("aside input")].map(i=>i.value)').count('$PAUSE')==1,'a variable in a number setting stays visible')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
