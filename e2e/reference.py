"""The reference pipeline: one of each kind of step, from the trigger to the end, in the real app."""
import os
src=open(os.path.expanduser('@SUITE@/actions.py')).read().split('\ntry:\n')[0]
a,b=src.index("mk('Trier'"),src.index("(A/'message')")
src=src[:a]+"""mk('Annoncer',[('dire','shell','echo "annonce: $quoi"')],[],6)
p=json.loads(pf('Annoncer').read_text()); p['id']='annoncer-id'; p['variables']={'quoi':'rien'}; p['returns']={'texte':'{output.dire}'}; pf('Annoncer').write_text(json.dumps(p))
yes=[{"id":"b1","name":"Bug","rules":[{"value":"{output.tri.genre}","test":"is","with":"bug"}]}]
mk('Reference',[('debut','trigger',''),('lire','shell','cat message; echo contenu > notes.txt'),('tri','llm','Quel genre ? {output.lire}',{"config":{"answer":[{"name":"genre"},{"name":"urgent","type":"boolean"}]}}),
  ('choix','condition','',{"config":{"branches":yes}}),('analyser','ai-task','Analyse {output.lire}'),('classer','shell','echo classe >> mauvais'),('fusion','merge',''),
  ('envoi','http','',{"config":{"method":"POST","url":"http://127.0.0.1:4112/notes","body":'{"genre": "{output.tri.genre}"}',"pick":{"id":"note.id"}}}),
  ('chaque','loop','un\\\\ndeux',{"children":["tour"]}),('tour','shell','echo "tour $LOOP_ITEM" >> tours'),
  ('ensemble','parallel','',{"children":["p1","p2"]}),('p1','shell','echo p1 >> ensemble'),('p2','shell','echo p2 >> ensemble'),
  ('pause','wait','',{"config":{"seconds":1}}),('accord','approval-gate','On livre la note {output.envoi.id} ?'),
  ('livrer','git','',{"config":{"operation":"commit","message":"Note {output.envoi.id}","unattended":True}}),
  ('appel','sub-pipeline','',{"pipeline_ref":"annoncer-id","config":{"inputs":{"quoi":"{output.livrer.branch} {output.debut.started_by}"}}}),
  ('fin','shell','echo "{output.appel}, {output.fusion}, {output.accord}" > bilan'),('mot','comment','Une de chaque')],
  [('debut','lire'),('lire','tri'),('tri','choix'),('analyser','fusion'),('classer','fusion'),('fusion','envoi'),('envoi','chaque'),('chaque','ensemble'),('ensemble','pause'),('pause','accord'),('accord','livrer'),('livrer','appel'),('appel','fin')],6)
p=json.loads(pf('Reference').read_text()); p['edges']+=[{"id":"x1","from":"choix","to":"analyser","output":"b1"},{"id":"x2","from":"choix","to":"classer","output":"else"}]
for n,(x,y) in zip(p['nodes'],[(0,0),(260,0),(520,0),(780,0),(1040,-60),(1040,60),(1300,0),(1560,0),(0,220),(0,340),(260,220),(520,300),(520,400),(780,220),(1040,220),(1300,220),(1560,220),(1560,340),(0,-140)]): n['position']={"x":x,"y":y}
pf('Reference').write_text(json.dumps(p))
"""+src[b:]
src=src.replace('dit\\n','dit\\ntours\\nensemble\\nmauvais\\nbilan\\n').replace('views/actions-','views/reference-')
exec(src,globals())
try:
    time.sleep(.8); start(); openp('Reference'); click('Advanced'); fit(); snap('before')
    known={t for t in js('return window.__TAURI_INTERNALS__.invoke("list_node_types").then(l=>l.map(t=>t.type))')}; used={n['type'] for n in read('Reference')['nodes']}
    check(known==used,f'it uses every kind of step: {len(used)} {sorted(known-used)}')
    run(); wait(lambda:'On livre la note 42' in text(),'question',25); check(rd('tours')=='tour un\ntour deux\n' and sorted(rd('ensemble').split())==['p1','p2'],'triggers, texts, models, branches, requests, loops and groups follow each other'); snap('question')
    typed('Comment for accord','parfait'); click('Approve'); status('SUCCESS'); ended=sqlite3.connect(data/'agentflow.db').execute('select node_id,status from run_steps').fetchall(); fit(); snap('done')
    check(rd('bilan')=='annonce: main user, ok, parfait\n','and what they give reaches the end: '+rd('bilan')); check(G('log','--format=%s')=='Note 42','the commit is made'); check(rd('mauvais')=='' and 'classer' not in dict(ended) and len(dict(ended))==18 and {v for _,v in ended}=={'Success'},f'the other branch did not run: {len(dict(ended))}')
finally:
    web.shutdown(); drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
