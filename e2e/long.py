"""Endurance: a step that says a lot, a loop of 1000 turns, 80 runs in a row. Memory, leftovers, fluidity."""
import os
helpers=open(os.path.expanduser('@SUITE@/logic.py')).read().split('\ntry:\n')[0]
src=open(os.path.expanduser('@SUITE@/engine.py')).read().split('\ntry:\n')[0]
src=src.replace("seed(A)\n","""for f in (A/'.claude/pipelines').glob('*.json'): f.unlink()
mk('Bavard',[('dit','shell','for i in $(seq 200); do for j in $(seq 2000); do echo "ligne $i $j, avec un peu de texte pour faire une vraie ligne"; done; sleep 0.03; done; echo FINI')],[],6)
mk('Boucle',[('l','loop','',{"children":["un"],"max_iterations":1000,"config":{"at_once":8}}),('un','shell','echo $LOOP_ITEM >> tours'),('fin','shell','wc -l < tours > total')],[('l','fin')],6)
d=json.loads(pf('Boucle').read_text()); d['nodes'][0]['instructions']=chr(10).join(map(str,range(1000))); pf('Boucle').write_text(json.dumps(d))
mk('Court',[('a','shell','seq 500; echo "$$"'),('b','shell','echo fait >> courts')],[('a','b')],6)
seed(A)
""",1)
exec(src,globals())
exec(helpers[helpers.index('read=lambda'):].replace('views/logic-','views/long-'),globals())
T0=time.time(); _p=print
def print(*a): _p(f'{time.time()-T0:5.1f}s',*a)
ainvoke=lambda cmd,args: call('POST',S+'/execute/async',{"script":'const cb=arguments[arguments.length-1]; window.__TAURI_INTERNALS__.invoke(arguments[0],arguments[1]).then(v=>cb("OK "+JSON.stringify(v)),e=>cb("NO "+e))',"args":[cmd,args]})
def family():
    kids={}
    for p in os.listdir('/proc'):
        if p.isdigit():
            try: kids.setdefault(int(open(f'/proc/{p}/stat').read().rsplit(')',1)[1].split()[1]),[]).append(int(p))
            except OSError: pass
    out,todo=[],[drv.pid]
    while todo: p=todo.pop(); out.append(p); todo+=kids.get(p,[])
    return out
def name(p):
    try: return open(f'/proc/{p}/comm').read().strip()
    except OSError: return ''
def memory():
    """App and page, in MB."""
    m={}
    for p in family():
        try: m[name(p)]=m.get(name(p),0)+int(next(l for l in open(f'/proc/{p}/smaps_rollup') if l.startswith('Pss:')).split()[1])/1024
        except (OSError,StopIteration): pass
    return round(m.get('agent-flow',0)),round(sum(v for k,v in m.items() if k.startswith('WebKitWebProces')))
app=lambda: next(p for p in family() if name(p)=='agent-flow')
fds=lambda: len(os.listdir(f'/proc/{app()}/fd'))
def frame():
    t=time.time(); call('POST',S+'/execute/async',{"script":"const cb=arguments[0]; requestAnimationFrame(()=>requestAnimationFrame(()=>cb(1)))","args":[]}); return (time.time()-t)*1000
def watch(done,t):
    """Until it is done: time between images, measured in the page, and memory."""
    js('window.__f=[]; let last=performance.now(); const go=()=>{const n=performance.now(); window.__f?.push(n-last); last=n; if(window.__f) requestAnimationFrame(go)}; requestAnimationFrame(go)')
    peak,end=(0,0),time.time()+t
    while not done():
        if time.time()>end: raise SystemExit('FAIL too long')
        m=memory(); peak=tuple(max(x,y) for x,y in zip(peak,m)); time.sleep(.5)
    f=sorted(js('const f=window.__f; window.__f=null; return f')); return f[len(f)//2],f[int(len(f)*.95)],peak
try:
    time.sleep(.8); start(); openp('Bavard'); time.sleep(1); m0=memory(); print('       at rest: app, page',m0,'MB')
    t=time.time(); run(); status('RUNNING'); med,p95,peak=watch(lambda:'SUCCESS' in text(),60); print(f'       400 000 lines in {time.time()-t:.0f}s; an image every {med:.0f} ms, 95% under {p95:.0f} ms; peak {peak} MB')
    check(p95<250,'the window answers while a step says 400 000 lines'); check(peak[0]<m0[0]+150 and peak[1]<m0[1]+400,'and memory stays bounded'); check('FINI' in text(),'the end of what it said is shown'); snap('bavard')
    size=sum(f.stat().st_size for f in (data/'runs').glob('*'))/1e6; print(f'       journal: {size:.0f} MB')
    openp('Boucle'); t=time.time(); run(); med,p95,peak=watch(lambda: rd('total').strip()!='',60); status('SUCCESS'); print(f'       1000 turns in {time.time()-t:.0f}s; an image every {med:.0f} ms, 95% under {p95:.0f} ms; peak {peak} MB')
    check(rd('total').strip()=='1000' and sorted(map(int,rd('tours').split()))==list(range(1000)),'1000 turns, each one once'); check(p95<250,'the window answers meanwhile'); snap('boucle')
    c=sqlite3.connect(data/'agentflow.db'); check(c.execute("select count(*) from runs where status='success'").fetchone()[0]==2 and c.execute('pragma integrity_check').fetchone()[0]=='ok','all are in the history, which is sound')
except (Exception,SystemExit) as e:
    bad=1; snap('error'); print('FAIL',repr(e)[:700]); print(text()[-500:])
finally:
    drv.terminate(); drv.wait(); subprocess.run(['pkill','-f','^'+BIN+'( |$)']); shutil.rmtree(root,ignore_errors=True)
sys.exit(bad)
