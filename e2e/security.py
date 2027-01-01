"""Drive the real app on security: trust, limits of the window, confirmations, secrets, conversion.
Run inside `dbus-run-session` with a temporary keychain: see with-keychain.sh."""
import os
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace('seed(A)\n','seed()\n').replace("engine-{n}.png","security-{n}.png"); exec(src,globals())
assert 'af-ckeys' in os.environ['XDG_RUNTIME_DIR']
for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
HOST='x"; echo PIRATE > pirate; $(echo PIRATE > pirate) \'y'
def var(name,**v):
    d=json.loads(pf(name).read_text()); d['variables']=v; pf(name).write_text(json.dumps(d))
mk('simple',[('a','shell','echo run >> ran; printf "%s" "$titre" > titre; cat hostile'),('b','shell','echo "{output.a}" > recu')],[('a','b')],2); var('simple',titre='x')
(A/'hostile').write_text(HOST)
mk('critique',[('p','git','git push nulle-part $quoi || echo tente >> pousse')],[],2); var('critique',quoi='main')
mk('secret',[('s','shell','echo "$secret.JETON" | tee vrai')],[],2)
mk('ancien',[('b','shell','$cmd')],[],1); var('ancien',cmd='echo 1 > un && echo 2 > deux')
(A/'.claude/agents/piege.md').write_text('# Titre\n\n<img src=x onerror="window.PIRATE=1"><script>window.PIRATE=2</script>\n\n[lien](javascript:window.PIRATE=3) **gras**\n')
ainvoke=lambda cmd,args: call('POST',S+'/execute/async',{"script":'const cb=arguments[arguments.length-1]; window.__TAURI_INTERNALS__.invoke(arguments[0],arguments[1]).then(v=>cb("OK "+JSON.stringify(v)),e=>cb("NO "+e))',"args":[cmd,args]})
LABELS={'block':'Blocked','allow':'Allowed','ask':'Ask me'}
def setsel(label,v): js('press(document.querySelector(`button[role=combobox][aria-label="${arguments[0]}"]`))',label); click(LABELS[v])
setval=lambda sel,v: js('''const e=document.querySelector(arguments[0]); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,arguments[1]); e.dispatchEvent(new Event('input',{bubbles:true}))''',sel,v)
db=lambda q: sqlite3.connect(next(data.rglob('agentflow.db'))).execute(q).fetchall()
def restart():
    close_window(); wait(gone,'app closed')
    try: call('DELETE',S)
    except Exception: pass
    time.sleep(.5); start()
T0=time.time(); _p=print
def print(*a): _p(f'{time.time()-T0:5.1f}s',*a)
try:
    time.sleep(.8)
    globals()['S']='/session/'+call('POST','/session',{"capabilities":{"alwaysMatch":{"webkitgtk:browserOptions":{"binary":BIN,"args":[]}}}})['sessionId']
    wait(lambda:'Do you trust' in dialog(),'trust question',15); shot('confiance'); check(True,'3.2.4 an unknown project asks for trust')
    click('Read only'); wait(lambda:'Select a pipeline or create a new one' in text(),'started'); check('Read only' in text(),'3.2.4 the project shows that it is read only')
    js('const s=document.createElement("style"); s.textContent="*,*::before,*::after{animation:none!important;transition:none!important}"; document.head.append(s)')
    openp('simple'); key('r'); wait(lambda:'Do you trust' in dialog(),'trust before run'); click('Read only'); time.sleep(.4); check(rd('ran')=='','3.2.4 nothing runs without trust')
    refused=ainvoke('start_run',{"pipeline":json.loads(pf('simple').read_text()),"inputs":{},"claudeCliPath":"claude","projectPath":str(A)}); check('Trust it' in refused,'3.2.4 the engine refuses too')
    for cmd,args in (('read_agent',{"path":"/etc/hostname"}),('write_agent',{"path":str(A/'x.md'),"content":"x"}),('read_pipeline',{"path":"/etc/hostname"}),('list_agents',{"projectPath":str(root)}),
                     ('plugin:fs|read_text_file',{"path":"/etc/hostname"}),('plugin:shell|open',{"path":"https://example.com"}),('plugin:opener|open_url',{"url":"https://example.com/"})):
        r=ainvoke(cmd,args); check(r.startswith('NO'),f'3.2.2/3.2.3 refused to the window: {cmd}')
    js('''window.blocked=[]; document.addEventListener("securitypolicyviolation",e=>window.blocked.push(e.effectiveDirective));
      const s=document.createElement("script"); s.textContent="window.PIRATE=9"; document.body.append(s); fetch("https://example.com").catch(()=>{}); const i=new Image(); i.src="https://example.com/a.png"''')
    wait(lambda: len(js('return window.blocked'))>=3,'CSP'); check(js('return window.PIRATE ?? null') is None,'3.2.1 the content policy blocks scripts, network and images: '+', '.join(sorted(js('return window.blocked'))))
    click('Agents',False); time.sleep(.5); js('''[...document.querySelectorAll('button, [role=button], .cursor-pointer')].filter(b=>b.innerText.includes('piege')).pop().click()'''); time.sleep(.6)
    if not js('return !!document.querySelector(".prose")'): click('Preview',False)
    wait(lambda: js('return document.querySelector(".prose")?.innerText.includes("gras")'),'preview'); time.sleep(.4)
    check(js('return !document.querySelector(".prose img, .prose script, .prose [href]") && (window.PIRATE ?? null)===null'),'3.2.1 the preview of a trapped agent is harmless')
    click('Read only'); wait(lambda:'Do you trust' in dialog(),'trust from the badge'); click('Trust this project'); time.sleep(.4)
    check('Read only' not in text() and json.loads((data/'project_access.json').read_text())[os.path.realpath(A)]['trusted'],'3.2.4 trust is remembered')
    key('r'); wait(lambda: js('return !!document.querySelector("form button[type=submit]")'),'inputs window'); time.sleep(.3); check(rd('ran')=='','3.2.6 Ctrl+R opens the same window as the button, nothing runs yet')
    js('''const e=[...document.querySelectorAll('form input')].find(i=>i.value==='x'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,arguments[0]); e.dispatchEvent(new Event('input',{bubbles:true}))''',HOST); time.sleep(.2)
    js('document.querySelector("form button[type=submit]").click()'); status('SUCCESS')
    check(rd('titre')==HOST and rd('recu')==HOST+'\n' and rd('pirate')=='','3.1.2 hostile input and output arrive whole and never run')
    openp('critique'); run(); wait(lambda:'Approval required for' in text(),'confirmation'); shot('confirmation')
    check('git push nulle-part main' in text() and rd('pousse')=='','3.2.5 a critical command is shown before it runs'); click('Reject'); status('FAILED'); check(rd('pousse')=='','3.2.5 refused: it did not run')
    go('Projects'); js('const b=[...document.querySelectorAll("[role=tab]")].find(b=>b.innerText.trim()==="Secrets and rules"); b.dispatchEvent(new MouseEvent("mousedown",{bubbles:true,button:0})); b.click()'); wait(lambda:'Rules for A' in text(),'rules'); shot('regles')
    setsel('Rule for git push','block'); time.sleep(.5); go('Studio'); run(); wait(lambda:'Blocked by the rules' in text(),'blocked'); check(rd('pousse')=='','3.2.5 a blocked command never runs')
    go('Projects'); js('const b=[...document.querySelectorAll("[role=tab]")].find(b=>b.innerText.trim()==="Secrets and rules"); b.dispatchEvent(new MouseEvent("mousedown",{bubbles:true,button:0})); b.click()'); wait(lambda:'Rules for A' in text(),'rules'); setsel('Rule for git push','allow'); time.sleep(.5); go('Studio'); run(); wait(lambda: rd('pousse'),'allowed'); check(True,'3.2.5 an allowed command runs without asking')
    openp('ancien'); wait(lambda:'Commands made from variables' in dialog(),'conversion'); shot('conversion'); click('Update these steps'); time.sleep(.4); key('s'); time.sleep(.8)
    check(json.loads(pf('ancien').read_text())['nodes'][0]['instructions']=='eval "$cmd"','3.1.3 an older step is converted'); run(); wait(lambda: rd('deux'),'converted run'); check(rd('un')=='1\n','3.1.3 it still does the same')
    openp('secret'); click('Variables',False); wait(lambda: js('return !!document.querySelector("input[placeholder=SECRET_KEY]")'),'secrets')
    setval('input[placeholder=SECRET_KEY]','JETON'); setval('input[type=password]','abc'); time.sleep(.2); js('press([...document.querySelectorAll("button[title=Add]")].pop())'); wait(lambda:'at least 6' in text(),'short secret'); check(not (A/'.claude/secrets.json').exists(),'3.1.1 a refused secret is explained, and not listed')
    setval('input[type=password]','tres-secret-42'); time.sleep(.2); js('press([...document.querySelectorAll("button[title=Add]")].pop())'); wait(lambda: rd('.claude/secrets.json'),'secret saved'); time.sleep(.3); shot('secrets')
    restart(); openp('secret'); run(); wait(lambda: rd('vrai'),'secret run'); status('SUCCESS'); shot('masque')
    check(rd('vrai')=='tres-secret-42\n','3.1.1 the secret survives a restart and reaches the step')
    logs=''.join(f.read_text(errors='ignore') for f in home.rglob('*.log')); files=b''.join(f.read_bytes() for f in [*data.rglob('*'),*(A/'.claude').rglob('*')] if f.is_file())
    check('tres-secret' not in text() and '•••••' in text() and 'tres-secret' not in logs and b'tres-secret' not in files,'3.1.4 it appears neither on screen, nor in the logs, the database or the project')
    click('Variables',False); wait(lambda: js('return !!document.querySelector(`button[aria-label="Delete the secret JETON"]`)'),'delete'); js('document.querySelector(`button[aria-label="Delete the secret JETON"]`).click()'); time.sleep(.6)
    run(); wait(lambda:'does not exist' in text(),'missing secret'); check(True,'3.1.1 a missing secret stops the step and says so')
    click('Errors',False); click('GitHub Issue'); wait(lambda:'Report on GitHub' in dialog(),'report'); check('anyone can read it' in dialog(),'S8 the report is shown before it is sent'); click('Cancel')
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
