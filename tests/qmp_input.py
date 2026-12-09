"""QEMU input injection for the headless smoke test; no guest serial writes."""
import json, socket, time, re, hashlib, os

def exercise(port, log):
    hold, gap = (7, .010)
    if os.environ.get("ZEROOS_QMP_SPEED1_KEYS") == "1":
        hold, gap = (7, .012)
    if os.environ.get("ZEROOS_QMP_PREVIOUS_KEYS") == "1":
        hold, gap = (7, .015)
    if os.environ.get("ZEROOS_QMP_SAFE_KEYS") == "1":
        hold, gap = (15, .03)
    if os.environ.get("ZEROOS_QMP_BASELINE_KEYS") == "1":
        hold, gap = (30, .06)
    if os.environ.get("ZEROOS_QMP_SLOW_KEYS") == "1":
        hold, gap = (50, .12)
    print(f"QMP INPUT PACING hold={hold}ms interval={gap*1000:.0f}ms")
    with socket.create_connection(('127.0.0.1', port), timeout=5) as conn:
        conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        conn.settimeout(5)
        with conn.makefile('rwb') as stream:
            assert 'QMP' in json.loads(stream.readline())
            def call(name, args=None):
                request = {'execute':name}
                if args is not None: request['arguments'] = args
                stream.write(json.dumps(request).encode()+b'\n'); stream.flush()
                while True:
                    line = stream.readline()
                    if not line: raise RuntimeError('QMP disconnected')
                    answer=json.loads(line)
                    if 'error' in answer: raise RuntimeError(answer['error'])
                    if 'return' in answer: return answer['return']
            wait_cache={'key':None,'data':''}
            def wait_guest(marker, occurrences=1):
                deadline=time.monotonic()+10
                if os.environ.get('ZEROOS_QMP_PER_WAIT_LOG_CACHE')=='1':
                    wait_cache.update(key=None,data='')
                while time.monotonic()<deadline:
                    try:
                        info=log.stat();key=(info.st_size,info.st_mtime_ns)
                        if os.environ.get('ZEROOS_QMP_PREVIOUS_LOG_READ')=='1' or key!=wait_cache['key']:
                            wait_cache.update(data=log.read_text(encoding='ascii',errors='replace'),key=key)
                    except OSError:
                        wait_cache.update(key=None,data='')
                    data=wait_cache['data']
                    if marker in data and (occurrences==1 or data.splitlines().count(marker)>=occurrences): return
                    time.sleep(.1 if os.environ.get("ZEROOS_SLOW_POLL") == "1" else .02 if gap >= .03 or os.environ.get("ZEROOS_QMP_PREVIOUS_POLL") == "1" else .01)
                raise RuntimeError('Guest marker timeout: '+marker)
            call('qmp_capabilities')
            wait_guest('IDLE_TIMER_WAKE_OK')
            for key in ('i','d','l','e','ret'):
                call('send-key', {'keys':[{'type':'qcode','data':key}], 'hold-time':hold})
                time.sleep(gap)
            wait_guest('IDLE_STATS_OK')
            for key in ('s','m','p','ret'):
                call('send-key', {'keys':[{'type':'qcode','data':key}], 'hold-time':hold})
                time.sleep(gap)
            wait_guest('SMP_RUNTIME_PROBE_OK')
            for key in ('h','e','l','x','backspace','p','ret'):
                call('send-key', {'keys':[{'type':'qcode','data':key}], 'hold-time':hold})
                time.sleep(gap)
            call('input-send-event', {'events':[{'type':'rel','data':{'axis':'x','value':25}}, {'type':'rel','data':{'axis':'y','value':15}}]})
            wait_guest('MOUSE_LIVE_MOVE_OK')
            call('input-send-event', {'events':[{'type':'btn','data':{'button':'left','down':True}}]})
            wait_guest('MOUSE_LIVE_PRESS_OK')
            call('input-send-event', {'events':[{'type':'btn','data':{'button':'left','down':False}}]})
            wait_guest('MOUSE_LIVE_RELEASE_OK')
            for key in ('d','e','s','k','t','o','p','ret'):
                call('send-key', {'keys':[{'type':'qcode','data':key}], 'hold-time':hold})
                time.sleep(gap)
            wait_guest('DESKTOP_LIVE_OPEN_OK')
            call('input-send-event', {'events':[{'type':'btn','data':{'button':'left','down':True}}]})
            wait_guest('DESKTOP_LIVE_INFO_OK')
            call('input-send-event', {'events':[{'type':'btn','data':{'button':'left','down':False}}]})
            time.sleep(.15)
            call('input-send-event', {'events':[{'type':'rel','data':{'axis':'y','value':90}}]})
            time.sleep(.15)
            call('input-send-event', {'events':[{'type':'btn','data':{'button':'left','down':True}}]})
            wait_guest('DESKTOP_LIVE_TERMINAL_OK')
            call('input-send-event', {'events':[{'type':'btn','data':{'button':'left','down':False}}]})
            time.sleep(.15)
            for key in ('h','e','l','p','ret'):
                call('send-key', {'keys':[{'type':'qcode','data':key}], 'hold-time':hold})
                time.sleep(gap)
            wait_guest('DESKTOP_LIVE_RESUME_OK')

            def keyseq(keys):
                for key in keys:
                    call('send-key', {'keys':[{'type':'qcode','data':key}], 'hold-time':hold}); time.sleep(gap)
            def button(down):
                call('input-send-event', {'events':[{'type':'btn','data':{'button':'left','down':down}}]}); time.sleep(.2)
            def move(dx,dy):
                while dx or dy:
                    x=max(-90,min(90,dx)); y=max(-90,min(90,dy)); dx-=x;dy-=y
                    events=[{'type':'rel','data':{'axis':axis,'value':value}} for axis,value in [('x',x),('y',y)] if value]
                    call('input-send-event', {'events':events});time.sleep(.25)
            def click(marker):
                button(True);wait_guest(marker);button(False)
            def compositor_capture(stage):
                coords=re.findall(r'(?m)^VIRTIO GPU COMPOSITOR CURSOR: (\d+) (\d+)\r?$',log.read_text(encoding='ascii',errors='replace'))
                if not coords: raise RuntimeError('Missing compositor cursor coordinates')
                x,y=map(int,coords[-1]); time.sleep(.15)
                gpu=log.with_suffix('.wm-'+stage+'.gpu.ppm').resolve()
                gop=log.with_suffix('.wm-'+stage+'.gop.ppm').resolve()
                for file,device in ((gpu,'zero_gpu'),(gop,None)):
                    file.unlink(missing_ok=True)
                    args={'filename':str(file),'format':'ppm'}
                    if device: args.update(device=device,head=0)
                    call('screendump',args)
                digest=verify_compositor_ppm(gpu.read_bytes(),gop.read_bytes(),x,y,stage)
                print('VIRTIO_GPU_QMP_COMPOSITOR_OK '+stage+' '+digest)
                return digest
            keyseq(('w','i','n','d','o','w','s','ret'));wait_guest('WM_LIVE_OPEN_OK')
            wait_guest('VIRTIO_GPU_COMPOSITOR_READY_OK')
            initial=compositor_capture('initial')
            click('WM_LIVE_FOCUS_OK')
            move(-125,-110);button(True);move(30,20);button(False);wait_guest('WM_LIVE_DRAG_OK')
            wait_guest('VIRTIO_GPU_COMPOSITOR_UPDATE_OK')
            if compositor_capture('drag')==initial: raise RuntimeError('Compositor did not change')
            move(172,0);click('WM_LIVE_MINIMIZE_OK')
            move(-222,155);click('WM_LIVE_RESTORE_OK')
            move(254,-155);click('WM_LIVE_CLOSE_OK')
            keyseq(('esc',));wait_guest('WM_LIVE_RETURN_OK');wait_guest('VIRTIO_GPU_COMPOSITOR_STOP_OK')
            gpu_log=log.read_text(encoding='ascii',errors='replace')
            if len(re.findall(r'(?m)^VIRTIO_GPU_COMPOSITOR_UPDATE_OK\r?$',gpu_log))<5 or re.search(r'VIRTIO GPU COMPOSITOR UPDATE FAILED|VIRTIO GPU DMA DISABLE FAILED|VIRTIO GPU RESET FAILED',gpu_log):
                raise RuntimeError('GPU compositor lifecycle regression')
            keyseq(('h','e','l','p','ret'));wait_guest('WM_LIVE_RESUME_OK')
            keyseq(('r','u','n','ret'));wait_guest('APPS_LIVE_TERMINAL_OK')
            keyseq(('a','p','p','s','ret'));wait_guest('APPS_LIVE_OPEN_OK')
            move(-100,0);click('APPS_LIVE_GUI_OK')
            keyseq(('esc',));wait_guest('APPS_LIVE_RETURN_OK')
            keyseq(('h','e','l','p','ret'));wait_guest('APPS_LIVE_RESUME_OK')
            keyseq(('f','i','l','e','s','ret'));wait_guest('FILES_LIVE_OPEN_OK')
            move(0,-173);click('FILES_LIVE_PREVIEW_OK')
            move(0,24);click('FILES_LIVE_EMPTY_OK')
            move(0,24);click('FILES_LIVE_CORRUPT_OK')
            keyseq(('esc',));wait_guest('FILES_LIVE_RETURN_OK')
            keyseq(('h','e','l','p','ret'));wait_guest('FILES_LIVE_RESUME_OK')

            keyseq(('w','r','i','t','e','c','h','e','c','k','ret'));wait_guest('STORAGE_WRITE_SELF_TEST_OK')
            keyseq(('c', 'a', 't', 'spc', 'slash', 'n', 'v', 'm', 'e', 'slash', 'h', 'e', 'l', 'l', 'o', 'dot', 't', 'x', 't', 'ret'));wait_guest('STORAGE LIVE READ: /nvme/hello.txt BYTES: 700 FNV32: 3835500681')
            keyseq(('c', 'a', 't', 'spc', 'slash', 'f', 'a', 't', '3', '2', 'slash', 'h', 'e', 'l', 'l', 'o', 'dot', 't', 'x', 't', 'ret'));wait_guest('STORAGE LIVE READ: /fat32/hello.txt BYTES: 900 FNV32: 451357409')
            keyseq(('c', 'a', 't', 'spc', 'slash', 'n', 't', 'f', 's', 'slash', 's', 'm', 'a', 'l', 'l', 'dot', 't', 'x', 't', 'ret'));wait_guest('STORAGE LIVE READ: /ntfs/small.txt BYTES: 18 FNV32: 1363038642')
            keyseq(('c', 'a', 't', 'spc', 'slash', 'e', 'x', 'f', 'a', 't', 'slash', 'c', 'o', 'n', 't', 'i', 'g', 'u', 'o', 'u', 's', 'spc', 'f', 'i', 'l', 'e', 'dot', 'b', 'i', 'n', 'ret'));wait_guest('STORAGE LIVE READ: /exfat/contiguous file.bin BYTES: 4200 FNV32: 1533960653')
            keyseq(('c', 'a', 't', 'spc', 'slash', 'n', 'v', 'm', 'e', 'slash', 'm', 'i', 's', 's', 'i', 'n', 'g', 'dot', 't', 'x', 't', 'ret'));wait_guest('STORAGE LIVE ERROR: MISSING')
            keyseq(('s', 'a', 'v', 'e', 'spc', 'h', 'e', 'l', 'l', 'o', 'spc', 'z', 'e', 'r', 'o', 'o', 's', 'ret'));wait_guest('FILE_SAVE_SELF_TEST_OK')
            keyseq(('c', 'a', 't', 'spc', 'slash', 'n', 'v', 'm', 'e', 'slash', 's', 'a', 'v', 'e', 'dot', 't', 'x', 't', 'ret'));wait_guest('STORAGE LIVE READ: /nvme/save.txt BYTES: 64 FNV32: 1510907785')
            keyseq(('r', 'e', 'f', 'r', 'e', 's', 'h', 'ret'));wait_guest('STORAGE_LIVE_REFRESH_OK')
            keyseq(('s', 'e', 't', 't', 'i', 'n', 'g', 's', 'ret'));wait_guest('SETTINGS_OPEN_OK')
            click('SETTINGS_THEME_LIGHT_OK')
            keyseq(('2',));wait_guest('SETTINGS_SPEED_2X_OK')
            keyseq(('s',));wait_guest('SETTINGS_SAVE_OK')
            keyseq(('r',));wait_guest('SETTINGS_RESET_OK')
            keyseq(('l',));wait_guest('SETTINGS_LOAD_LIGHT_2X_OK')
            keyseq(('esc',));wait_guest('SETTINGS_RETURN_OK')
            keyseq(('g','f','x','ret'));wait_guest('GFX_LIVE_OPEN_OK')
            keyseq(('esc',));wait_guest('GFX_RETURN_OK')
            keyseq(('g','p','u','ret'));wait_guest('VIRTIO_GPU_2D_READY_OK')
            dump=log.with_suffix('.gpu.ppm').resolve()
            dump.unlink(missing_ok=True)
            try:
                call('screendump',{'filename':str(dump),'device':'zero_gpu','head':0,'format':'ppm'})
                data=dump.read_bytes()
                verify_gpu_ppm(data)
                print('VIRTIO_GPU_QMP_PIXELS_OK 4096 SHA256 '+hashlib.sha256(data).hexdigest())
            finally:
                keyseq(('g','p','u','s','t','o','p','ret'));wait_guest('VIRTIO_GPU_2D_STOP_OK')
            keyseq(('g','p','u','b','e','n','c','h','ret'));wait_guest('VIRTIO_GPU_BENCHMARK_OK')
            keyseq(('g','p','u','3','d','ret'));wait_guest('GPU3D_SCANOUT_OK')
            dump=log.with_suffix('.3d.ppm').resolve()
            dump.unlink(missing_ok=True)
            try:
                call('screendump',{'filename':str(dump),'device':'zero_gpu','head':0,'format':'ppm'})
                data=dump.read_bytes()
                header=re.match(rb'P6\s+64\s+64\s+255\r?\n',data)
                if not header or len(data)!=header.end()+12288: raise RuntimeError('3D PPM dimensions/size mismatch')
                actual=hashlib.sha256(data[header.end():]).hexdigest()
                if actual!='d33f146bb4d55737af3a59783c6083ce0e65f408f10a83ce60f3537ca460defc': raise RuntimeError('3D pixel mismatch: '+actual)
                print('GPU3D_QMP_PIXELS_OK 4096 SHA256 '+actual)
            finally:
                keyseq(('g','p','u','s','t','o','p','ret'));wait_guest('GPU3D_STOP_OK')
            keyseq(('g','p','u','3','d','s','p','i','n','ret'));wait_guest('GPU3D_SPIN_SCANOUT_OK')
            dump=log.with_suffix('.3d-spin.ppm').resolve()
            dump.unlink(missing_ok=True)
            try:
                call('screendump',{'filename':str(dump),'device':'zero_gpu','head':0,'format':'ppm'})
                data=dump.read_bytes()
                header=re.match(rb'P6\s+64\s+64\s+255\r?\n',data)
                if not header or len(data)!=header.end()+12288: raise RuntimeError('Spin PPM dimensions/size mismatch')
                actual=hashlib.sha256(data[header.end():]).hexdigest()
                if actual!='8eaf2f3cbb05da564f94977212521560465feaa1efdcc78a79cffb184a9db978': raise RuntimeError('3D spin pixel mismatch: '+actual)
                print('GPU3D_SPIN_QMP_PIXELS_OK 4096 SHA256 '+actual)
            finally:
                keyseq(('g','p','u','s','t','o','p','ret'));wait_guest('GPU3D_SPIN_STOP_OK')
            keyseq(('g','p','u','3','d','l','i','v','e','ret'));wait_guest('GPU3D_LIVE_START_OK')
            try:
                wait_guest('GPU3D_LIVE_CYCLE_OK')
                for phase,key,marker,expected in (
                    ('reset','r','GPU3D_LIVE_RESET_OK', '4e25984e0ad38a98a4485950e566a086e0e5edcb9d5d80a69750eeb758bcbefd'),
                    ('step','n','GPU3D_LIVE_STEP_OK', 'e099ceefee6165e52e6bc6c5dc24db98413cbf4798087a1faaa35393e0310bf3'),
                    ('material','m','GPU3D_MATERIAL_ON_OK', 'e85c1451ba9fadc1ee8c4c8f08ebbe4b9da118060c02f143b9bb74c40243aa37'),
                    ('flat','m','GPU3D_MATERIAL_OFF_OK', 'e099ceefee6165e52e6bc6c5dc24db98413cbf4798087a1faaa35393e0310bf3'),
                    ('asset','o','GPU3D_ASSET_LOAD_OK', '88a5343eb7c25f44abd4927bbde66d12dec8e542155cd9035b18aa6a9d3b2cc4'),
                    ('asset-return','o','GPU3D_ASSET_RETURN_OK', 'e099ceefee6165e52e6bc6c5dc24db98413cbf4798087a1faaa35393e0310bf3')):
                    keyseq((key,));wait_guest(marker)
                    dump=log.with_suffix('.3d-live-'+phase+'.ppm').resolve();dump.unlink(missing_ok=True)
                    call('screendump',{'filename':str(dump),'device':'zero_gpu','head':0,'format':'ppm'})
                    data=dump.read_bytes();header=re.match(rb'P6\s+256\s+256\s+255\r?\n',data)
                    if not header or len(data)!=header.end()+196608:raise RuntimeError('Live 3D PPM dimensions/size mismatch')
                    actual=hashlib.sha256(data[header.end():]).hexdigest()
                    if actual!=expected:raise RuntimeError('Live 3D pixel mismatch: '+actual)
                    print('GPU3D_LIVE_QMP_PIXELS_OK '+phase+' 65536 SHA256 '+actual)
                keyseq(('spc',));wait_guest('GPU3D_LIVE_RESUME_OK')
            finally:
                keyseq(('esc',));wait_guest('GPU3D_LIVE_STOP_OK');wait_guest('GPU3D_LIVE_RETURN_OK')
            keyseq((*'spawn','ret'));wait_guest('TASK SPAWN: 1000')
            keyseq((*'spawn','ret'));wait_guest('TASK SPAWN: 1001')
            keyseq((*'ps','ret'));wait_guest('TASK 1000 READY');wait_guest('TASK 1001 READY')
            keyseq((*'dispatch','ret'));wait_guest('TASK 1000 EXITED')
            keyseq((*'kill','spc',*'1001','ret'));wait_guest('TASK 1001 CANCELLED')
            keyseq((*'reap','ret'));wait_guest('TASK REAPED: 2')
            keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY')
            keyseq((*'spawnr','ret'));wait_guest('TASK RESUME SPAWN: 1002')
            keyseq((*'spawnr','ret'));wait_guest('TASK RESUME SPAWN: 1003')
            for pid,state in ((1002,'YIELDED'),(1003,'YIELDED'),(1002,'EXITED'),(1003,'EXITED')):
                keyseq((*'dispatch','ret'));wait_guest(f'TASK {pid} {state}')
            keyseq((*'reap','ret'));wait_guest('TASK REAPED: 2',2)
            keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',2)
            for pid in (1004,1005):
                keyseq((*'spawnp','ret'));wait_guest(f'TASK TIMER SPAWN: {pid}')
            for pid in (1004,1005):wait_guest(f'TASK TIMER PROGRESS: {pid}')
            keyseq((*'ps','ret'))
            for pid in (1004,1005):wait_guest(f'TASK {pid} READY')
            wait_guest('ZEROOS_P2_KEYBOARD_IRQ_USER_OK')
            for attempt in range(12):
                call('input-send-event', {'events':[{'type':'rel','data':{'axis':'x','value':1 if attempt%2==0 else -1}}]})
                time.sleep(.06)
            wait_guest('ZEROOS_P2_MOUSE_IRQ_LIVE_OK')
            wait_guest('ZEROOS_P2_MOUSE_IRQ_USER_OK')
            for pid in (1004,1005):
                keyseq((*'kill','spc',*str(pid),'ret'));wait_guest(f'TASK {pid} CANCELLED')
            keyseq((*'reap','ret'));wait_guest('TASK REAPED: 2',3)
            keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',3)
            keyseq((*'spawns','ret'));wait_guest('TASK BLOCK SPAWN: 1006')
            for marker in ('TASK BLOCK: 1006','TASK WAKE: 1006','TASK BLOCK EXIT: 1006 STATUS: 0'):wait_guest(marker)
            keyseq((*'ps','ret'));wait_guest('TASK 1006 EXITED')
            keyseq((*'reap','ret'));wait_guest('TASK REAPED: 1');keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',4)
            keyseq((*'spawnp','ret'));wait_guest('TASK TIMER SPAWN: 1007')
            keyseq((*'spawnw','spc',*'1007','ret'));wait_guest('TASK BLOCK SPAWN: 1008');wait_guest('TASK BLOCK: 1008')
            keyseq((*'ps','ret'));wait_guest('TASK 1008 BLOCKED');wait_guest('TASK TIMER PROGRESS: 1007')
            keyseq((*'kill','spc',*'1007','ret'));wait_guest('TASK 1007 CANCELLED');wait_guest('TASK WAKE: 1008');wait_guest('TASK BLOCK EXIT: 1008 STATUS: 0')
            keyseq((*'reap','ret'));wait_guest('TASK REAPED: 2',4);keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',5)
            for name,pid in (('a',1009),('b',1010)):
                keyseq((*'execb','spc','slash',*'apps','slash',name,'dot',*'elf','ret'));wait_guest(f'TASK ELF SPAWN: {pid}')
            for pid in (1009,1010):wait_guest(f'TASK ELF PREEMPT: {pid}')
            wait_guest('TASK BLOCK: 1010');wait_guest('TASK WAKE: 1010')
            for pid in (1009,1010):
                keyseq((*'kill','spc',*str(pid),'ret'));wait_guest(f'TASK {pid} CANCELLED')
            keyseq((*'reap','ret'));wait_guest('TASK REAPED: 2',5);keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',6)
            keyseq((*'execap','spc','slash',*'apps','slash',*'hello','dot',*'elf','ret'))
            wait_guest('TASK AP SPAWN: 1011');wait_guest('TASK AP EXIT: 1011 STATUS: 1')
            keyseq((*'execap','spc','slash',*'apps','slash','a','dot',*'elf','ret'))
            wait_guest('TASK AP SPAWN: 1012');wait_guest('TASK AP PREEMPT: 1012')
            keyseq((*'execap','spc','slash',*'apps','slash','a','dot',*'elf','ret'))
            wait_guest('TASK AP SPAWN: 1013');wait_guest('TASK AP PREEMPT: 1013')
            for pid in (1012,1013):
                keyseq((*'kill','spc',*str(pid),'ret'));wait_guest(f'TASK {pid} CANCELLED')
            keyseq((*'reap','ret'))
            for pid in (1011,1012,1013):wait_guest(f'TASK AP RECLAIM_OK PID={pid}')
            keyseq((*'execap','spc','slash',*'apps','slash','b','dot',*'elf','ret'))
            wait_guest('TASK AP SPAWN: 1014');wait_guest('TASK BLOCK: 1014');wait_guest('TASK WAKE: 1014')
            wait_guest('TASK AP PREEMPT: 1014')
            keyseq((*'kill','spc',*'1014','ret'));wait_guest('TASK 1014 CANCELLED')
            keyseq((*'reap','ret'));wait_guest('TASK AP RECLAIM_OK PID=1014')
            keyseq((*'execb','spc','slash',*'apps','slash','a','dot',*'elf','ret'))
            wait_guest('TASK ELF SPAWN: 1015');wait_guest('TASK ELF PREEMPT: 1015')
            keyseq((*'execap','spc','slash',*'apps','slash',*'wait','dot',*'elf','ret'))
            wait_guest('TASK AP SPAWN: 1016');wait_guest('ZEROOS_P2_AP_WAIT PID=1016 TARGET=1015 APIC=')
            keyseq((*'execap','spc','slash',*'apps','slash',*'fault','dot',*'elf','ret'))
            wait_guest('TASK AP SPAWN: 1017');wait_guest('TASK AP FAULT: 1017 VECTOR: 6')
            keyseq((*'ps','ret'));wait_guest('TASK 1016 BLOCKED');wait_guest('TASK 1017 FAULTED')
            keyseq((*'kill','spc',*'1015','ret'));wait_guest('TASK 1015 CANCELLED');wait_guest('TASK WAKE: 1016')
            wait_guest('TASK AP EXIT: 1016 STATUS: 77')
            keyseq((*'reap','ret'));wait_guest('TASK AP RECLAIM_OK PID=1016');wait_guest('TASK AP RECLAIM_OK PID=1017')
            count=log.read_text(encoding='ascii',errors='replace').splitlines().count('TASK TABLE EMPTY')
            keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',count+1)
            # Same ordinary EXEC command, first BSP and then AP on 2 vCPU.
            for pid in (1018,1019):
                keyseq((*'exec','spc','slash',*'apps','slash','a','dot',*'elf','ret'))
                wait_guest(f'TASK ELF SPAWN: {pid}')
                wait_guest(f'ZEROOS_P2_EXEC_ADMIT PID={pid} APIC=')
                wait_guest(f'TASK {"ELF" if pid==1018 else "AP"} PREEMPT: {pid}')
            keyseq((*'nvread','ret'));wait_guest('ZEROOS_P3_ASYNC_WORKERS_START')
            for i in range(20):
                call('input-send-event', {'events':[{'type':'rel','data':{'axis':'x','value':1 if i%2==0 else -1}}]})
                time.sleep(.06)
            wait_guest('ZEROOS_P3_ASYNC_WORKERS_END')
            wait_guest('ZEROOS_P3_ASYNC_LIST_DONE COUNT=3')
            time.sleep(.8)
            data=log.read_text(encoding='ascii',errors='replace').splitlines()
            reaps=data.count('TASK REAPED: 2')
            empty=data.count('TASK TABLE EMPTY')
            for pid in (1018,1019):
                keyseq((*'kill','spc',*str(pid),'ret'));wait_guest(f'TASK {pid} CANCELLED')
            keyseq((*'reap','ret'));wait_guest('TASK REAPED: 2',reaps+1)
            wait_guest('TASK AP RECLAIM_OK PID=1019')
            keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',empty+1)
            keyseq((*'perf','ret'));wait_guest('ZEROOS_P2_PERF_END')
            for peer,waiter,on_ap in ((1020,1021,False),(1022,1023,True)):
                keyseq((*'execb','spc','slash',*'apps','slash','a','dot',*'elf','ret'))
                wait_guest(f'TASK ELF SPAWN: {peer}');wait_guest(f'TASK ELF PREEMPT: {peer}')
                keyseq((*('iowaitap' if on_ap else 'iowait'),'ret'))
                wait_guest(f'ZEROOS_P3_IO_SPAWN PID={waiter}')
                wait_guest(f'ZEROOS_P3_IO_BLOCK PID={waiter}');wait_guest(f'ZEROOS_P3_IO_WAKE PID={waiter}')
                wait_guest(f'TASK {"AP" if on_ap else "ELF"} EXIT: {waiter} STATUS: 86269381')
                data=log.read_text(encoding='ascii',errors='replace').splitlines()
                reaps=data.count('TASK REAPED: 2');empty=data.count('TASK TABLE EMPTY')
                keyseq((*'kill','spc',*str(peer),'ret'));wait_guest(f'TASK {peer} CANCELLED')
                keyseq((*'reap','ret'));wait_guest('TASK REAPED: 2',reaps+1)
                if on_ap: wait_guest(f'TASK AP RECLAIM_OK PID={waiter}')
                keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',empty+1)
            keyseq((*'iocancel','ret'));wait_guest('ZEROOS_P3_IO_CANCEL_BEGIN PID=1024')
            wait_guest('ZEROOS_P3_IO_CANCEL_REAP PID=1024');wait_guest('ZEROOS_P3_IO_STALE_REJECT PID=1024')
            wait_guest('TASK ELF EXIT: 1025 STATUS: 86269381')
            data=log.read_text(encoding='ascii',errors='replace').splitlines()
            reaps=data.count('TASK REAPED: 1');empty=data.count('TASK TABLE EMPTY')
            keyseq((*'reap','ret'));wait_guest('TASK REAPED: 1',reaps+1)
            keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',empty+1)
            keyseq((*'iocheck','ret'));wait_guest('ZEROOS_P3_IO_CANCEL_CLEAN')
            keyseq((*'ioerror','ret'));wait_guest('ZEROOS_P3_IO_ERROR PID=1026')
            wait_guest('TASK ELF EXIT: 1026 STATUS: 18446744073709551611')
            for pid in (1026,1027):
                if pid==1027:
                    keyseq((*'ioreset','ret'));wait_guest('ZEROOS_P3_IO_ERROR_RESET PID=1027')
                    wait_guest('TASK ELF EXIT: 1027 STATUS: 86269381')
                data=log.read_text(encoding='ascii',errors='replace').splitlines()
                reaps=data.count('TASK REAPED: 1');empty=data.count('TASK TABLE EMPTY')
                keyseq((*'reap','ret'));wait_guest('TASK REAPED: 1',reaps+1)
                keyseq((*'ps','ret'));wait_guest('TASK TABLE EMPTY',empty+1)
            keyseq((*'iocheck','ret'));wait_guest('ZEROOS_P3_IO_ERROR_CLEAN')
            keyseq((*'iocache','ret'));wait_guest('ZEROOS_P3_CACHE_DONE CID=')
            wait_guest('ZEROOS_P3_COHERENCE_RESTORED')
            keyseq((*'ioquiesce','ret'));wait_guest('ZEROOS_P3_QUIESCE_REOPEN CID=1')
            keyseq((*'iofile','ret'));wait_guest('ZEROOS_P3_FILE_API_DONE');wait_guest('ZEROOS_P3_FAT32_API_DONE');wait_guest('ZEROOS_P3_NTFS_API_DONE');wait_guest('ZEROOS_P3_EXFAT_API_DONE')
            keyseq((*'iouserfile','ret'));wait_guest('ZEROOS_P3_USER_FILE_CLEAN PID=');wait_guest('ZEROOS_P3_FILE_PAIR_CLEAN A=');wait_guest('ZEROOS_P3_EXT2_REJECT_OK CASES=6');wait_guest('ZEROOS_P3_EXT2_INDIRECT_OK BYTES=53265 CASES=8 FNV32=3103856341');wait_guest('ZEROOS_P3_EXT2_GROUPS_OK GROUPS=2 INODE=33 BYTES=53265 CASES=9 FNV32=3103856341');wait_guest('ZEROOS_P3_EXT2_NESTED_OK DEPTH=3 BYTES=53265 CASES=6 FNV32=3103856341');wait_guest('ZEROOS_P3_EXT2_MULTIDIR_OK BLOCKS=2 CASES=4 FNV32=3103856341');wait_guest('ZEROOS_P3_EXT2_BULK_REJECT_OK CASES=6');wait_guest('ZEROOS_P3_EXT2_SPARSE_OK LOGICAL=4239377 DATA=5 CASES=6');wait_guest('ZEROOS_P3_EXT2_DOUBLE_OK LOGICAL=4294967313 DATA=5 CASES=8');wait_guest('ZEROOS_P3_EXT2_OWNERSHIP_OK BLOCKS=256 INODES=64 CASES=4');wait_guest('ZEROOS_P3_EXT2_METADATA_OK CASES=6');wait_guest('ZEROOS_P3_EXT2_ALLOC_PLAN_OK BLOCKS=2 INODES=45'); wait_guest('ZEROOS_P3_EXT2_STAGE_WRITE_OK BYTES=8490 BLOCK=254 ROLLBACK=1');wait_guest('ZEROOS_P3_EXT2_LIFE_OK MKDIR=2 CREATE=3 RENAME=2 UNLINK=2 RMDIR=1 REUSE=1 ROLLBACK=1');wait_guest('ZEROOS_P3_EXT2_RECOVERY_OK CASES=14 RETRY=10 REJECTS=3 FLUSH_FAIL=1 READBACK_FAIL=1');wait_guest('ZEROOS_P3_EXT2_BINARY_INTENT_OK CASES=9 REJECTS=3 RETRY=2 ORPHAN=1');wait_guest('ZEROOS_P3_EXT2_NAMESPACE_OK OPS=7 REPEAT=1 ENOSPC=1 ABORT=1 PATH_REJECT=1');wait_guest('ZEROOS_P3_EXT2_SECTOR_JOURNAL_OK CUTS=3 REJECTS=3');wait_guest('ZEROOS_P3_EXT2_NVME_INDIRECT_RANGE_OK OFFSET=49133 BYTES=256');wait_guest('ZEROOS_P3_EXT2_NVME_INDIRECT_FULL_OK BYTES=53265 FNV32=3103856341');wait_guest('ZEROOS_P3_EXT2_NVME_GROUPS_OK GROUPS=2 INODE=33 OFFSET=4077 BYTES=256 FNV32=3103856341');wait_guest('ZEROOS_P3_EXT2_NVME_NESTED_OK DEPTH=3 DIRBLOCKS=2 BYTES=53265 FNV32=3103856341');wait_guest('ZEROOS_P3_EXT2_NVME_BULK_OK BYTES=782353 BLOCKS=192 FNV32=2950281591');wait_guest('ZEROOS_P3_EXT2_NVME_SPARSE_OK LOGICAL=4239377 DATA=5');wait_guest('ZEROOS_P3_EXT2_NVME_DOUBLE_OK LOGICAL=4294967313 DATA=5');wait_guest('ZEROOS_P3_EXT2_NVME_OWNERSHIP_OK BLOCKS=256 INODES=64');wait_guest('ZEROOS_P3_EXT2_NVME_METADATA_OK');wait_guest('ZEROOS_P3_EXT2_NVME_ALLOC_PLAN_OK BLOCKS=2 INODES=45');wait_guest('ZEROOS_P3_EXT2_NVME_DONE');wait_guest('ZEROOS_P3_EXT2_DISK_GROWTH_OK BYTES=8490 SECTORS=14');wait_guest('ZEROOS_P3_EXT2_LIFE_RESET_STOP_OK');wait_guest('ZEROOS_P3_EXT2_LIFE_COMMIT_STOP_OK');wait_guest('ZEROOS_P3_EXT2_LIFE_DISK_OK SECTORS=11')



def verify_gpu_ppm(data):
    header=re.match(rb'P6\s+64\s+64\s+255\r?\n',data)
    if not header or len(data)!=header.end()+64*64*3:
        raise RuntimeError('VirtIO GPU PPM dimensions/size mismatch')
    for y in range(64):
        for x in range(64):
            expected=bytes((255 if (x<32)==(y<32) else 0,255 if x>=32 else 0,255 if y>=32 else 0))
            i=header.end()+3*(y*64+x)
            if data[i:i+3]!=expected: raise RuntimeError(f'VirtIO GPU pixel mismatch: {x},{y}')


def verify_compositor_ppm(gpu,gop,x,y,stage):
    w,h=1280,800
    def pixels(data):
        header=re.match(rb'P6\s+1280\s+800\s+255\r?\n',data)
        if not header or len(data)!=header.end()+w*h*3:
            raise RuntimeError('Compositor PPM dimensions/size mismatch')
        return bytearray(data[header.end():])
    a,b=pixels(gpu),pixels(gop)
    if not (0<=x<w and 0<=y<h): raise RuntimeError('Cursor outside compositor')
    # Independent color probes at known window corners, away from text and cursor.
    probes={'initial':[(0,48,0x101c2c),(502,382,0x30465a),(582,312,0x32766c)],
            'drag':[(0,48,0x101c2c),(502,382,0x101c2c),(532,402,0x32766c),(582,312,0x30465a)]}
    for px,py,rgb in probes[stage]:
        i=3*(py*w+px)
        if a[i:i+3]!=rgb.to_bytes(3,'big'): raise RuntimeError(f'Compositor {stage} pixel mismatch at {px},{py}')
    digest=hashlib.sha256(a).hexdigest()
    # Only the 10x16 XOR mouse cursor rectangle may differ on the primary GOP.
    for yy in range(y,min(y+16,h)):
        start=3*(yy*w+x);end=3*(yy*w+min(x+10,w))
        a[start:end]=b[start:end]=bytes(end-start)
    if a!=b: raise RuntimeError('VirtIO compositor differs from GOP outside cursor')
    return digest
