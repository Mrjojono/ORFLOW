"""HTTP, LLM and Git steps: made with the mouse and run, against a local server and a fake Claude API."""
import os,threading
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Trier',[('lire','shell','cat message'),('tri','llm','Quel genre de message ? '),('envoi','http',''),('dire','shell','')],[('lire','tri'),('tri','envoi'),('envoi','dire')],5)
mk('Livrer',[('ecrire','shell','echo contenu > notes.txt'),('livraison','git','',{"config":{"operation":"status"}}),('dire','shell','echo {output.livraison.branch} {output.livraison.commit} > livre')],[('ecrire','livraison'),('livraison','dire')],5)
mk('Refus',[('r','llm','refuse')],[],5)
(A/'message').write_text('Le "bouton" ne marche pas'); seed(A)
G=lambda *a: subprocess.run(['git',*a],cwd=A,check=True,capture_output=True,text=True).stdout.strip()
G('init','-q','-b','main'); G('config','user.name','Test'); G('config','user.email','test@example.com'); G('config','commit.gpgsign','false')
(A/'.git/info/exclude').write_text('.claude\\nmessage\\nlivre\\ndit\\n')
""",1).replace("4777","4111")
exec(src,globals())
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/actions-'),globals())
got=[]
class Server(BaseHTTPRequestHandler):
    def log_message(self,*a): pass
    def do_POST(self):
        body=self.rfile.read(int(self.headers.get('Content-Length',0))).decode(); got.append((self.path,dict(self.headers),json.loads(body)))
        if self.path=='/notes':
            out=b'{"note": {"id": 42}}'; self.send_response(201); self.send_header('Content-Length',str(len(out))); self.end_headers(); self.wfile.write(out); return
        no='refuse' in body; answer='' if no else json.dumps({"genre":"bug","urgent":True})
        u={"input_tokens":1200,"output_tokens":0 if no else 300}
        ev=[{"type":"message_start","message":{"id":"m","type":"message","role":"assistant","model":got[-1][2]['model'],"content":[],"stop_reason":None,"stop_sequence":None,"usage":{"input_tokens":1200,"output_tokens":1}}}]
        if not no: ev+=[{"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}},{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":answer}},{"type":"content_block_stop","index":0}]
        ev+=[{"type":"message_delta","delta":{"stop_reason":"refusal" if no else "end_turn","stop_sequence":None},"usage":u},{"type":"message_stop"}]
        self.send_response(200); self.send_header('Content-Type','text/event-stream'); self.send_header('Connection','close'); self.end_headers()
        for e in ev: self.wfile.write(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n".encode())
        self.close_connection=True
web=ThreadingHTTPServer(('127.0.0.1',4112),Server); threading.Thread(target=web.serve_forever,daemon=True).start()
# The driver was started before: again, with the fake API. No real key can be used.
drv.terminate(); drv.wait()
for k in [k for k in env if k.startswith('ANTHROPIC')]: env.pop(k)
env.update(ANTHROPIC_API_KEY='test-key',ANTHROPIC_BASE_URL='http://127.0.0.1:4112')
drv=subprocess.Popen(['WebKitWebDriver','--port=4111'],env=env,cwd=A,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
def fill(label,v):
    p=S+'/element/'+elem('const l=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()===arguments[0]); return document.getElementById(l.htmlFor)',label); call('POST',p+'/value',{"text":"\ue009a\ue000\ue017"}); call('POST',p+'/value',{"text":v}); time.sleep(.2)
def insert(label,result):
    wait(lambda: js('const l=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()===arguments[0]); const f=document.getElementById(l.htmlFor); f.setSelectionRange(f.value.length,f.value.length); const b=[...l.parentElement.querySelectorAll("button")].find(b=>b.innerText.trim()==="Insert a result"); if(!b) return false; press(b); return true',label),'insert in '+label); click(result); time.sleep(.3)
close=lambda: js('document.querySelector(".react-flow__pane").click()')
try:
    time.sleep(.8); start(); openp('Trier'); click('Advanced'); time.sleep(.3)
    node('tri'); insert('What do you ask?','lire'); click('Add a part'); typed('Name of part 1','genre'); typed('What part 1 holds','bug ou idée'); click('Add a part'); typed('Name of part 2','urgent'); pick('Type of part 2','Yes or no'); pick('Model','Haiku 5.5'); snap('llm')
    p=saved('Trier',lambda p: len(p['nodes'][1].get('config',{}).get('answer',[]))==2,'llm saved'); n=p['nodes'][1]
    check(n['instructions']=='Quel genre de message ? {output.lire}' and n['config']['answer']==[{"name":"genre","about":"bug ou idée"},{"name":"urgent","type":"boolean"}] and n['model']=='claude-haiku-5-5','a question and the parts of its answer are set with the mouse')
    check('Add a secret' not in aside() and 'Key of the Claude API' in aside(),'the key is chosen among the secrets, never typed here')
    node('envoi'); check('Content' not in aside(),'reading sends nothing'); pick('Method','POST'); fill('Address','http://127.0.0.1:4112/notes'); check('Content' in aside(),'what is sent appears with the method')
    fill('Content','{"genre": "", "texte": ""}'); js('const l=[...document.querySelectorAll("aside label")].find(l=>l.innerText.trim()==="Content"); const f=document.getElementById(l.htmlFor); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype,"value").set.call(f,arguments[0]); f.dispatchEvent(new Event("input",{bubbles:true}))','{"genre": "{output.tri.genre}", "texte": "{output.lire}"}')
    js('[...document.querySelectorAll("aside button")].find(b=>b.innerText.trim()==="Add a result").click()'); time.sleep(.2); typed('Take from the answer: name 1','id'); typed('Take from the answer: value of id','note.id'); snap('http')
    p=saved('Trier',lambda p: p['nodes'][2].get('config',{}).get('pick')=={"id":"note.id"},'http saved'); check(p['nodes'][2]['config']['method']=='POST','a request is set with the mouse')
    node('dire'); fill('Command to run','echo '); insert('Command to run','envoi › id')
    saved('Trier',lambda p: p['nodes'][3]['instructions']=='echo {output.envoi.id}','id used'); check(True,'the parts of a result can be inserted where the cursor is')
    close(); run(); status('SUCCESS'); fit(); snap('done'); t=text()
    api=[g for g in got if g[0].startswith('/v1/messages')]; sent=[g for g in got if g[0]=='/notes']
    check(len(api)==1 and api[0][2]['model']=='claude-haiku-5-5' and 'Le "bouton" ne marche pas' in json.dumps(api[0][2]['messages'],ensure_ascii=False).replace('\\"','"') and 'fallbacks' not in api[0][2],'the model is asked once, with the text read before')
    check(sent[0][2]=={"genre":"bug","texte":'Le "bouton" ne marche pas'},'quotes in a text stay text in what is sent')
    node('tri'); js('[...document.querySelectorAll("button")].find(b=>b.innerText.trim()==="Output")?.click()'); time.sleep(.4); t=text(); check('1.5k tokens' in t or '1500 tokens' in t,'the tokens are shown with the cost'); snap('tokens')
    check(sqlite3.connect(data/'agentflow.db').execute("select input_tokens,output_tokens,round(cost_usd,6) from run_steps where input_tokens is not null").fetchall()==[(1200,300,0.00027)],'and kept in the history')
    openp('Refus'); run(); status('FAILED'); check('The model declined this request' in text() or 'declined' in text(),'a refusal is explained')
    openp('Livrer'); node('livraison'); check('Message' not in aside() and 'Git command' not in aside(),'an operation only shows its own settings'); pick('What to do','Commit the changes'); fill('Message','Ajoute "notes"'); check('Go on without asking me' in aside(),'an older step that changes operation will ask'); snap('git')
    p=saved('Livrer',lambda p: p['nodes'][1]['config'].get('operation')=='commit','git saved'); close(); run(); wait(lambda:'Approval required' in text(),'asked before a commit',15); t=text(); check('notes.txt' in t and 'Ajoute "notes"' in t and G('status','--short').startswith('??'),'a commit shows its files and message, and waits'); snap('preview')
    check(js('return ["Approve","Reject"].every(t=>{const b=[...document.querySelectorAll("button")].find(b=>b.innerText.trim()===t), r=b.getBoundingClientRect(); return [r.top+2,r.bottom-2].every(y=>b.contains(document.elementFromPoint(r.x+r.width/2,y)))})'),'both answers are in sight, with nothing over them')
    click('Approve'); status('SUCCESS'); check(G('log','--format=%s')=='Ajoute "notes"' and rd('livre').split()==['main',G('rev-parse','HEAD')],'then it is made, and its number goes on')
    go('Integrations'); time.sleep(.4); check('Claude API' in text() and 'HTTP Request' in text(),'Integrations says what can be used'); snap('integrations')
finally:
    web.shutdown(); drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
