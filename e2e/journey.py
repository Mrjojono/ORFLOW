"""A first day, on a blank machine: nothing saved, no project open. From the welcome screen to a task that is done, then closed and opened again."""
import os
assert 'af-ckeys' in os.environ['XDG_RUNTIME_DIR']
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("A=root/'A'","A=home/'boutique'",1); src=src.replace("seed(A)\n","shutil.rmtree(A); A.mkdir(); (A/'notes.md').write_text('Le panier perd un article.\\n')\n",1).replace("4777","4888").replace("env=env,cwd=A","env=env,cwd=home")
src=src.replace("wait(lambda:'Select a pipeline or create a new one' in text(),'started',15)","wait(lambda: len(text())>40,'started',15)")
src=src.replace("'GDK_BACKEND':'x11'","'GDK_BACKEND':'x11','GDK_SCALE':'1'")
exec(src,globals())
(root/'bin/claude').write_text("""#!/usr/bin/bash
case "$*" in
  --version) echo "2.1.358 (Claude Code)";;
  "auth --help") printf 'Commands:\\n  status [options]  Show it\\n';;
  "auth status --json") echo '{"loggedIn": true}';;
  *) echo "$*" >> ROOT/options; cat >> ROOT/recu; echo '{"type":"result","is_error":false,"result":"Le panier est corrige","total_cost_usd":0.25,"session_id":"s"}';;
esac
""".replace('ROOT',str(root)))
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/journey-'),globals())
main=lambda: js('return [...document.querySelectorAll("main")].pop()?.innerText ?? ""'); box=lambda: js('return document.querySelector("[role=dialog],[role=alertdialog]")?.innerText ?? ""')
def x(*a): return subprocess.run(['xdotool',*a],capture_output=True,text=True,env=env).stdout
def choose_folder(p):
    """The window of the system, with its keyboard."""
    mine=x('search','--onlyvisible','--name','.').split()
    def found(): return [w for w in x('search','--onlyvisible','--name','.').split() if 'Worknest' not in x('getwindowname',w) and x('getwindowname',w).strip()]
    w=wait(found,'system window'); print('      system window:',[x('getwindowname',i).strip() for i in w]); time.sleep(.6)
    there=lambda: x('search','--onlyvisible','--name','Select Folder').split()
    x('windowfocus','--sync',w[-1]); x('mousemove','60','60','click','1'); time.sleep(.7); x('key','ctrl+l'); time.sleep(.3); x('key','ctrl+a'); x('type','--delay','15',str(p)); time.sleep(.5)
    look=lambda n: subprocess.run(['import','-window','root',E2E+f'views/journey-chooser{n}.png'],env=env)
    for k in ('Return','Return','Return'):
        look(k); x('key',k); time.sleep(.6)
        if not there(): return
    x('mousemove','1151','879','click','1'); time.sleep(.6); look('last')
def tab(l): wait(lambda: js('const b=[...document.querySelectorAll("[role=tab]")].find(b=>b.innerText.trim().startsWith(arguments[0])); if(!b) return false; b.dispatchEvent(new MouseEvent("mousedown",{bubbles:true,button:0})); b.click(); return true',l),'tab '+l); time.sleep(.3)
def typein(label,v):
    p=S+'/element/'+elem('return document.getElementById([...document.querySelectorAll("label")].find(l=>l.innerText.trim()===arguments[0])?.htmlFor) ?? document.querySelector(`[aria-label="${arguments[0]}"]`)',label); call('POST',p+'/value',{"text":"\ue009a\ue000\ue017"}); call("POST",p+"/value",{"text":v.replace("\n","\ue007")}); time.sleep(.15)
column=lambda s: js('return [...document.querySelectorAll(`[data-column="${arguments[0]}"] [data-task] > span:first-child`)].map(e=>e.innerText)',s)
def at(title,dy=.5): return js('const c=[...document.querySelectorAll("[data-task]")].find(c=>c.innerText.startsWith(arguments[0])).getBoundingClientRect(); return [Math.round(c.x+c.width/2),Math.round(c.y+c.height*arguments[1])]',title,dy)
card=lambda t: js('press([...document.querySelectorAll("[data-task]")].find(c=>c.innerText.startsWith(arguments[0])))',t) or time.sleep(.4)
def launch(name): click('Run a pipeline'); click(name); wait(lambda: js('return !!document.querySelector("[role=dialog] button[type=submit]")'),'run window'); time.sleep(.2)
submit=lambda: js('document.querySelector("[role=dialog] button[type=submit]").click()')
db=lambda q: sqlite3.connect(next(data.rglob('agentflow.db'))).execute(q).fetchall()
def close_window():
    """The window itself: a tooltip is a window too."""
    size=lambda w: int(x('getwindowgeometry',w).split('Geometry: ')[1].split('x')[0]); subprocess.run(['python3',E2E+'wmclose.py',max(x('search','--onlyvisible','--name','^Worknest$').split(),key=size)])
def dump(t): print('  ---',t,'---\n      ',text().replace('\n',' / ')[:1100])
try:
    time.sleep(.8); start(); dump('first start'); snap('1-welcome')
    check(not A.joinpath('.claude').exists() and 'Create from Scratch' in text(),'a blank machine gets the welcome screen')
    js('[...document.querySelectorAll("button")].find(b=>b.innerText.includes("Create from Scratch")).click()'); choose_folder(A)
    wait(lambda:'Do you trust' in box(),'trust'); snap('2-trust'); check('can run commands on your computer' in box() and not (A/'.claude').exists(),'a folder is chosen with the window of the system; nothing is written before the user trusts it')
    click('Trust this project'); wait(lambda:'No pipelines yet' in text(),'studio'); check((A/'.claude/pipelines').is_dir() and oct(data.stat().st_mode&0o777)=='0o700','then it is ready, and what the app keeps is for this user only'); snap('3-empty')
    # A pipeline, with the mouse
    js('press([...document.querySelectorAll("button")].find(b=>b.innerText.includes("Select")||b.innerText.includes("pipeline")))'); click('New Pipeline'); wait(lambda: js('return !!document.querySelector("input[placeholder=\'Pipeline name...\']")'),'name')
    p=S+'/element/'+elem('return document.querySelector("input[placeholder=\'Pipeline name...\']")'); call('POST',p+'/value',{"text":"Corriger\ue007"}); wait(lambda: pf('corriger').exists() or pf('Corriger').exists(),'created')
    add=lambda l: (js('press(document.querySelector(`[aria-label="Add ${arguments[0]}"]`))',l),time.sleep(.5)); ids=lambda: js('return [...document.querySelectorAll(".react-flow__node")].map(n=>n.dataset.id)')
    print('      ',js('return [...document.querySelectorAll("[aria-label^=\'Add \']")].map(b=>b.getAttribute("aria-label"))'))
    first=js('return [...document.querySelectorAll("[aria-label^=\'Add \']")].map(b=>b.getAttribute("aria-label").slice(4))'); ai=next(l for l in first if 'AI' in l or 'Claude' in l or 'Agent' in l); sh=next(l for l in first if 'ommand' in l or 'Shell' in l)
    add(ai); n1=ids()[0]; add(sh); n2=[i for i in ids() if i!=n1][0]; fit()
    def setting(l,v): p=S+'/element/'+elem('return document.getElementById([...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()===arguments[0])?.htmlFor)',l); call('POST',p+'/value',{"text":"\ue009a\ue000\ue017"}); call('POST',p+'/value',{"text":v}); time.sleep(.3)
    labels=lambda: js('return [...document.querySelectorAll("aside label")].map(l=>l.innerText.trim())')
    node(n1); print('      ',labels()); l1=next(l for l in labels() if 'do' in l.lower() or 'nstruction' in l); setting(l1,'Corrige ce que dit notes.md'); node(n2); print('      ',labels()); l2=next(l for l in labels() if 'ommand' in l); setting(l2,'echo verifie >> fait; test -f ok && echo tout va bien')
    drag(n1,js('return [...document.querySelector(`.react-flow__node[data-id="${arguments[0]}"]`).querySelectorAll("[data-handleid]")].map(h=>h.dataset.handleid).find(h=>h!=="left")',n1),n2); snap('4-pipeline'); key('s'); time.sleep(.8)
    f=next((A/'.claude/pipelines').glob('*.json')); p=json.loads(f.read_text()); check([n['type'] for n in p['nodes']]==['ai-task','shell'] and [(e['from'],e['to']) for e in p['edges']]==[(n1,n2)] and 'notes.md' in p['nodes'][0]['instructions'],'a pipeline is made with the mouse: two steps, linked, saved'); check(p['nodes'][1]['position']['x']>p['nodes'][0]['position']['x']+220 and p['nodes'][1]['position']['y']==p['nodes'][0]['position']['y'],'the second one is on the right of the first')
    # The first run, with the assistant
    key('r'); wait(lambda:'Ready to run' in box(),'run window'); check('Claude CLI' not in box(),'Claude Code was found by itself: nothing to set up'); snap('5-run'); submit(); status('FAILED'); time.sleep(.5); snap('6-failed')
    check('Corrige ce que dit notes.md' in (root/'recu').read_text() and rd('fait')=='verifie\n','the agent works, then the check fails: the run says so')
    (A/'ok').write_text(''); click('Resume'); status('SUCCESS'); time.sleep(.6); check((root/'recu').read_text().count('Corrige ce que')==1 and rd('fait').count('verifie')==2,'once repaired, it goes on from the failed step: the agent is not paid twice'); snap('7-success')
    aside=lambda: js('return [...document.querySelectorAll("aside")].pop()?.innerText ?? ""')
    # Where to look
    go('History'); wait(lambda: js('return document.querySelectorAll("main [data-run]").length')==2,'history'); snap('8-history'); check('$0.25' in main(),'both runs are in the history, with their cost')
    js('press([...document.querySelectorAll("main [data-run] button")].find(b=>b.innerText==="Details"))'); wait(lambda:'Timeline' in aside(),'details'); check(True,'one of them opens in detail')
    go('Integrations'); click('Test',last=False); wait(lambda:'signed in' in main(),'tested'); snap('9-integrations'); check('Version 2.1.358' in main(),'Claude Code can be tested, for free')
    # Daily work
    go('Projects'); tab('Feedback'); typein('What a user said','Le panier se vide quand je paie'); click('Keep it'); click('Make a task'); wait(lambda:'Asked by users' in aside(),'task')
    launch('Corriger') if js('return [...document.querySelectorAll("button")].some(b=>b.innerText.trim()==="Run a pipeline")') else None; submit(); wait(lambda: column('review')==['Le panier se vide quand je paie'],'to check',15); click('Mark as done'); wait(lambda: column('done')==['Le panier se vide quand je paie'],'done'); snap('10-done'); check(True,'what a user said becomes a task, its run is checked, then it is done')
    # Stricter rules
    first=(root/'options').read_text(); check('Bash(git push *)' in first,'Claude is refused git push, which asks by default'); tab('Secrets and rules'); js('press(document.querySelector(`button[role=combobox][aria-label="Every other command"]`))'); click('Ask me'); wait(lambda:'runs no command at all' in main(),'explained'); time.sleep(.5); tab('Tasks')
    js('press([...document.querySelectorAll("[data-task]")][0])') if 'Run a pipeline' not in text() else None; launch('Corriger'); submit(); wait(lambda: len((root/'options').read_text())>len(first),'strict run'); last=(root/'options').read_text()[len(first):].split(); check(last[last.index('--disallowedTools')+1]=='Bash','when everything else asks too, Claude is refused every command')
    go('Monitor'); wait(lambda: js('return [...document.querySelectorAll("main button")].some(b=>b.innerText.trim()==="Approve")'),'the command of the next step asks'); snap('11-approval'); click('Approve'); wait(lambda: rd('fait').count('verifie')==4,'approved'); go('Projects'); tab('Tasks')
    wait(lambda: column('review'),'to check again'); click('Mark as done'); wait(lambda: column('done'),'done again'); check(True,'run again, the task is to check again')
    # Closed, then opened from a menu
    close_window(); wait(gone,'closed')
    try: call('DELETE',S)
    except Exception: pass
    time.sleep(.5); start(); wait(lambda:'Recent Projects' in text(),'welcome again'); click('Recent Projects',False); click('boutique',False); wait(lambda:'Select a pipeline or create a new one' in text(),'project again'); check(not box(),'opened again, the project is among the recent ones, still trusted')
    openp('Corriger'); check(len(ids())==2,'its pipeline is there'); go('History'); wait(lambda: js('return document.querySelectorAll("main [data-run]").length')==4,'history again'); go('Projects'); tab('Tasks'); wait(lambda: column('done')==['Le panier se vide quand je paie'],'task again'); check(True,'with its history and its tasks')
    check(db('pragma integrity_check')==[('ok',)] and subprocess.run(['pgrep','-f',str(root)+'/bin/claude'],capture_output=True).returncode!=0,'the data is sound, and no program was left behind')
    log=next(data.rglob('agentflow.log'),None); bad_=[l for l in log.read_text().split('\n') if '[ERROR]' in l] if log else []; print('      ',bad_[:3]); check(log is not None and not bad_,'no error in the log of the whole day')
except (Exception,SystemExit) as e:
    bad=1; snap('error'); print('FAIL',repr(e)[:700]); print(text()[:900])
    subprocess.run(['import','-window','root',E2E+'views/journey-root.png'],env=env)
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
