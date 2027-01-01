"""Links drawn with the mouse, and files from other versions."""
import os
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Liens',[('a','shell','echo a >> trace'),('b','shell','echo b >> trace'),('g','parallel','',{"children":["x"]}),('x','shell','echo x >> trace')],[('a','b')],2)
mk('Plus tard',[('s','shell','$cmd')],[],1)
p=json.loads(pf('Plus tard').read_text()); p['variables']={'cmd':'echo un && echo deux'}; pf('Plus tard').write_text(json.dumps(p))
mk('Futur',[('f','shell','echo f >> futur')],[],99)
p=json.loads(pf('Futur').read_text()); p['nouveau']=[1,2]; pf('Futur').write_text(json.dumps(p))
seed(A)
""",1).replace("4777","4999")
exec(src,globals())
read=lambda n: json.loads(pf(n).read_text())
def snap(n): open(E2E+f'views/links-{n}.png','wb').write(base64.b64decode(call('GET',S+'/screenshot')))
def spot(name,side):
    return js('''const n=[...document.querySelectorAll('.react-flow__node')].find(n=>n.dataset.id===arguments[0]);
      const r=n.querySelector(`[data-handleid="${arguments[1]}"]`).getBoundingClientRect(); return [Math.round(r.x+r.width/2),Math.round(r.y+r.height/2)]''',name,side)
def drag(a,b,sa='right',sb='left'):
    (x,y),(u,v)=spot(a,sa),spot(b,sb)
    mv=lambda x,y,d=60: {"type":"pointerMove","duration":d,"x":x,"y":y,"origin":"viewport"}
    call('POST',S+'/actions',{"actions":[{"type":"pointer","id":"m","parameters":{"pointerType":"mouse"},"actions":[mv(x,y,0),{"type":"pointerDown","button":0},mv((x+u)//2,(y+v)//2+20),mv(u,v+2),mv(u,v),{"type":"pointerUp","button":0}]}]}); time.sleep(.4)
def edges():
    key('s'); time.sleep(.7); return [(e['from'],e['to'],e.get('condition')) for e in read('Liens')['edges']]
try:
    time.sleep(.8); start(); openp('Liens'); js('document.querySelector(".react-flow__controls-fitview")?.click()'); time.sleep(.5)
    drag('b','g'); check(('b','g',None) in edges(),'a normal link is drawn with the mouse')
    drag('b','a'); check(('b','a','failure') in edges(),'a link that goes back retries after a failure'); check('goes back' in text(),'and says so'); snap('back')
    n=len(edges()); drag('a','b'); check(len(edges())==n and 'already linked' in text(),'a second identical link is refused and explained')
    drag('b','b'); check(len(edges())==n and 'cannot follow itself' in text(),'a step cannot follow itself'); snap('refused')
    run(); status('SUCCESS'); check(sorted(rd('trace').split())==['a','b','x'],'the pipeline still runs, each step once')
    openp('Plus tard'); wait(lambda:'Commands made from variables' in dialog(),'question'); snap('question'); click('Not now'); time.sleep(.3)
    js('document.querySelector(".react-flow__node").click()'); time.sleep(.4)
    e=call('POST',S+'/execute/sync',{"script":'const l=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()==="Name"); return document.getElementById(l.htmlFor)',"args":[]})
    call('POST',S+f'/element/{list(e.values())[0]}/value',{"text":"2"}); key('s'); wait(lambda: read('Plus tard')['nodes'][0]['name']!='s','saved')
    p=read('Plus tard'); check(p['format']==1 and p['nodes'][0]['instructions']=='$cmd','"Not now" is respected by a save')
    openp('Liens'); openp('Plus tard'); wait(lambda:'Commands made from variables' in dialog(),'asked again'); click('Update these steps'); time.sleep(.3); key('s'); wait(lambda: read('Plus tard')['format']==7,'converted')
    check(read('Plus tard')['nodes'][0]['instructions']=='eval "$cmd"','the question comes back, and its answer is saved')
    before=pf('Futur').read_text(); openp('Futur'); wait(lambda:'newer version' in text(),'announced'); check(True,'a file from a newer version is announced'); snap('newer')
    js('document.querySelector(".react-flow__node").click()'); time.sleep(.4)
    e=call('POST',S+'/execute/sync',{"script":'const l=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()==="Name"); return document.getElementById(l.htmlFor)',"args":[]})
    call('POST',S+f'/element/{list(e.values())[0]}/value',{"text":"2"}); key('s'); time.sleep(1)
    check(pf('Futur').read_text()==before,'it is never overwritten'); check('unsaved' in text(),'and the change is not said to be saved')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
