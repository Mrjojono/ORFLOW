"""Agents and services of this computer: tested, added, used by an LLM step, turned off, removed.
Everything is fake: a Claude program, the Claude API, a local service. Temporary keychain: see with-keychain.sh."""
import os,threading
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
assert 'af-ckeys' in os.environ['XDG_RUNTIME_DIR']
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Trier',[('tri','llm','Quel genre de message ?',{"config":{"answer":[{"name":"genre"}]}}),('dire','shell','echo "{output.tri.genre}" > dit')],[('tri','dire')],6)
mk('Agent',[('a','ai-task','Fais le travail')],[],6)
FAKE='''#!/usr/bin/bash
case "$*" in
  --version) echo "2.1.358 (Claude Code)";;
  "auth --help") printf 'Commands:\\\\n  status [options]  Show it\\\\n';;
  "auth status --json") test -f ROOT/out && { echo '{"loggedIn": false}'; exit 1; }; echo '{"loggedIn": true, "email": "quelquun@example.com"}';;
  *) cat > /dev/null; echo appel >> ROOT/appels; echo '{"type":"result","result":"ok"}';;
esac
'''.replace('ROOT',str(root))
(root/'claude').write_text(FAKE); (root/'claude').chmod(0o755); seed(A)
""",1).replace("4777","4888")
exec(src,globals())
(root/'bin/claude').write_text(FAKE)
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/providers-'),globals())
got=[]
class Server(BaseHTTPRequestHandler):
    def log_message(self,*a): pass
    def reply(self,code,body,kind='application/json'):
        self.send_response(code); self.send_header('Content-Type',kind); self.send_header('Connection','close'); self.end_headers(); self.wfile.write(body.encode()); self.close_connection=True
    def note(self,body=None): got.append((self.path.split('?')[0],self.headers.get('x-api-key') or self.headers.get('Authorization'),body))
    def do_GET(self):
        self.note()
        if self.path.startswith('/claude/v1/models'):
            m=lambda i: {"type":"model","id":i,"display_name":i,"created_at":"2026-01-01T00:00:00Z","capabilities":None,"deprecated_at":None,"lifecycle":"active","line":"opus","max_input_tokens":1,"max_tokens":1}
            if (root/'bavard').exists(): return self.reply(401,json.dumps({"type":"error","error":{"type":"authentication_error","message":"refused: "+got[-1][1].split()[-1]}}))
            self.reply(200,json.dumps({"data":[m('claude-opus-5-6'),m('claude-haiku-5-5')],"has_more":False,"first_id":"a","last_id":"b"}))
        elif self.path=='/v1/models': self.reply(200,json.dumps({"object":"list","data":[{"id":"qwen3:8b"},{"id":"llama3.2"},{"id":"meta/gros"}]})) if self.headers.get('Authorization')=='Bearer cle-locale-1' else self.reply(401,'{"error":{"message":"wrong key"}}')
        else: self.reply(404,'404 page not found','text/plain')
    def do_POST(self):
        self.note(json.loads(self.rfile.read(int(self.headers.get('Content-Length',0)))))
        ev=[{"choices":[{"delta":{"content":p},"finish_reason":None}]} for p in ('{"genre": "un ','été"}')]+[{"choices":[{"delta":{},"finish_reason":"stop"}]},{"choices":[],"usage":{"prompt_tokens":1200,"completion_tokens":300}}]
        self.reply(200,''.join(f'data: {json.dumps(e)}\n\n' for e in ev)+'data: [DONE]\n\n','text/event-stream')
web=ThreadingHTTPServer(('127.0.0.1',4999),Server); threading.Thread(target=web.serve_forever,daemon=True).start()
drv.terminate(); drv.wait()
for k in [k for k in env if k.startswith(('ANTHROPIC','CLAUDE'))]: env.pop(k)
env.update(ANTHROPIC_API_KEY='test-key',ANTHROPIC_BASE_URL='http://127.0.0.1:4999/claude')
drv=subprocess.Popen(['WebKitWebDriver','--port=4888'],env=env,cwd=A,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
main=lambda: js('return [...document.querySelectorAll("main")].pop().innerText'); box=lambda: js('return document.querySelector("[role=dialog]")?.innerText ?? ""')
def press_(label): wait(lambda: js('const b=document.querySelector(`button[aria-label="${arguments[0]}"]`); if(!b||b.disabled) return false; press(b); return true',label),label)
def fill(label,v):
    p=S+'/element/'+elem('const l=[...document.querySelectorAll("[role=dialog] label")].find(l=>l.innerText.trim()===arguments[0]); return document.getElementById(l.htmlFor)',label); call('POST',p+'/value',{"text":"\ue009a\ue000\ue017"}); v and call('POST',p+'/value',{"text":v}); time.sleep(.15)
kept=lambda: json.loads((data/'providers.json').read_text())
def choose(label,option): js('const l=[...document.querySelectorAll("[role=dialog] label")].find(l=>l.innerText.trim()===arguments[0]); press(document.getElementById(l.htmlFor))',label); click(option)
close=lambda: js('document.querySelector(".react-flow__pane").click()')
try:
    time.sleep(.8); start(); go('Integrations'); wait(lambda:'Claude Code' in main(),'page')
    press_('Test Claude Code'); wait(lambda:'Version 2.1.358 (Claude Code), signed in' in main(),'signed in'); check('quelquun' not in text() and not (root/'appels').exists(),'Claude Code is tested for free: its version, and if someone is signed in')
    (root/'out').write_text(''); press_('Test Claude Code'); wait(lambda:'nobody is signed in. In a terminal: claude auth login' in main(),'signed out'); check(True,'signed out, it says what to type'); (root/'out').unlink()
    click('Detect'); wait(lambda: js('return document.querySelector("main input").value')==str(root/'bin/claude'),'detected'); wait(lambda:'signed in' in main(),'tested'); check(json.loads((data/'settings.json').read_text())['claude_cli_path']==str(root/'bin/claude'),'Detect finds it, saves it, and tests it')
    press_('Test Claude API'); wait(lambda:'It answers, with 2 models' in main(),'claude api'); check(got[-1][:2]==('/claude/v1/models','Bearer test-key') and 'With the key or the sign-in of this computer' in main(),'the Claude API is tested with what this computer has')
    press_('Edit Claude API'); wait(lambda:'For the LLM steps' in box(),'dialog'); check('Address' not in box(),'its address cannot be changed'); fill('Key','cle-claude-1'); click('Save and test'); wait(lambda:'With the key saved here' in main() and 'It answers' in main(),'key saved'); check(got[-1][1]=='Bearer cle-claude-1','then with the key saved for all projects')
    (root/'bavard').write_text(''); press_('Test Claude API'); wait(lambda:'refused: •••••' in main(),'refused'); check('cle-claude-1' not in text(),'a server that repeats the key does not show it'); (root/'bavard').unlink(); press_('Test Claude API'); wait(lambda:'It answers' in main(),'again')
    # Another service
    click('Add a service'); wait(lambda:'Save and test' in box(),'dialog'); choose('Service','Ollama'); check(js('return [...document.querySelectorAll("[role=dialog] input")].map(i=>i.value)')==['Ollama','http://localhost:11434/v1',''],'known services fill their address'); snap('add'); choose('Service','Another one')
    fill('Name','Modèle local'); fill('Address','localhost:4999'); click('Save and test'); wait(lambda:'must start with https://' in box(),'bad address'); check(True,'an address that cannot be right is refused before anything is kept')
    fill('Address','http://127.0.0.1:4999'); fill('Key','cle-locale-1'); click('Save and test'); wait(lambda:'most end with /v1' in main(),'not found'); check(True,'a wrong address says what to look at')
    press_('Edit Modèle local'); fill('Address','http://127.0.0.1:4999/v1'); click('Save and test'); wait(lambda:'It answers, with 3 models' in main(),'models'); snap('page')
    check(kept()['services']==[{"id":"modele-local","name":"Modèle local","address":"http://127.0.0.1:4999/v1","key":True,"models":["llama3.2","meta/gros","qwen3:8b"]}] and not any(k in (data/'providers.json').read_text() for k in ('cle-locale','cle-claude')),'the key is in the keychain, never in the file')
    press_('Edit Modèle local'); check('cle-locale' not in js('return document.querySelector("[role=dialog]").outerHTML') and 'Saved' in js('return document.querySelector("[role=dialog] input[type=password]").placeholder'),'nor does it come back to the window')
    fill('Address','http://localhost:4999/v1'); click('Save and test'); wait(lambda:'another server' in box(),'other server'); check(True,'a key does not follow to another server'); click('Cancel')
    # Used by a step
    openp('Trier'); click('Advanced'); time.sleep(.3); node('tri'); check('Key of the Claude API' in aside() and 'Effort' in aside(),'with Claude, its own settings are there')
    pick('Model','qwen3:8b\nModèle local'); p=saved('Trier',lambda p: p['nodes'][0].get('model')=='modele-local/qwen3:8b','model saved'); check(p['format']==7,'a model of another service is chosen like the others'); check('Key of the Claude API' not in aside() and 'Effort' not in aside(),'what only Claude understands is hidden'); snap('step')
    close(); run(); status('SUCCESS'); path,key_,body=[g for g in got if g[2]][-1]
    check(path=='/v1/chat/completions' and key_=='Bearer cle-locale-1' and body['model']=='qwen3:8b' and body['messages'][-1]['content']=='Quel genre de message ?','the service is asked, with its own key'); check(rd('dit')=='un été\n','and the parts of its answer are used')
    check(sqlite3.connect(data/'agentflow.db').execute('select model,input_tokens,cost_usd from model_costs').fetchall()==[('modele-local/qwen3:8b',1200,None)],'its cost is unknown, not zero'); node('tri'); snap('done')
    pick('Model','Type its name…'); el=S+'/element/'+list(call('GET',S+'/element/active').values())[0]; call('POST',el+'/value',{"text":"\ue009a\ue000\ue017"}); call('POST',el+'/value',{"text":"modele-local/autre"}); p=saved('Trier',lambda p: p['nodes'][0].get('model')=='modele-local/autre','typed'); check(True,'a model that is not listed can be typed')
    # Turned off
    asked=len([g for g in got if g[2]]); go('Integrations'); press_('Turn off Modèle local'); press_('Turn off Claude Code'); wait(lambda: main().count('Turned off')==2,'off'); snap('off')
    openp('Trier'); node('tri'); check('turned off' in js('const l=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()==="Model"); press(document.getElementById(l.htmlFor)); return [...document.querySelectorAll("[role=option]")].map(o=>o.innerText).join("|")'),'the step says that its service is turned off'); js('document.activeElement.dispatchEvent(new KeyboardEvent("keydown",{key:"Escape",bubbles:true}))'); time.sleep(.3)
    close(); run(); status('FAILED'); wait(lambda:'Modèle local is turned off on this computer' in text(),'why'); check(len([g for g in got if g[2]])==asked,'turned off, it is never asked, and the run says why')
    openp('Agent'); run(); wait(lambda:'Claude Code is turned off on this computer' in text(),'agent off'); check(not (root/'appels').exists(),'the same for Claude Code')
    go('Integrations'); press_('Turn on Claude Code'); openp('Agent'); run(); wait(lambda:(root/'appels').exists(),'agent on'); status('SUCCESS'); check(True,'turned on again, it works')
    go('Integrations'); press_('Edit Modèle local'); click('Remove'); click('Confirm'); wait(lambda:'Modèle local' not in main(),'removed'); check(kept()['services']==[] and kept()['off']==[],'a service is removed with its key')
    openp('Trier'); run(); wait(lambda:"There is no service 'modele-local' on this computer" in text(),'gone'); check(True,'a pipeline made elsewhere says which service is missing')
    key('k'); time.sleep(.2); check('Integrations' in text(),'the rest of the app still works')
except (Exception,SystemExit) as e:
    bad=1; snap('error'); print('FAIL',repr(e)[:700]); print(main()[:900]); print(box()[:600])
finally:
    web.shutdown(); drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
