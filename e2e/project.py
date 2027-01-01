"""The page of a project: what AI steps are told, documents, secrets, and nothing left of a project in another."""
import os
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Travail',[('coder','ai-task','/corriger le panier'),('libre','ai-task','sans contexte',{'config':{'project':'none'}})],[('coder','libre')],6)
B=root/'boutique'; (B/'.claude/pipelines').mkdir(parents=True); (B/'.claude/agents').mkdir()
(B/'.claude/pipelines/seul.pipeline.json').write_text(pf('Travail').read_text().replace('"Travail"','"seul"'))
(B/'.claude/agentflow.json').write_text(json.dumps({"instructions":"Regles de la boutique","documents":[],"model":None}))
(A/'.claude/agents/relecteur.md').write_text('---\\nname: relecteur\\ndescription: Relit\\n---\\n\\nTu relis.\\n')
(A/'docs').mkdir(exist_ok=True); (A/'docs/panier.md').write_text('Le panier'); (A/'docs/vieux.md').write_text('x')
(A/'.claude/agentflow.json').write_text(json.dumps({"instructions":"","documents":[{"path":"docs/panier.md","about":""},{"path":"docs/parti.md","about":"ancien"}],"model":None,"plus":1}))
fake=root/'claude'; fake.write_text('''#!/usr/bin/bash
cat >> recu; echo "=====" >> recu; echo "$*" >> options
echo '{"type":"result","is_error":false,"result":"fini","total_cost_usd":0.25,"session_id":"s"}'
'''); fake.chmod(0o755)
seed(A,B); (data/'recent_projects.json').write_text(json.dumps({"projects":[{"path":str(B),"name":"boutique","last_opened":1}]}))
""",1)
exec(src,globals())
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/project-'),globals())
main=lambda: js('return document.querySelector("main")?.innerText ?? ""')
def tab(l): wait(lambda: js('const b=[...document.querySelectorAll("[role=tab]")].find(b=>b.innerText.trim()===arguments[0]); if(!b) return false; b.dispatchEvent(new MouseEvent("mousedown",{bubbles:true,button:0})); b.click(); return true',l),'tab '+l); time.sleep(.3)
brief=lambda p=None: json.loads(((p or A)/'.claude/agentflow.json').read_text())
field=lambda l: js('return document.querySelector(`[aria-label="${arguments[0]}"]`)?.value',l)
try:
    time.sleep(.8); start(); go('Projects'); wait(lambda:'Running now' in main(),'overview'); t=main()
    check('Travail' in t and '2 steps' in t and 'boutique' in t and '2 documents, 1 agent' in t,'the page tells what is in the project, and leads to the others'); snap('overview-empty')
    tab('Instructions and documents'); wait(lambda:'docs/panier.md' in main(),'documents'); t=main(); check(t.count('not found')==1,'a document that is no longer there is shown as such')
    typed('Instructions','Ecrire en francais.'); wait(lambda: brief()['instructions']=='Ecrire en francais.','instructions saved'); typed('When to read docs/panier.md','le panier'); wait(lambda: brief()['documents'][0]['about']=='le panier','about saved')
    check(brief()['plus']==1 and brief()['documents'][1]['path']=='docs/parti.md','each change is saved at once, and only that one'); snap('context')
    js('document.querySelector(`button[aria-label="Remove docs/parti.md from the documents"]`).click()'); wait(lambda: len(brief()['documents'])==1,'removed'); check('not found' not in main(),'a document is taken off the list'); check((A/'docs/panier.md').exists(),'the files stay')
    js('const l=[...document.querySelectorAll("label")].find(l=>l.innerText.trim()==="Model"); press(document.getElementById(l.htmlFor))'); click('Haiku 5.5'); wait(lambda: brief()['model']=='claude-haiku-5-5','model'); check(True,'the usual model is chosen in the page')
    openp('Travail'); node('coder'); check('Default (Haiku 5.5)' in aside(),'a step says which model it takes from the project'); click('Advanced'); time.sleep(.3); check('What it is told about the project' in aside(),'and what it is told'); snap('step'); js('document.querySelector(".react-flow__pane").click()')
    run(); status('SUCCESS'); one,two=rd('recu').split('=====\n')[:2]
    check(one.startswith('/corriger le panier') and 'Ecrire en francais.' in one and '- docs/panier.md: le panier' in one,'the agent is told, after its task'); check('francais' not in two and 'panier.md' not in two,'a step can refuse it')
    check(rd('options').count('--model claude-haiku-5-5')==2,'with the usual model'); check('instructions and one document' in text(),'the log tells what was given')
    go('Projects'); tab('Overview'); wait(lambda:'$0.50' in main(),'cost'); t=main(); check('Activity' in t and 'Ecrire en francais.' in t,'the page follows what happens'); snap('overview')
    # Nothing of A in B, even what was being typed
    tab('Instructions and documents'); typed('Instructions','Tape dans A'); js('press(document.querySelector(`button[aria-label^="Project:"]`))'); click(str(B),False)
    wait(lambda:'seul' in main() and 'Travail' not in main(),'other project'); check('Regles de la boutique' in main() and '$0.50' not in main() and 'Travail:' not in main(),'another project has its own page'); snap('other')
    time.sleep(.6); check(brief()['instructions']=='Tape dans A' and brief(B)['instructions']=='Regles de la boutique','what was being typed is saved where it was typed')
    tab('Instructions and documents'); check(field('Instructions')=='Regles de la boutique' and 'docs/' not in main(),'the other one has its own instructions and documents')
    tab('Secrets and rules'); wait(lambda:'Rules for boutique' in main(),'rules'); t=main(); check('Secrets' in t and 'Budget per Month' in t,'rules, secrets and budget are together'); snap('access')
    (B/'.claude/agentflow.json').write_text('{'); tab('Instructions and documents'); wait(lambda:'cannot be read' in main(),'unreadable'); check((B/'.claude/agentflow.json').read_text()=='{','a file that cannot be read is told, never erased')
    key('k'); time.sleep(.3); check('Secrets and rules of this project' in text(),'the page is in the command palette')
except Exception as e:
    bad=1
    snap('error'); print('FAIL',repr(e)); print(main()[:1500])
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
