"""Conditions, merging, loops with a condition, called pipelines with values, comments: made with the mouse, then run."""
import os
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
yes=[{"id":"b1","name":"Bug","rules":[{"value":"{output.lire}","test":"contains","with":"bug"}]}]
mk('Tri',[('lire','shell','cat message'),('choix','condition','',{"config":{"branches":yes}}),('corriger','shell','echo corrige'),('noter','shell','echo note'),('fusion','merge',''),('dire','shell','echo "{output.fusion}" > dit')],
  [('lire','choix'),('corriger','fusion'),('noter','fusion'),('fusion','dire')],4)
p=json.loads(pf('Tri').read_text())
for n,(x,y) in zip(p['nodes'],[(0,100),(270,80),(540,0),(540,160),(810,80),(810,200)]): n['position']={"x":x,"y":y}
p['edges'].append({"id":"b1","from":"choix","to":"corriger","output":"b1"}); pf('Tri').write_text(json.dumps(p))
mk('Repeter',[('l','loop','',{"children":["essai"]}),('essai','shell','echo x >> essais; test $(wc -l < essais) -ge 3 && echo OK || echo non')],[],4)
mk('Saluer',[('faire','shell','echo "bonjour $qui"')],[],4)
p=json.loads(pf('Saluer').read_text()); p['id']='saluer-id'; p['variables']={'qui':'personne'}; pf('Saluer').write_text(json.dumps(p))
mk('Appeler',[('nom','shell','echo Ana'),('appel','sub-pipeline','',{"pipeline_ref":"saluer-id"}),('ecrire','shell','echo "{output.appel}" > salut')],[('nom','appel'),('appel','ecrire')],4)
mk('Relire',[('brouillon','shell','echo "[{output.avis}]" >> brouillons'),('avis','approval-gate','Le texte est-il bon ?',{"timeout":600})],[('brouillon','avis'),('avis','brouillon','failure')],4)
(A/'message').write_text('un BUG'); seed(A)
""",1).replace("4777","4222")
exec(src,globals())
read=lambda n: json.loads(pf(n).read_text())
def snap(n): open(E2E+f'views/logic-{n}.png','wb').write(base64.b64decode(call('GET',S+'/screenshot')))
aside=lambda: js('return document.querySelector("aside")?.innerText ?? ""')
def elem(s,*a): return list(wait(lambda: call('POST',S+'/execute/sync',{"script":s,"args":list(a)}),f'element {a}').values())[0]
def node(i): js('document.querySelector(`.react-flow__node[data-id="${arguments[0]}"]`)'+'.click()',i); time.sleep(.4)
def pick(label,option):
    wait(lambda: js('const b=[...document.querySelectorAll("aside [aria-label]")].find(b=>b.getAttribute("aria-label")===arguments[0]) ?? document.getElementById([...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()===arguments[0])?.htmlFor); if(!b) return false; b.scrollIntoView({block:"center"}); press(b); return true',label),'select '+label)
    wait(lambda: js('const o=[...document.querySelectorAll("[role=option]")].find(o=>o.innerText.trim()===arguments[0]); if(!o) return false; const e=new PointerEvent("pointerup",{bubbles:true,pointerType:"mouse"}); o.dispatchEvent(new PointerEvent("pointermove",{bubbles:true,pointerType:"mouse"})); o.dispatchEvent(e); o.click(); return true',option),'option '+option); time.sleep(.3)
def typed(label,v):
    p=S+'/element/'+elem('return document.querySelector(`[aria-label="${arguments[0]}"]`)',label); call('POST',p+'/value',{"text":"\ue009a\ue000\ue017"}); call('POST',p+'/value',{"text":v}); time.sleep(.2)
fit=lambda: (js('document.querySelector(".react-flow__controls-fitview")?.click()'),time.sleep(.5))
def near(): fit(); [ (js('document.querySelector(".react-flow__controls-zoomin").click()'),time.sleep(.3)) for _ in range(2) ]
def spot(n,h): return js('const r=document.querySelector(`.react-flow__node[data-id="${arguments[0]}"] [data-handleid="${arguments[1]}"]`).getBoundingClientRect(); return [Math.round(r.x+r.width/2),Math.round(r.y+r.height/2)]',n,h)
def drag(a,ha,b,hb='left'):
    (x,y),(u,v)=spot(a,ha),spot(b,hb); mv=lambda x,y,d=60: {"type":"pointerMove","duration":d,"x":x,"y":y,"origin":"viewport"}
    call('POST',S+'/actions',{"actions":[{"type":"pointer","id":"m","parameters":{"pointerType":"mouse"},"actions":[mv(x,y,0),{"type":"pointerDown","button":0},mv((x+u)//2,(y+v)//2+20),mv(u,v+2),mv(u,v),{"type":"pointerUp","button":0}]}]}); time.sleep(.4)
def saved(n,f,what):
    key('s'); v=wait(lambda: f(read(n)),what); return read(n) if v is True else v
def states(): return js('return Object.fromEntries([...document.querySelectorAll(".react-flow__node")].map(n=>[n.dataset.id,n.querySelector(".sr-only")?.innerText]))')
aligned=lambda: js('''return [...document.querySelectorAll(".react-flow__node[data-id=choix] [data-handleid^='out:']")].map(h=>{const r=h.getBoundingClientRect(); const y=r.y+r.height/2; return document.elementsFromPoint(r.x-30,y).map(e=>e.innerText?.trim()).find(Boolean)})''')
try:
    time.sleep(.8); start(); openp('Tri'); fit()
    check(js('return [...document.querySelectorAll(".react-flow__node[data-id=choix] .border-t")].map(e=>e.innerText.trim())')==['Bug','Otherwise'],'a condition shows its ways out')
    drag('choix','out:else','noter'); e=saved('Tri',lambda p:[e for e in p['edges'] if e['to']=='noter' and e.get('output')=='else'],'link of a branch'); check('condition' not in e[0],'a link is drawn from a branch with the mouse')
    node('choix'); snap('panel'); click('Add a branch'); typed('Name of branch 2','Idée'); typed('Idée, condition 1: compared with','idée')
    p=saved('Tri',lambda p: len(p['nodes'][1]['config']['branches'])==2,'branch saved'); b=p['nodes'][1]['config']['branches'][1]
    check(b['name']=='Idée' and b['rules'][0]=={'value':'{output.lire}','test':'is','with':'idée'},'a branch is added, looking at the same result')
    pick('Idée, condition 1: test','contains'); pick('Idée, condition 1: value','lire'); near(); drag('choix','out:'+b['id'],'noter')
    p=saved('Tri',lambda p: sum(e['from']=='choix' for e in p['edges'])==3,'second link'); check(p['nodes'][1]['config']['branches'][1]['rules'][0]['test']=='contains','two branches can lead to the same step'); snap('branches')
    js('document.querySelector(".react-flow__pane").click()'); run(); status('SUCCESS'); st=states(); check(st['corriger']=='Success' and st['noter']=='Skipped' and rd('dit')=='corrige\n','only the right branch runs, and its result goes on')
    check(js('return document.querySelector("[aria-label=Taken]").parentElement.innerText.trim()')=='Bug','the canvas shows which one was taken'); fit(); snap('taken')
    (A/'message').write_text('une idée'); run(); wait(lambda: rd('dit')=='note\n','other branch'); check(True,'another message takes another branch')
    node('choix'); js('press(document.querySelector(`[aria-label="Remove branch Idée"]`))'); time.sleep(.6)
    p=saved('Tri',lambda p: len(p['nodes'][1]['config']['branches'])==1,'branch removed'); check(sum(e['from']=='choix' for e in p['edges'])==2,'a removed branch takes its links with it')
    key('z'); time.sleep(.3); saved('Tri',lambda p: len(p['nodes'][1]['config']['branches'])==2 and sum(e['from']=='choix' for e in p['edges'])==3,'undone'); check(True,'and one undo brings both back')
    openp('Repeter'); node('l'); check('Items to repeat for' in aside(),'a loop starts with a list'); pick('Repeat','As long as a condition is true'); check('Items to repeat for' not in aside() and 'Repeat as long as' in aside(),'its settings follow the way it repeats')
    pick('Repeat as long as, condition 1: value','essai'); pick('Repeat as long as, condition 1: test','is not'); typed('Repeat as long as, condition 1: compared with','ok'); snap('loop')
    p=saved('Repeter',lambda p: p['nodes'][0].get('config',{}).get('while'),'loop saved'); run(); status('SUCCESS'); check(rd('essais').count('x')==3 and '3 turns' in text(),'it repeats until the condition is no longer true')
    openp('Saluer'); js('document.querySelector(".react-flow__pane").click()'); click('Variables'); wait(lambda:'Results' in aside(),'pipeline settings'); click('Add a result'); pick('Result result','faire'); snap('returns')
    saved('Saluer',lambda p: p.get('returns')=={'result':'{output.faire}'},'result saved'); check(True,'a pipeline says what it gives back')
    openp('Appeler'); node('appel'); wait(lambda:'qui' in aside(),'variables'); check('Usual value (personne)' in aside(),'the step asks for the variables of the pipeline it calls'); pick('Value of qui','nom'); snap('values')
    saved('Appeler',lambda p: p['nodes'][1].get('config')=={'inputs':{'qui':'{output.nom}'}},'value saved'); run(); status('SUCCESS'); check(rd('salut')=='bonjour Ana\n','the value goes in, the result comes out: '+rd('salut'))
    openp('Relire'); run(); wait(lambda:'Le texte est-il bon' in text() and 'Without an answer by' in text(),'question'); check('rejected' in text(),'an approval shows what to check, and until when')
    typed('Comment for avis','trop long'); snap('comment'); click('Reject'); wait(lambda:'[trop long]' in rd('brouillons'),'comment given'); check(True,'the comment of a rejection reaches the step that tries again')
    wait(lambda:'Approval required' in text(),'asked again'); click('Approve'); time.sleep(.5); check('Approval required' not in text(),'approved the second time')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
