"""adb.py <tinydroid binary> <image> [part...]: Tinydroid as the tools of somebody who writes an app see it, with the real adb: what a program does to an
app, be it under development or as people get it, what a shell may see, connections in both directions, and what Android Studio, Gradle, Flutter and React Native
send. The app is tests/dev, built three times: under development, released, and tests for it that somebody else has signed. ADB=<client>, PORT, KEEP=1: the log stays.
adb.py halves <port>: a message that comes in two halves, which the real adb does only once in a while"""
import contextlib, hashlib, os, re, select, shutil, signal, socket, statistics, struct, subprocess, sys, tempfile, threading, time, zipfile
import xml.etree.ElementTree as XML

def halves(port):
    """Between the two halves the device goes over to another app. The command has to run in the new process; a connection that cannot go on there has to end."""
    s = socket.create_connection(('127.0.0.1', port))
    s.settimeout(20)
    def message(c, a, b, d=b''): return struct.pack('<4sIIIII', c, a, b, len(d), sum(d) & 0xffffffff, struct.unpack('<I', c)[0] ^ 0xffffffff) + d
    def exactly(n):
        d = b''
        while len(d) < n:
            x = s.recv(n - len(d))
            if not x: raise EOFError
            d += x
        return d
    def get():
        c, a, b, n, _, _ = struct.unpack('<4sIIIII', exactly(24))
        return c, a, b, exactly(n)
    def shell(number, command): return message(b'OPEN', number, 0, b'shell:' + command.encode() + b'\0')
    def answers(*numbers):
        out = {n: b'' for n in numbers}
        left = set(numbers)
        while left:
            c, a, b, d = get()
            if b not in left: continue
            if c == b'WRTE': out[b] += d; s.sendall(message(b'OKAY', b, a))
            if c == b'CLSE': left.remove(b)
        return [out[n].decode().strip() for n in numbers]

    s.sendall(message(b'CNXN', 0x01000001, 4096, b'host::\0'))
    get()
    home = 'am start -a android.intent.action.MAIN -c android.intent.category.HOME'
    app = 'am start -n com.tananaev.calculator/.MainActivity'
    n, said = 1, []
    # in the middle of the header, right behind it, in the middle of the command
    for go, there, cut in [(app, 'com.tananaev.calculator', 10), (home, 'id.tinydroid.home', 24), (app, 'com.tananaev.calculator', 40)]:
        m = shell(n + 1, 'pidof ' + there)
        s.sendall(shell(n, go) + m[:cut])
        time.sleep(2)
        s.sendall(m[cut:])
        said.append(answers(n, n + 1)[1])
        n += 2
    # too much to be handed over
    s.sendall(shell(n, home) + shell(n + 1, 'echo ' + 'x' * 9000)[:8000])
    try:
        while True: get()
    except EOFError: said.append('ended')
    except socket.timeout: said.append('nobody answers')
    print(*said)

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEV, REL, HOME = 'id.tinydroid.dev', 'id.tinydroid.rel', 'id.tinydroid.home'
PAGES = {'Home': f'{HOME}/{HOME}.Home', 'Settings': 'android/tinydroid.Setup'}
def build():
    """The app, the same as people get it, and tests for it that are signed by somebody else"""
    src, out = f'{HERE}/tests/dev', {}
    newest = max(os.path.getmtime(p) for p in [f'{HERE}/tests/apk.sh', __file__, *(os.path.join(d, f) for d, _, l in os.walk(src) for f in l)])
    for n, env, change in (('dev', {}, lambda m: m), ('rel', {'RELEASE': '1'}, lambda m: m.replace(f'"{DEV}"', f'"{REL}"')), ('other', {'KEY': f'{HERE}/target/other.keystore'}, lambda m: m.replace(f'package="{DEV}"', 'package="id.tinydroid.other"'))):
        out[n] = a = f'{HERE}/target/{n}.apk'
        if os.path.exists(a) and os.path.getmtime(a) > newest: continue
        d = tempfile.mkdtemp(); shutil.copytree(src, f'{d}/a'); m = f'{d}/a/AndroidManifest.xml'; t = change(open(m).read()); open(m, 'w').write(t)
        r = subprocess.run(['bash', f'{HERE}/tests/apk.sh', f'{d}/a', a], env=os.environ | env, capture_output=True, text=True); shutil.rmtree(d)
        if r.returncode: sys.exit(f'{n}.apk: not built\n{r.stdout}{r.stderr}')
    return out

class Device:
    def __init__(self, bin, img, port, adb):
        self.dir = tempfile.mkdtemp(); self.n = self.bad = 0; self.name = f'localhost:{port}'; self.adb = adb; self.log = open(f'{self.dir}/log', 'wb')
        self.env = os.environ | {'ANDROID_ADB_SERVER_PORT': str(port + 8000), 'HOME': f'{self.dir}/home', 'ANDROID_ADB_LOG_PATH': f'{self.dir}/adb.log'}; os.mkdir(f'{self.dir}/home')
        self.args = [bin, '--sys', img, '--data', f'{self.dir}/data', '--adb', str(port), '--net', '--locale', 'en-US', '--log', '4']; self.port = port
        self.go()
    def go(self, *more):
        self.p = subprocess.Popen([*self.args, *more, '--script', 'wait 900000'], stdout=self.log, stderr=self.log, stdin=subprocess.DEVNULL)
        for _ in range(100):
            if 'connected to' in self.a('connect', self.name, dev=False)[1]: break
            time.sleep(.1)
        self.front(HOME)
    @contextlib.contextmanager
    def away(self):
        """This device is not there: something else has its port, or a new process begins with its data"""
        self.p.terminate(); self.p.wait()
        try: yield
        finally: self.go()
    def raw(self, *a, dev=True, t=40, **k): return subprocess.run([self.adb, *(['-s', self.name] if dev else []), *a], env=self.env, timeout=t, stdin=k.pop('stdin', subprocess.DEVNULL if 'input' not in k else None), stdout=subprocess.PIPE, **k)
    def a(self, *a, dev=True, **k):
        """Exit code, and everything that was said"""
        try: r = self.raw(*a, dev=dev, stderr=subprocess.STDOUT, **k)
        except subprocess.TimeoutExpired as e: return -1, 'nothing for so long: ' + (e.stdout or b'').decode(errors='replace')
        return r.returncode, r.stdout.decode(errors='replace').replace('\r\n', '\n').rstrip('\n')
    def sh(self, c, **k): return self.a('shell', c, **k)
    def out(self, c, **k): return self.sh(c, **k)[1]
    def ok(self, what, good, said=''):
        self.n += 1
        if not good: self.bad += 1; print(f'FAILED: {what}\n    ' + '\n    '.join(str(said).split('\n')[:14])[:1500], flush=True)
        return good
    def eq(self, what, a, b): return self.ok(what, a == b, f'{a!r}\nnot {b!r}')
    def like(self, what, rx, s): return self.ok(what, re.search(rx, s, re.M), s)
    def says(self, what, code, rx, *a):
        """This command, its exit code and what it says"""
        c, s = self.a(*a); return self.ok(what, c == code and re.search(rx, s, re.M), f'exit code {c}, not {code}:\n{s}' if c != code else s)
    def until(self, f, t=12):
        end = time.time() + t
        while True:
            v = f()
            if v or time.time() > end: return v
            time.sleep(.1)
    def front(self, pkg): return self.until(lambda: self.out(f'pidof {pkg}') == '4321' and re.search(f'{re.escape(pkg)}|android/tinydroid', self.out('dumpsys window | grep mCurrentFocus')), 15)
    def open(self, pkg, *extra, cls='id.tinydroid.dev.Main'):
        s = self.out(f'am start -S -n {pkg}/{cls} ' + ' '.join(extra)); return self.front(pkg) or self.ok(f'{pkg} opens', False, s + '\n' + self.out('pidof ' + pkg + '; dumpsys window | grep mCurrentFocus; logcat -d | tail -9'))
    def heard(self, rx, t=12):
        """What the app has said"""
        self.last = ''
        def look(): self.last = self.out('logcat -d -v raw -s Dev'); return re.search(rx, self.last, re.M)
        return self.until(look, t)
    def hears(self, what, rx, t=12): m = self.heard(rx, t); self.ok(what, m, self.last); return m
    @contextlib.contextmanager
    def reads(self, name, *a):
        """This command and what it has said so far"""
        f = f'{self.dir}/{name}'
        with open(f, 'wb') as o: p = subprocess.Popen([self.adb, '-s', self.name, *a], env=self.env, stdin=subprocess.DEVNULL, stdout=o, stderr=o)
        try: yield p, lambda: open(f, encoding='utf-8', errors='replace').read().replace('\r\n', '\n')
        finally: p.kill(); p.wait()
    def picture(self):
        """Width, height, and the colour of a point"""
        b = self.raw('exec-out', 'screencap').stdout; w, h = struct.unpack('<II', b[:8]); return w, h, lambda x, y: tuple(b[16 + (y * w + x) * 4:][:3])
    def service(self, name, d=b''):
        """A service of the device, spoken to through the adb server as ddmlib does it"""
        with socket.create_connection(('127.0.0.1', int(self.env['ANDROID_ADB_SERVER_PORT'])), 20) as s:
            for m in (b'host:transport:' + self.name.encode(), name):
                s.sendall(b'%04x' % len(m) + m); r = s.recv(4)
                if r != b'OKAY': return f'{r} {s.recv(999)}'
            s.sendall(d); o = b''
            while (b := s.recv(4096)): o += b
            return o.decode(errors='replace').rstrip('\n')
    def end(self):
        self.a('disconnect', dev=False); self.a('kill-server', dev=False); self.p.send_signal(signal.SIGTERM); self.p.wait(); self.log.close(); t = open(f'{self.dir}/log', errors='replace').read()
        for l in [l for l in t.split('\n') if re.search('panicked|SIGSEGV', l)][:5]: print(l)
        shutil.copy(f'{self.dir}/log', '/tmp/adb-dev.log'); shutil.rmtree(self.dir)

class Page:
    """The screen as a browser gets it from --serve: a web socket"""
    def __init__(self, port):
        self.s = socket.create_connection(('127.0.0.1', port), 10); h = f'127.0.0.1:{port}'; b = b''
        self.s.sendall(f'GET /ws HTTP/1.1\r\nHost: {h}\r\nOrigin: http://{h}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n'.encode())
        while not b.endswith(b'\r\n\r\n'): b += self.get(1)
    def get(self, n):
        d = b''
        while len(d) < n:
            x = self.s.recv(n - len(d))
            if not x: raise EOFError
            d += x
        return d
    def say(self, t): b = t.encode(); self.s.sendall(bytes([0x81, 0x80 | len(b), 0, 0, 0, 0]) + b)
    def picture(self, t):
        """How long the next one takes, at most this many seconds"""
        a = time.time(); seen = False
        while (left := a + t - time.time()) > 0 and select.select([self.s], [], [], left)[0]:
            k, n = self.get(2); b = self.get(n if n < 126 else int.from_bytes(self.get(2 if n == 126 else 8), 'big'))
            # (its first piece begins with the width of the screen, sound with 0)
            if k & 15 == 2: seen = b[:2] != b'\0\0'
            if k & 15 != 1 and k & 128 and seen: self.say('ok'); return time.time() - a
        return t
    def shows(self, x, y, want, t=8):
        """Does somebody at the page see this colour there within so many seconds?"""
        end, m = time.time() + t, b''
        while (left := end - time.time()) > 0 and select.select([self.s], [], [], left)[0]:
            k, n = self.get(2); b = self.get(n if n < 126 else int.from_bytes(self.get(2 if n == 126 else 8), 'big'))
            if k & 15 not in (0, 2): continue
            m += b
            if not k & 128: continue
            b, m = m, b''
            if b[:2] == b'\0\0': continue
            # where the piece lies, then its rows as runs: a number and one colour, or with the highest bit a number and that many colours
            self.say('ok'); _, _, l, u, w, h = struct.unpack('<6H', b[:12]); d = memoryview(b[12:]).cast('I'); i = 0
            for r in range(u, u + h):
                q = l
                while q < l + w:
                    n = d[i] & 0xffff if d[i] >> 31 else d[i]
                    if r == y and q <= x < q + n and d[i + 1 + (x - q if d[i] >> 31 else 0)].to_bytes(4, 'little')[:3] == bytes(want): return True
                    i += 1 + (n if d[i] >> 31 else 1); q += n
        return False
def quiet(d):
    """A device at rest sleeps, and nobody has to wait until something else would have moved: not whoever sends a command, after which nothing more comes, and no finger on the page"""
    with d.away():
        d.go('--serve', str(d.port + 1)); d.open(DEV, '--es do still'); d.hears('a page at rest', '^still$')
        p = Page(d.port + 1); l = {'a command': [], 'a finger on the page': []}
        while p.picture(1) < 1: pass
        def took(what, f): a = time.time(); f(); l[what].append(round(time.time() - a, 2)); p.picture(.3)
        # (it takes some seconds until there is nothing left that it looks after)
        for _ in range(3):
            time.sleep(5); took('a command', lambda: d.service(b'shell:dumpsys window'))
            time.sleep(5); [took('a finger on the page', lambda: (p.say(f't {a} 300 600'), p.picture(3))) for a in (0, 1)]
        for k, v in l.items(): d.ok(f'at rest: {k}', max(v) < .4, v)
        p.s.close(); d.p.terminate(); d.p.wait()
def hands(d):
    """What a program does to an app, be it under development or as people get it"""
    asks = lambda: re.search('mCurrentFocus=.*tinydroid.Ask', d.out('dumpsys window'))
    d.says('input on the home screen', 0, '^$', 'shell', 'input keyevent WAKEUP')
    d.says('uiautomator on the home screen', 0, 'dumped to: /sdcard/window_dump.xml', 'shell', 'uiautomator dump')
    for p, n in (DEV, ''), (REL, 'released: '):
        d.open(p)
        d.says(f'{n}input: tap', 0, '^$', 'shell', 'input tap 200 200'); d.hears(f'{n}the button hears it', '^pressed 1$')
        d.says(f'{n}input: a finger in steps', 0, '^$', 'shell', 'input motionevent DOWN 200 200; input motionevent UP 200 200'); d.hears(f'{n}and that', '^pressed 2$')
        d.says(f'{n}cmd input', 0, '^$', 'shell', 'cmd input tap 200 200'); d.hears(f'{n}and that, too', '^pressed 3$')
        d.sh('input tap 200 540; input text a%sb'); d.says(f'{n}uiautomator dump', 0, 'dumped to', 'shell', 'uiautomator dump /sdcard/x.xml')
        t = {x.get('text'): x for x in XML.fromstring(d.out('cat /sdcard/x.xml')).iter('node')}
        d.ok(f'{n}what is on the screen', {'pressed 3', 'a b'} <= set(t) and t['pressed 3'].get('package') == p, list(t))
        d.like(f'{n}its views', 'android.widget.EditText', d.out('dumpsys activity top'))
        # whoever takes this for a phone closes its keyboard with Back
        up = lambda: (d.out('dumpsys input_method | grep -o mInputShown=.*'), bool(d.front(p))); d.eq(f'{n}who writes has a keyboard', up(), ('mInputShown=true', True)); d.sh('input keyevent 4'); d.eq(f'{n}Back closes it, and nothing else', up(), ('mInputShown=false', True)); d.sh('input tap 200 540; input keyevent 111'); d.eq(f'{n}so does Escape', up(), ('mInputShown=false', True))
        d.says(f'{n}monkey: events', 0, '^Events injected: 60$', 'shell', f'monkey -p {p} -s 7 --throttle 5 60')
        d.sh('input tap 200 540')
        d.sh(f'am start -n {p}/id.tinydroid.dev.Main --es do ask'); d.ok(f'{n}the question is there', d.until(asks), d.out('dumpsys window'))
        d.sh('input keyevent 4'); d.eq(f'{n}it lies above the keyboard, and Back takes neither away', (bool(asks()), up()[0]), (True, 'mInputShown=true'))
        d.out('uiautomator dump /sdcard/x.xml'); b = [x.get('bounds') for x in XML.fromstring(d.out('cat /sdcard/x.xml')).iter('node') if x.get('text', '').upper() == 'ALLOW']
        x = [int(v) for v in re.findall(r'\d+', b[0])] if b else [0] * 4; d.says(f'{n}a question above the app', 0, '^$', 'shell', f'input tap {(x[0] + x[2]) // 2} {(x[1] + x[3]) // 2}'); d.hears(f'{n}and its answer', '^allowed true$')
        # whoever sends something waits for those who hear it, and is told what they have answered
        sent = lambda *a: d.out(' '.join([f"am broadcast -n '{p}/id.tinydroid.dev.Main$Hears'", *a])).split('\n')[-1]; d.eq(f'{n}am broadcast', (sent("--es text 'ñ €'"), sent()), ('Broadcast completed: result=7, data="ñ €"', 'Broadcast completed: result=7'))
        d.open(p); d.sh('input keyevent 4'); d.ok(f'{n}without a keyboard Back goes back', d.front(HOME), d.out('dumpsys window'))
        d.open(p); d.eq(f'{n}also from one that goes', (sent('--ez home true'), bool(d.front(HOME))), ('Broadcast completed: result=7', True))
    # what comes while the device goes over to another app is not lost
    d.sh('input keyevent HOME'); d.says('a command between two apps', 0, '^Starting: ', 'shell', f'am start -n {REL}/id.tinydroid.dev.Main'); d.ok('and it is done', d.front(REL), d.out('dumpsys window'))
    d.says('monkey that only opens an app', 0, '^Events injected: 1$', 'shell', f'monkey -p {DEV} -c android.intent.category.LAUNCHER 1'); d.ok('and it is there', d.front(DEV), d.out('dumpsys window')); d.eq('a picture', d.picture()[:2], (720, 1280))
def roomy(d):
    """A device that may take a lot of memory is in no hurry to save any: what an app has just opened with stays there at first, and it sees a phone that has enough"""
    def rests(): d.open(DEV); time.sleep(6); return int(re.search(r'([\d,]+)K: \S+ \(pid 4321\)', d.out('dumpsys meminfo'))[1].replace(',', '')) >> 10
    sees = 'getprop ro.config.low_ram; getprop dalvik.vm.heapgrowthlimit; head -1 /proc/meminfo'; saves, small = rests(), d.out(sees).split()
    with d.away():
        for mb in '1024', '0':
            d.go('--budget', mb); has = rests(); d.ok(f'--budget {mb}: at rest it keeps what it has', has > 1.5 * saves, (has, saves)); d.eq(f'--budget {mb}: the phone that apps see', (d.out(sees).split(), small), (['false', '256m', 'MemTotal:', '4194304', 'kB'], ['true', '64m', 'MemTotal:', '524288', 'kB']))
            d.p.terminate(); d.p.wait()
def calm(d):
    """But what nobody has touched for a while is packed there, too, and all of it is as it was when somebody needs it again"""
    took = lambda: int(re.search(r'([\d,]+)K: \S+ \(pid 4321\)', d.out('dumpsys meminfo'))[1].replace(',', '')) >> 10
    with d.away():
        for mb in '1024', '0':
            d.go('--budget', mb); d.open(DEV, '--es do keeps --ei mb 80'); m = d.hears(f'--budget {mb}: an app that keeps 80 MB', r'^keeps (-?\d+)$'); has = took()
            d.ok(f'--budget {mb}: what nobody needs gets smaller', d.until(lambda: took() * 2 < has, 45), (has, took()))
            d.sh(f'am start -n {DEV}/id.tinydroid.dev.Main --es do counts'); d.hears(f'--budget {mb}: and all of it is as it was', f'^counts {m and m[1]}$'); d.sh('input tap 200 200'); d.hears(f'--budget {mb}: the app goes on', '^pressed 1$')
            d.p.terminate(); d.p.wait()
def scripts(d):
    """The commands of --script"""
    with d.away(): scripted(d)
def scripted(d):
    def run(apk, s): r = subprocess.run([*d.args[:3], '--data', d.dir + '/script', '--no-adb', apk, '--script', s], capture_output=True, text=True, timeout=60); return r.returncode, r.stdout + r.stderr
    for n in 'dev', 'rel': c, s = run(APK[n], 'until Main 9000; wait 300; tap 200 200; wait 300; key 4; wait 200; mem'); d.ok(f'{n}: a script taps', c == 0 and 'Dev: pressed 1' in s, s[-900:])
    for x in ('tap 200 200', 'press 200 200 10', 'release 1 1', 'swipe 1 1 2 2 100', 'key 4', 'text a', 'hold 4 10', 'open 200 200', 'finger 1 1 1 2 2 1 1', 'roam 3 1', 'views'):
        c, s = run(APK['rel'], f'until Main 9000; wait 100; {x}; say still there'); d.ok(f'released: script, {x.split()[0]}', c == 0 and '== still there' in s and not re.search('^error: ', s, re.M), s[-900:])

def instrument(d):
    """`am instrument`, as Gradle and Android Studio run it"""
    T = 'id.tinydroid.dev.Tests'; run = lambda o, p=DEV: d.sh(f'am instrument -w {o} {p}/{T}')
    def results(s):
        """What ddmlib makes of the raw form: a name for each test, and how it ended"""
        o, k = {}, {}
        for l in s.split('\n'):
            m = re.match(r'INSTRUMENTATION_STATUS: (\w+)=(.*)', l)
            if m: k[m[1]] = m[2]
            m = re.match(r'INSTRUMENTATION_STATUS_CODE: (-?\d+)$', l)
            if m: o[k.get('test')] = int(m[1]); k = {}
        return o
    c, s = run('-r -e package id.tinydroid.dev --no-window-animation'); good = dict.fromkeys(('tap', 'tree', 'keys', 'shell', 'picture'), 0) | {'wrong': -2}
    d.eq('instrument -r: every test and how it ended', (c, results(s)), (0, good)); d.like('instrument -r: how many', '^INSTRUMENTATION_STATUS: numtests=6$', s); d.like('instrument -r: the end', r'\AINSTRUMENTATION_STATUS: class=(.|\n)*^INSTRUMENTATION_CODE: -1\Z', s); d.like('instrument -r: the trace of a failure', '^INSTRUMENTATION_STATUS: stack=java.lang.AssertionError: expected:<two> but was:<one>\n\tat ', s)
    c, s = run(''); d.like('instrument: for people', r'^id.tinydroid.dev.Tests:\.+\nError in wrong:\njava.lang.AssertionError(.|\n)*^Tests run: 6,  Failures: 1$', s)
    d.like('instrument: one test', '^OK \\(1 tests\\)$', run(f'-e class {T}#tap')[1])
    # the same as a protocol buffer: (number, value) for each field
    def fields(b):
        o, i = [], 0
        def num():
            nonlocal i; v = n = 0
            while True:
                v |= (b[i] & 127) << n; n += 7; i += 1
                if b[i - 1] < 128: return v
        while i < len(b):
            t = num(); v = num(); 
            if t & 7 == 2: v, i = b[i:i + v], i + v
            else: assert t & 7 == 0
            o.append((t >> 3, v))
        return o
    zig = lambda v: v >> 1 ^ -(v & 1); entries = lambda b: {dict(fields(e))[1].decode(): dict(fields(e)).get(2) or zig(dict(fields(e)).get(3, 0)) for _, e in fields(b)}
    b = d.raw('exec-out', f'am instrument -w -m {DEV}/{T}').stdout; got, last = {}, None
    try:
        for n, v in fields(b):
            v = dict(fields(v))
            if n == 1: got[entries(v[4])['test'].decode()] = zig(v.get(3, 0))
            else: last = (v.get(1, 0), zig(v.get(3, 0)), b'Tests run: 6' in entries(v[4])['stream'])
    except (KeyError, IndexError, AssertionError) as e: got = f'{e!r} in {b[:300]}'
    d.eq('instrument -m', (got, last), (good, (0, -1, True)))
    c, s = run('-r', REL); d.eq('released: its tests, by whoever made it', (c, results(s)), (0, good))
    # by somebody else
    no = f'Permission Denial: starting instrumentation ComponentInfo{{id.tinydroid.other/{T}}} from pid=\\d+, uid=\\d+ not allowed because package id.tinydroid.other does not have a signature matching the target {DEV}'.replace('{', '\\{').replace('}', '\\}')
    d.says('tests that somebody else has signed', 255, f'^INSTRUMENTATION_STATUS: Error={no}\nINSTRUMENTATION_STATUS: id=ActivityManagerService\nINSTRUMENTATION_STATUS_CODE: -1\n(.|\n)*^java.lang.SecurityException: {no}$', 'shell', f'am instrument -w -r id.tinydroid.other/{T}')
    # nor by a way round `am instrument`
    A = f'{d.dir}/way/data/app'; os.makedirs(A); shutil.copy(APK['dev'], A); shutil.copy(APK['other'], A); run = lambda o: (lambda r: r.stdout + r.stderr)(subprocess.run([*d.args[:3], '--data', f'{d.dir}/way', '--no-adb', '--open', o, '--script', 'wait 1500'], capture_output=True, text=True, timeout=60))
    with d.away(): run(''); s = run(f'/data/app/dev.apk intent:#Intent;action=tinydroid.instrument;component=id.tinydroid.other/{T};end')
    d.ok('tests that somebody else has signed, another way', 'I instrument: ' not in s and 'does not have a signature matching' in s and 'Dev: open' in s, s[-1500:])
    d.says('tests that are not there', 1, f'^INSTRUMENTATION_FAILED: {DEV}/{DEV}.None$|^android.util.AndroidException: INSTRUMENTATION_FAILED: {DEV}/{DEV}.None$', 'shell', f'am instrument -w {DEV}/.None')

def beside(d):
    """A helper that has nothing to show looks at the app in front, as tools for tests want it: that app stays there, and hears nothing of it"""
    H = 'id.tinydroid.beside'; d.says('install a helper', 0, '^Success$', 'install', '-r', helper()); start = lambda o='': f'am instrument -w {o} {H}/.Helper'; CRASH = 'INSTRUMENTATION_RESULT: shortMsg=Process crashed.\nINSTRUMENTATION_CODE: 0\n'
    def ask(q, name='beside.sock'):
        """One question for one that serves"""
        P = d.a('forward', 'tcp:0', name if ':' in name else f'localabstract:{name}')[1]
        if not P.isdigit(): return P
        try:
            with socket.create_connection(('127.0.0.1', int(P)), 20) as s:
                s.sendall(q.encode() + b'\n'); b = b''
                while (x := s.recv(65536)): b += x
                return b.decode()
        except OSError as e: return repr(e)
        finally: d.a('forward', '--remove', f'tcp:{P}')
    @contextlib.contextmanager
    def serves(o='', name='beside.sock'):
        with d.reads(f'{name}{time.time()}', 'shell', start(f'-e socket {name} {o}')) as h:
            d.ok('it says that it is there while it runs', d.until(lambda: 'INSTRUMENTATION_STATUS_CODE: 2\n' in h[1]()) and h[0].poll() is None, h[1]()); yield h
    ends = lambda h, t=12: d.until(lambda: h[0].poll() is not None, t)
    same = lambda what, n: d.eq(f'{what}: the app is still there', (d.out(f'pidof {DEV}'), len(re.findall(f'^open {DEV}$', d.out('logcat -d -v raw -s Dev'), re.M)), f'pressed {n}' in d.out('uiautomator dump /dev/tty')), ('4321', 1, True))
    # whoever has brought it looks whether it is still the same: if not he brings it again, which would end the one that runs
    at = d.out(f'pm path {H}'); d.like('it lies where every phone has it', r'\Apackage:/data/app/[^/]+/base\.apk\Z', at); d.says('and can be pulled from there', 0, '1 file pulled', 'pull', at[8:], f'{d.dir}/h.apk'); d.ok('the same as it came', open(f'{d.dir}/h.apk', 'rb').read() == open(helper(), 'rb').read())
    # it looks once
    d.out(f'am force-stop {DEV}'); d.front(HOME); d.like('the home screen, too', f'^INSTRUMENTATION_RESULT: saw={HOME}\\|.*\nINSTRUMENTATION_CODE: 7$', d.out(start())); d.out('logcat -c'); d.open(DEV); d.sh('input tap 200 200'); d.hears('the app in front', '^pressed 1$')
    d.eq('it looks at the app in front', d.sh(start()), (0, f'INSTRUMENTATION_RESULT: saw={DEV}|Dev|PRESS|pressed 1\nINSTRUMENTATION_CODE: 7')); same('after that', 1); d.eq('nothing is left of it', d.sh(f'pidof {H}'), (1, ''))
    b = d.raw('exec-out', f'am instrument -w -m {H}/.Helper').stdout; d.ok('the same as a protocol buffer', b[:1] == b'\x12' and f'saw'.encode() in b and DEV.encode() in b, b)
    d.eq('many times', [d.out(start()).split('|')[-1] for _ in range(5)], ['pressed 1\nINSTRUMENTATION_CODE: 7'] * 5)
    # it stays, and is asked
    with serves('-e secret s3cr3t') as h:
        d.eq('word for word', h[1](), 'INSTRUMENTATION_STATUS: ready=beside.sock\nINSTRUMENTATION_STATUS: secret=s3cr3t\nINSTRUMENTATION_STATUS_CODE: 2\n'); d.ok('nobody else hears that', 's3cr3t' not in d.out('logcat -d'), d.out('logcat -d | grep s3cr3t'))
        d.eq('whoever comes from adb is the shell', ask('who'), '2000 2000'); p = d.out(f'pidof {H}'); d.ok('a process of its own', p.isdigit() and p != '4321', p); d.eq('and it knows that', ask('process'), f'{p} {H} {H} {H} Application'); d.like('ps', f'^u0_a85 +{p} .* {H}$', d.out('ps -A'))
        d.eq('eyes', ask('tree'), f'{DEV}|Dev|PRESS|pressed 1'); d.eq('it cannot look for nothing', ask('forget'), 'refused'); d.eq('fingers', ask('tap 200 200'), 'true'); d.hears('and the app feels them', '^pressed 2$'); d.eq('it writes', ask('write a b'), 'true'); d.eq('and sees that', ask('tree'), f'{DEV}|Dev|PRESS|pressed 2|a b'); d.eq('Back is for the keyboard first', (ask('tap 200 540'), ask('key 4'), ask('tree')), ('true', 'true', f'{DEV}|Dev|PRESS|pressed 2|a b')); d.eq('a picture', ask('picture'), '720x1280'); d.eq('a lot to say', len(ask('much 700000')), 700000)
        # another computer asks a lot meanwhile: everybody hears his own answers, and no others
        two = lambda *a: subprocess.run([d.adb, *a], env=d.env | {'ANDROID_ADB_SERVER_PORT': str(d.port + 8001)}, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60).stdout
        two('connect', d.name); d.eq('somebody else', two('-s', d.name, 'shell', 'i=0; while [ $i -lt 99 ]; do am get-current-user; i=$((i+1)); done').split(), ['0'] * 99); two('kill-server'); d.ok('that was not for it', h[0].poll() is None and h[1]().count('\n') == 3, h[1]())
        # another one of the same name takes its place
        with serves() as i:
            d.ok('the one before has ended', ends(h), h[1]()); d.ok('and that is said', h[1]().endswith(CRASH), h[1]()); d.eq('the new one answers', ask('who'), '2000 2000'); same('a new one', 2)
            ask('quit'); d.ok('it ends by itself', ends(i) and i[0].returncode == 0 and i[1]().endswith('INSTRUMENTATION_RESULT: said=goodbye\nINSTRUMENTATION_CODE: 3\n'), i[1]()); same('at the end', 2)
    with serves() as h: d.says('am force-stop', 0, r'\A\Z', 'shell', f'am force-stop {H}'); d.eq('it is gone at once', d.sh(f'pidof {H}'), (1, '')); d.ok('and that is said, too', ends(h) and h[1]().endswith(CRASH), h[1]()); same('force-stop', 2)
    with serves() as h: ask('fall'); d.ok('it falls alone', ends(h) and h[1]().endswith(CRASH), h[1]()); same('a fall', 2)
    d.says('without -w nobody waits', 0, r'\A\Z', 'shell', f'am instrument -e socket later.sock {H}/.Helper'); d.eq('and it is there', d.until(lambda: re.fullmatch('2000 2000', ask('who', 'later.sock'))) is not None, True); same('without -w', 2); d.out(f'am force-stop {H}')
    # what a process has only once belongs to the app: this one may not do without TLS, the app may. And it sees how views are called, as every tool for tests does without asking for that
    d.out(f'pm revoke {DEV} android.permission.READ_CONTACTS')
    with serves():
        d.out(f'am start -n {DEV}/id.tinydroid.dev.Main --es do get --es url http://127.0.0.1:9/'); d.hears('the rules of the app for the network', '^get: java.net.ConnectException'); d.ok('the names of its views', 'android:id/content' in ask('ids').split(), ask('ids'))
        d.out(f'am start -n {DEV}/id.tinydroid.dev.Main --es do ask'); d.ok('the buttons of a question', d.until(lambda: {'android:id/message', 'android:id/button1', 'android:id/button2'} <= set(ask('ids').split())), ask('ids')); d.eq('it presses one', ask('press android:id/button1'), 'true'); d.hears('and the app hears the answer', '^allowed true$')
    # it brings a keyboard, for what no key has: somebody chooses it, and says by broadcasts what it is to write. It goes when the helper goes
    B, OURS, T = f'{H}/.Board', 'tinydroid/.Ime', 'ñandú ¿€? 你好 😀'; chosen = lambda: d.out('settings get secure default_input_method'); ends_with = lambda s: d.ok(f'the field has {s}', d.until(lambda: ask('tree').endswith('|' + s)), ask('tree'))
    word = lambda *t, to='Word': d.out(f"am broadcast -n '{H}/.Board${to}'" + ''.join(f" --es text '{x}'" for x in t)).split('\n')[-1].removeprefix('Broadcast completed: ')
    d.open(DEV); d.sh('input tap 200 540'); d.eq('nobody is there', (d.out('ime list -s'), word()), (OURS, 'result=0'))
    with serves():
        d.eq('nobody has chosen its keyboard', (d.out('ime list -s').split('\n'), chosen(), word()), ([OURS, B], OURS, 'result=1'))
        d.eq('somebody does', d.sh(f'ime enable {B} && ime set {B}'), (0, f'Input method {B}: already enabled for user #0\nInput method {B} selected for user #0')); d.eq('and it is the one', chosen(), B)
        d.eq('it has the field', d.until(lambda: word() == 'result=0, data=""'), True); d.eq('it writes what no key has', word(T), f'result=0, data="{T}"'); ends_with(T); d.sh('input text ab'); d.eq('others still write, too', d.until(lambda: word() == f'result=0, data="{T}ab"'), True)
        d.eq('what it has not for others', word('x', to='Inside'), 'result=0'); d.eq('that has written nothing', word(), f'result=0, data="{T}ab"'); d.out(f"am start -n '{DEV}/id.tinydroid.dev.Main$Secret'"); d.eq('a page without a field', d.until(lambda: word() == 'result=2'), True)
        d.out(f'am start --activity-clear-top -n {DEV}/id.tinydroid.dev.Main'); d.eq('back in the field', d.until(lambda: word() == f'result=0, data="{T}ab"'), True); d.eq('one that nobody knows', d.sh('ime set a.b/.C'), (255, 'Unknown input method a.b/.C cannot be selected for user #0')); d.eq('changes nothing', chosen(), B)
        d.eq('ours again', (d.sh(f'ime set {OURS}')[0], chosen(), d.until(lambda: word() == 'result=1')), (0, OURS, True)); d.sh(f'ime set {B}'); d.eq('and that one again', d.until(lambda: word('ü') == f'result=0, data="{T}abü"'), True); d.out(f'am force-stop {H}')
    d.eq('it takes its keyboard along', (chosen(), d.out('ime list -s'), word()), (OURS, OURS, 'result=0')); d.sh('input text c'); d.ok('and the app takes text as before', d.until(lambda: 'abüc"' in d.out('uiautomator dump /dev/tty')), d.out('uiautomator dump /dev/tty'))
    # whoever stops it hears so when all of it is gone, and not before, however much the app in front has to do: he asks for the rest in the same breath
    left = f'settings get secure default_input_method; ime list -s; pidof {H}'; busy = lambda n: (d.until(lambda: chosen() == OURS), d.sh(f'ime set {B}'), d.out(f'am start -n {DEV}/id.tinydroid.dev.Main --es do busy --es tag {n}'), d.hears('the app in front has a lot to do', f'^busy {n}$'))
    with serves(): busy(1); d.eq('stopped, and nothing of it is left', d.out(f'am force-stop {H}; {left}').split('\n'), [OURS, OURS])
    with d.reads('ends', 'shell', f'{start("-e socket beside.sock")}; {left}') as h: d.until(lambda: 'STATUS_CODE: 2' in h[1]()); busy(2); ask('quit'); d.ok('the same for whoever waits until it ends by itself', ends(h) and h[1]().endswith(f'_CODE: 3\n{OURS}\n{OURS}\n'), h[1]())
    # what one has left open is closed when it ends, and not once more when somebody else has its number
    with serves(): d.eq('files that it leaves open', ask('leave 200'), 'left'); d.out(f'am force-stop {H}')
    d.out(f'am start -n {DEV}/id.tinydroid.dev.Main --es do hold'); d.hears('those of the app stay open', '^held 300$'); s = d.out('logcat -d -s System'); d.ok('and no finalizer falls over that', 'finalizer' not in s, s)
    # keys do what they do on a phone, also those that end all this, home and back on the last page: whoever has pressed one hears that before
    for k in (3, 4, 4, 4):
        with serves() as h: d.eq(f'key {k}', ask(f'key {k}'), 'true'); d.ok(f'key {k}: the home screen', d.front(HOME), d.out('dumpsys window | grep mCurrentFocus')); d.ok(f'key {k}: it ends with the process', ends(h), h[1]())
        d.open(DEV)
    # a page for the screen goes along to the next process, and the device draws until the answer is there
    d.p.terminate(); d.p.wait(); d.go('--serve', str(d.port + 1))
    for n, look in (('nobody looks', contextlib.nullcontext), ('somebody looks', lambda: Look(d))):
        d.open(DEV)
        with look() as l, serves() as h:
            if l: l.same('the page shows the app')
            d.eq(f'a page, and {n}: a button, and home', (ask('tap 200 200'), ask('key 3 150')), ('true', 'true')); d.ok(f'{n}: the home screen', d.front(HOME), d.out('dumpsys window | grep mCurrentFocus')); d.ok(f'{n}: it ends with the process', ends(h), h[1]())
            if l: l.same('and then the home screen')
    with d.away(): pass
    # another app comes, and with it another process
    d.open(DEV)
    with serves() as h: d.open(REL); d.ok('it ends with the process', ends(h), h[1]())
    d.eq('and still lies in the same place', d.out(f'pm path {H}'), at); d.eq('all of it', d.out(f'wc -c < {at[8:]}'), str(os.path.getsize(helper())))
    with serves(): d.eq('released: fingers', ask('tap 200 200'), 'true'); d.hears('released: and the app feels them', '^pressed 1$'); d.eq('released: eyes', ask('tree'), f'{REL}|Dev|PRESS|pressed 1')
    # one that listens at a port, asked by a tool that thinks that it stays: it begins anew beside the next app, and whoever asks meanwhile waits for that
    P = 'tcp:7009'; app = lambda p: f'am start -W -n {p}/id.tinydroid.dev.Main'; there = lambda: ask('tree', P).split('|')[0]; gone = lambda: d.until(lambda: d.sh(f'pidof {H}')[0] == 1)
    def goes_on(how):
        for what, c, p in (('another app', app(REL), REL), ('that one stops', f'am force-stop {REL}', HOME), ('the first one', app(DEV), DEV), ('home', 'input keyevent 3', HOME), ('and back', app(DEV), DEV)): d.sh(c); d.eq(f'{how}: {what}', (d.front(p) and True, there()), (True, p))
        d.eq(f'{how}: it opens an app itself, and says so', ask(f'open {REL}', P), 'opens'); d.eq(f'{how}: and is there again', (d.front(REL) and True, there()), (True, REL))
        d.eq(f'{how}: also when it has said something else before', (ask(f'hear open {DEV}', P), d.front(DEV) and True, there()), ('heard, opens', True, DEV)); d.open(REL)
        d.eq(f'{how}: two changes, one after the other', (d.sh(f'am force-stop {REL}; {app(DEV)}')[0], there()), (0, DEV))
        for p, q in ((DEV, REL), (REL, REL), (REL, DEV)): s = ask(f'instead {p} {q}', P); d.front(q); time.sleep(1); d.eq(f'{how}: it stops {p} and opens {q} at once', (s, d.front(q) and True, there()), ('opens', True, q)); d.open(q)
    d.open(DEV); d.says('in the background nobody waits for it', 0, r'\A\Z', 'shell', f'{start("-e port 7009")} >/dev/null 2>&1 &'); d.eq('it is there', d.until(lambda: there() == DEV), True)
    d.eq('it sees what is installed, as its manifest says', ask(f'sees {REL}', P), 'true true'); d.out(f'am start -n {DEV}/id.tinydroid.dev.Main --es do sees --es pkg {REL}'); d.hears('and the app does not see it for that', '^sees false false$'); goes_on('in the background')
    # whoever has called the one before thinks that it is still the same, also before he has called the new one
    beside = lambda p: (d.front(p) and True, there()); d.sh(app(REL)); d.eq('beside the other app', beside(REL), (True, REL)); n = d.out(f'pidof {H}'); d.out(f'{start("-e port 7009")} >/dev/null 2>&1 &'); d.eq('a new one', d.until(lambda: d.out(f'pidof {H}') not in ('', n)), True); d.sh(app(DEV)); d.eq('it goes on like the one before', beside(DEV), (True, DEV))
    with d.reads('port', 'shell', start('-e port 7009')) as h: d.eq('a new one takes its place', d.until(lambda: there() == DEV), True); goes_on('somebody waits'); d.ok('and still waits', h[0].poll() is None, h[1]()); d.out(f'am force-stop {H}'); d.ok('until it ends', ends(h), h[1]())
    # it is to begin while one app makes way for the next: beside that one
    for c, p in ((f'am start -n {REL}/id.tinydroid.dev.Main', REL), (f'am start -S -n {DEV}/id.tinydroid.dev.Main', DEV)):
        for how, b in (('somebody waits', start('-e port 7009')), ('nobody waits', f'am instrument -e port 7009 {H}/.Helper'), ('in the background', f'{start("-e port 7009")} >/dev/null 2>&1 &')):
            d.open(DEV)
            with d.reads('between', 'shell', f'{c}; {b}'): d.eq(f'between two apps, {how}: {c}', d.until(lambda: there() == p), True)
            d.out(f'am force-stop {H}')
    d.open(REL); d.eq('then it does not come back', (d.sh(f'pidof {H}'), ask('tree', P)), ((1, ''), ''))
    d.out(f'{start("-e port 7009")} >/dev/null 2>&1 &'); d.eq('nobody has asked this one', d.until(lambda: d.sh(f'pidof {H}')[0] == 0), True); d.open(DEV); d.eq('it ends with the process', gone(), True)
    d.out(f'{start("-e port 7009")} >/dev/null 2>&1 &'); d.eq('one more', d.until(lambda: there() == DEV), True); d.a('uninstall', H); d.eq('it goes with its package', gone(), True); d.says('one that is gone', 1, 'INSTRUMENTATION_FAILED', 'shell', start())

def shell(d):
    """An ordinary shell: what it sees of apps and of the system, and `run-as`"""
    no = lambda what, c: d.says(f'closed: {what}', 1, 'Permission denied', 'shell', c)
    d.open(DEV); d.open(REL); d.eq('nobody is root', d.out('id -u; ls /system/bin/su /system/xbin/su /sbin/su 2>/dev/null; which su; getenforce'), '2000\nEnforcing')
    for p in (DEV, REL): no('the folder of an app', f'ls /data/data/{p}'); no('by its other name', f'ls /data/user/0/{p}/files'); no('to write there', f'echo x > /data/data/{p}/x'); no('to go there', f'cd /data/data/{p} || exit 1')
    for p in ('/data', '/data/data', '/data/user/0', '/data/app', '/data/system', '/data/system/apps', '/data/cache', '/data/misc', '/data/local', '/data/property', '/data/../data/system'): no(p, f'ls {p}')
    for c in ('cat /data/system/packages.xml', 'cp -r /data/system /sdcard/s', 'find /data/system', 'mkdir /data/x', 'rm -r /data/system/apps', 'touch /data/app/x', f'mv /data/data/{REL} /sdcard/r', 'cat /proc/self/fd/9', 'cat /proc/4321/maps', 'sed -i s/a/b/ /data/system/prefs'): no(c, c)
    d.like('closed: pull', 'Permission denied', d.a('pull', f'/data/data/{REL}', d.dir)[1]); d.like('closed: push', 'Permission denied', d.a('push', APK['dev'], f'/data/data/{REL}/x')[1]); d.eq('closed: nothing was written', d.out('ls /sdcard/s /sdcard/r 2>/dev/null'), '')
    d.says('the apps themselves can be read', 0, '^[1-9][0-9]*$', 'shell', f'wc -c < $(pm path {REL} | cut -d: -f2)'); d.says('and pulled', 0, '1 file pulled', 'pull', d.out(f'pm path {REL}').split(':')[1], f'{d.dir}/x.apk')
    d.eq('chmod', d.out('cd /data/local/tmp; echo a > r; for m in 640 u+x,g-r -x a=r; do chmod $m r; stat -c %a r; done; [ -r r ] && [ ! -w r ] && echo fixed; mkdir -p k/l; echo a > k/l/m; chmod -R go=,u=rwX k; stat -c %a k k/l k/l/m; rm -rf r k; chmod u+y . 2>&1').split('\n'), ['640', '700', '600', '444', 'fixed', '700', '700', '600', "chmod: bad mode 'u+y'"])
    d.says('a place for everybody', 0, '^a$', 'shell', 'mkdir -p /data/local/tmp/q; echo a > /data/local/tmp/q/a; cat /data/local/tmp/q/a; rm -r /data/local/tmp/q')
    d.like('what runs', f'^u0_a85 +4321 .*{REL}$', d.out('ps -A')); d.like('and its state', '^Name:', d.out('cat /proc/4321/status'))
    # run-as
    d.eq('run-as: who and where', d.out(f'run-as {DEV} id -u; run-as {DEV} pwd'), f'10085\n/data/user/0/{DEV}')
    d.eq('run-as: files', d.out(f"run-as {DEV} sh -c 'echo one > files/a; cat files/a; ls /data/data/{DEV}/files'"), 'one\na'); d.says('run-as: input', 0, '^3$', 'shell', f"printf 'a\nb\nc\n' | run-as {DEV} sh -c 'cat > files/b; wc -l < files/b'")
    d.eq('run-as: a shell that reads commands', d.a('shell', f'run-as {DEV}', input=b'id -u\ncat files/a\nexit 3\n'), (3, '10085\none'))
    d.eq('run-as: at a terminal, and back', ' '.join(re.findall('u\\d+', d.raw('shell', '-tt', input=f'echo u$(id -u)\nrun-as {DEV}\necho u$(id -u)\nexit\necho u$(id -u)\nexit\n'.encode()).stdout.decode())), 'u2000 u10085 u2000')
    d.says('run-as: over when it is over', 1, 'Permission denied', 'shell', f'run-as {DEV} true; cat /data/data/{DEV}/files/a'); d.says('run-as: not another app', 1, 'Permission denied', 'shell', f'run-as {DEV} ls /data/data/{REL}')
    d.eq('run-as: a released app', d.out(f"run-as {REL} sh -c 'id -u; pwd; echo one > files/a; cat files/a'; run-as {DEV} cat /data/data/{REL}/files/a 2>&1 | grep -c 'Permission denied'"), f'10085\n/data/user/0/{REL}\none\n1'); d.says('run-as: the home screen', 1, f'^run-as: package not an application: {HOME}$', 'shell', f'run-as {HOME} ls'); d.says('run-as: nobody', 1, '^run-as: unknown package: no.such$', 'shell', 'run-as no.such ls')
    # a program of our own is the same user
    if shutil.which('clang') and shutil.which('ld.lld'):
        c = f'{d.dir}/p.c'; open(c, 'w').write('int open(const char *, int, ...); int getuid(void); int printf(const char *, ...); int main(int n, char **a) { for (int i = 1; i < n; i++) printf("%d ", open(a[i], 0) >= 0); printf("%d\\n", getuid()); return 0; } extern void exit(int); void _start(void) { __asm__("mov x0, sp\\n b go"); } void go(long *s) { exit(main(*s, (char **) (s + 1))); }')
        L = f'{d.args[2]}/system/lib64/libc.so'; r = subprocess.run(['clang', '--target=aarch64-linux-android30', '-O2', '-fPIC', '-pie', '-Wl,-e,_start,--dynamic-linker=/system/bin/linker64', '-nostdlib', '-fuse-ld=lld', '-o', f'{d.dir}/p', c, L], capture_output=True, text=True)
        d.eq('a program is built', r.returncode, 0) if r.returncode else None
        d.a('push', f'{d.dir}/p', '/data/local/tmp/p'); f = f'/data/data/{DEV}/files/a /data/data/{REL} /data/system/prefs /system/build.prop /data/local/tmp/p /system/etc/fonts.xml'
        d.eq('a program sees no more', d.out(f'chmod 755 /data/local/tmp/p; /data/local/tmp/p {f}').split(), '0 0 0'.split() + d.out(f'for i in /system/build.prop /data/local/tmp/p /system/etc/fonts.xml; do cat $i > /dev/null 2>&1 && echo 1 || echo 0; done').split() + ['2000'])
        d.like('nor with run-as', '^1 0 0 . 1 1 10085$', d.out(f'run-as {DEV} /data/local/tmp/p {f}'))

def installer(d):
    """Who has installed an app is what has happened, and not what somebody says"""
    def said(pkg): d.open(pkg, '--es do installer'); m = d.heard('^installer (.*)$'); return m and m[1]
    for who in ('com.example.store', HOME, REL): d.says(f'pm install -i {who}', 0, '^Success', 'install', '-r', '-i', who, APK['dev']); d.eq(f'installed "by" {who}', said(DEV), 'null')
    d.says('pm set-installer', 1, 'set-installer', 'shell', f'pm set-installer {DEV} {REL}'); d.eq('set-installer has no effect', said(DEV), 'null')
    # an app that brings another one
    d.a('uninstall', REL); d.a('push', APK['rel'], '/data/local/tmp/x.apk'); d.open(DEV, '--es do bring --es file /data/local/tmp/x.apk'); d.hears('somebody is asked', '^status -1$')
    def press(t):
        d.out('uiautomator dump /sdcard/x.xml'); b = [x.get('bounds') for x in XML.fromstring(d.out('cat /sdcard/x.xml')).iter('node') if x.get('text', '').lower() == t.lower()]
        if not b: return False
        x = [int(v) for v in re.findall(r'\d+', b[0])]; d.out(f'input tap {(x[0] + x[2]) // 2} {(x[1] + x[3]) // 2}'); return True
    d.ok('and says yes', d.until(lambda: press('Install')), d.out('cat /sdcard/x.xml')); d.hears('it is installed', '^status 0$')
    d.like('pm list packages -i', f'^package:{REL}  installer={DEV}$', d.out('pm list packages -i')); d.eq('the app that was brought knows by whom', said(REL), DEV)
    d.a('uninstall', DEV); d.eq('a store that is gone is none', said(REL), 'null')
    d.a('push', APK['dev'], '/data/local/tmp/x.apk'); d.open(REL, '--es do bring --es file /data/local/tmp/x.apk'); d.hears('released: somebody is asked', '^status -1$'); d.ok('released: and says yes', d.until(lambda: press('Install')), d.out('cat /sdcard/x.xml')); d.hears('released: it is installed', '^status 0$'); d.a('install', '-r', APK['dev'])

def pictures(d):
    """Windows that nobody may take a picture of are black, and what lies above them is not"""
    M, G, B = (255, 0, 255), (0, 255, 0), (0, 0, 0)
    d.open(DEV, cls='id.tinydroid.dev.Main\\$Secret'); time.sleep(.5); w, h, at = d.picture(); d.eq('screencap: a secret window', [at(x, y) for x, y in ((360, 640), (100, 1200), (700, 400))], [B] * 3)
    why = lambda: d.out('logcat -d -v raw -s screencap'); d.like('logcat says why it is black', r'Main\$Secret.* forbids pictures', why())
    d.sh('screencap -p /sdcard/s.png; screencap /sdcard/s.raw'); b = d.raw('exec-out', 'cat /sdcard/s.raw').stdout; d.ok('screencap to a file, too', len(b) == 16 + w * h * 4 and bytes(M) not in b[16 + w * 4 * 400:][:w * 4 * 200], len(b))
    d.sh('input keyevent BACK'); d.ok('it is not secret any more', d.until(lambda: d.picture()[2](360, 640) == M, 5), d.picture()[2](360, 640))
    d.out('logcat -c'); d.picture(); d.eq('and nothing is said about it', why(), '')
    d.open(DEV, '--ez dialog true', cls='id.tinydroid.dev.Main\\$Secret'); d.ok('a dialog above it', d.until(lambda: (lambda at: at(360, 640) == G and at(100, 1200) == B)(d.picture()[2]), 5), [d.picture()[2](*p) for p in ((360, 640), (100, 1200))])
    f = f'{d.dir}/s.png'
    with d.away(): r = subprocess.run([*d.args[:3], '--data', d.dir + '/script', '--no-adb', APK['dev'], '--app', APK['rel'], '--open', '/data/app/base.apk intent:#Intent;component=id.tinydroid.dev/.Main%24Secret;end', '--script', f'wait 1500; shot {f}'], capture_output=True, text=True, timeout=60)
    import zlib; b = open(f, 'rb').read() if os.path.exists(f) else b''; i, z = 8, b''
    while i < len(b): n = int.from_bytes(b[i:i + 4], 'big'); z += b[i + 8:i + 8 + n] if b[i + 4:i + 8] == b'IDAT' else b''; i += 12 + n
    z = zlib.decompress(z) if z else b''; n = len(z) // h if z else 0; d.ok('the script command shot, too', z and z[n * 600 + 1:n * 601] == b'\0\0\0\xff' * w, (r.returncode, r.stdout[-400:], r.stderr[-400:])); d.like('it says why, too', r'Main\$Secret.* forbids pictures', r.stdout)
    with d.away():
        d.go('--serve', str(d.port + 1)); d.open(DEV, cls='id.tinydroid.dev.Main\\$Secret'); p = Page(d.port + 1); d.ok('whoever sits at the page sees the secret window', p.shows(360, 640, M)); d.eq('while it is black for screencap', d.picture()[2](360, 640), B); p.s.close(); d.p.terminate(); d.p.wait()

def named(d):
    """--name tells one Tinydroid from another: for apps, for tools, and for whoever has their pages side by side. None of them takes it for something else"""
    import http.client
    P = d.port + 1
    def page():
        c = http.client.HTTPConnection('127.0.0.1', P, timeout=10)
        try: c.request('GET', '/'); return re.search('<title>(.*?)</title>', c.getresponse().read().decode())[1]
        except OSError as e: return repr(e)
    def app(): d.sh(f'logcat -c; am start -n {DEV}/id.tinydroid.dev.Main --es do who'); m = d.heard('^who (.*)$'); return m and m[1].split('|')
    with d.away():
        for o, n in (((), 'Tinydroid'), (('--name', 'Uno'), 'Tinydroid Uno'), (('--name', 'Tinydroid No. 2_b-c'), 'Tinydroid No. 2_b-c')):
            d.go('--serve', str(P), *o); d.open(DEV); d.eq(f'{n}: an app', app(), ['Tinydroid', 'Tinydroid', n])
            d.like(f'{n}: adb devices', rf'^{d.name}\s.* model:' + re.sub(r'\W', '_', n) + ' ', d.a('devices', '-l', dev=False)[1]); d.eq(f'{n}: the settings', d.out('getprop ro.product.model; settings get global device_name; settings get secure bluetooth_name').split('\n'), [n] * 3); d.eq(f'{n}: its page', page(), n); d.p.terminate(); d.p.wait()
        for x in ('', ' a', '-a', '--serve', 'a;b', 'a=b', 'a\nb', 'a<b', '\u00f1', 'x' * 31):
            r = subprocess.run([*d.args, '--name', x, '--script', 'wait 1'], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=60); d.eq(f'no name: {x!r}', (r.returncode, r.stderr[:12]), (2, '--name wants'))
def home(d):
    """The home screen is one view that draws all apps. Whoever looks for something to press finds each of them all the same, as in a launcher that has a view for each"""
    H, KEYS = 'id.tinydroid.beside', ('clickable', 'long-clickable', 'focusable', 'enabled')
    def icons(more=()):
        """What `uiautomator dump` has of each: its text, where it is, and more"""
        s = d.out('uiautomator dump /sdcard/x.xml > /dev/null; cat /sdcard/x.xml'); g = [x for x in XML.fromstring(s).iter('node') if x.get('class') == 'android.widget.ScrollView']
        return [(x.get('text'), [int(v) for v in re.findall(r'\d+', x.get('bounds'))], *(x.get(k) for k in more)) for x in (g[0][0] if g else ())]
    def tap(b): d.sh(f'input tap {(b[0] + b[2]) // 2} {(b[1] + b[3]) // 2}')
    page = lambda p: bool(d.until(lambda: f'{PAGES[p]}}}' in d.out('dumpsys window | grep mCurrentFocus'))); begin = lambda: (d.sh(f'am force-stop {DEV}; am start -a android.intent.action.MAIN -c android.intent.category.HOME'), d.front(HOME), page('Home'))
    begin(); l = icons(('class', 'package', *KEYS)); d.eq('each app, and what opens a file', [x[0] for x in l], ['Dev', 'Dev', 'Dev', 'Files', 'Settings', 'Open APK'])
    d.eq('they are what other launchers have', {x[2:] for x in l[:-1]}, {('android.widget.TextView', HOME, *['true'] * 4)}); d.eq('one of them has no menu', [x[2:] for x in l[-1:]], [('android.widget.TextView', HOME, 'true', 'false', 'true', 'true')])
    d.eq('in rows of four', [(b[0] - l[0][1][0], b[1] - l[0][1][1], b[2] - b[0], b[3] - b[1]) for _, b, *_ in l], [(i % 4 * 168, i // 4 * 200, 168, 200) for i in range(len(l))])
    def opens(b): begin(); tap(b); return d.until(lambda: next((p for p in (DEV, REL, 'id.tinydroid.other') if d.sh(f'pidof {p}')[0] == 0), None))
    d.eq('a finger there opens that one', {opens(x[1]) for x in l[:3]}, {DEV, REL, 'id.tinydroid.other'}); begin()
    if len(l) == 6: tap(l[4][1]); d.ok('and the settings', page('Settings'), d.out('dumpsys window | grep mCurrentFocus'))
    # whoever has the keys is where they have gone to
    begin(); there = lambda: [i for i, x in enumerate(icons(('focused',))) if x[2] == 'true']; d.sh('input keyevent 22'); a = there(); d.sh('input keyevent 22'); b = there(); d.sh('input keyevent 20'); c = there(); d.eq('the keys go from one to the next', (len(a), b, c), (1, [a[0] + 1] if a else a, [min(a[0] + 5, 5)] if a else a))
    # a tool that never touches the screen
    d.a('install', '-r', helper()); ask = lambda q, n=[0]: d.out(f'am instrument -w -e ask "{q}" {H}/.Helper').removeprefix('INSTRUMENTATION_RESULT: saw=').split('\n')[0]
    begin(); d.like('a helper reads them', r'\|Dev\|Dev\|Dev\|Files\|Settings\|Open APK$', ask('tree')); d.eq('it holds one', ask('hold Dev'), 'true'); d.ok('and there is its menu', d.until(lambda: ask('tree').endswith('|Open|Clear data|Uninstall')), ask('tree')); d.sh('input keyevent 4')
    d.eq('it hears when something is another one', ask('changes Apps input keyevent 21'), 'true'); d.eq('it presses one', ask('click settings'), 'true'); d.ok('and that opens', page('Settings'), d.out('dumpsys window | grep mCurrentFocus'))
    # there is not always room for all, and in some languages one begins at the other side
    with d.away():
        d.go('--size', '720x800', '--locale', 'ar'); page('Home'); l = icons(); d.eq('only those that are to be seen, from the right', [x[1][0] for x in l], [528, 360, 192, 24]); d.ok('and only what is to be seen of them', l and all(b[3] <= 800 for _, b in l), l); y = l[0][1][1] if l else 600
        d.sh(f'input swipe 360 790 360 {y - 300} 300'); m = d.until(lambda: (lambda x: len(x) == 2 and x)(icons())); d.eq('the others, when somebody goes there', [x[1][0] for x in m or ()], [528, 360]); d.ok('and nothing above the list', m and all(b[1] >= y for _, b in m), (y, m))
        if m: tap(m[0][1]); d.ok('a finger there opens that one, too', page('Settings'), d.out('dumpsys window | grep mCurrentFocus'))
        d.p.terminate(); d.p.wait()

def preferences(d):
    """The settings of the home screen are there"""
    d.sh('am start -a android.intent.action.MAIN -c android.intent.category.HOME'); d.front(HOME); l, o, r, u = map(int, re.search(r'text="Settings"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', d.out('uiautomator dump /dev/tty')).groups()); d.sh(f'input tap {(l + r) // 2} {(o + u) // 2}')
    d.until(lambda: f'{PAGES["Settings"]}}}' in d.out('dumpsys window | grep mCurrentFocus'))
def bar(d):
    """How much memory is used stands in the status bar, until somebody turns that off in the settings"""
    def places(): return {t: ((int(l) + int(r)) // 2, (int(o) + int(u)) // 2) for t, l, o, r, u in re.findall(r'text="([^"]+)"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', d.out('uiautomator dump /dev/tty'))}
    def tap(at): d.sh('input tap %d %d' % at)
    def settings():
        """The settings, at their end"""
        preferences(d)
        for _ in range(4): d.sh('input swipe 360 1150 360 150 60')
        time.sleep(1.2)
    def ink():
        """How many points of the bar are as white as its letters, between the clock and the signs"""
        b = d.raw('exec-out', 'screencap').stdout; w = struct.unpack('<I', b[:4])[0]; rows = [b[16 + (y * w + 170) * 4:16 + (y * w + w - 104) * 4] for y in range(6, 42)]
        return sum(min(p) > 225 for r in rows for p in zip(r[::4], r[1::4], r[2::4]))
    def prefs(): f = f'{d.dir}/data/data/system/prefs'; return open(f).read().split() if os.path.exists(f) else []
    settings(); l = places(); d.ok('it is there as it comes', d.until(lambda: ink() > 60), ink())
    if not d.ok('and has a line there', 'Show RAM' in l and 'Show FPS' in l, l): return
    tap(l['Show RAM']); d.ok('gone', d.until(lambda: ink() == 0, 5), ink()); d.ok('somebody has chosen that', 'ram=0' in prefs(), prefs())
    tap(l['Show FPS']); d.ok('pictures are counted there all the same', d.until(lambda: ink() > 20, 5), ink()); tap(l['Show FPS']); d.ok('and not any more', d.until(lambda: ink() == 0, 5), ink())
    with d.away(): pass
    settings(); time.sleep(1.2); d.eq('it stays away after a new start', ink(), 0)
    # (there may be more on the page by now)
    tap(places()['Show RAM']); d.ok('there again', d.until(lambda: ink() > 60, 5), ink()); d.ok('as if nobody had chosen anything', not any(x.startswith('ram=') for x in prefs()), prefs())

def below(d):
    """What lies at the bottom of the screen: the keyboard, and the bar that one swipes up from, or that has buttons. Somebody can do without either of them"""
    at = lambda x, y: d.picture()[2](x, y); field = 'input tap 200 540'; HANDLE, GROUND = (360, 1266), (720 // 2, 742)
    light, there = lambda c: min(c) > 200, lambda: at(*GROUND) == (232, 234, 237); says = lambda: d.out('dumpsys input_method | grep -o mInputShown=.*')
    texts = lambda: re.findall(r'text="([^"]+)"', d.out('uiautomator dump /dev/tty')); on = lambda k: d.out(f'settings get secure {k}'); BOARD, BAR = 'show_ime_with_hard_keyboard', 'navigation_mode'
    d.open(DEV); d.ok('a bar with a handle', light(at(*HANDLE)) and not any(at(360, 1254)), (at(*HANDLE), at(360, 1254))); d.eq('and no keyboard yet', (there(), on(BOARD), on(BAR)), (False, '1', '2'))
    d.sh(field); d.ok('who writes has a keyboard', d.until(there, 5), at(*GROUND)); d.sh('input tap 36 800; input text ab; input tap 684 800'); d.ok('it writes, and so does whoever has keys', d.until(lambda: 'qabp' in texts(), 5), texts())
    d.sh('input keyevent 4'); d.ok('Back sends it away', d.until(lambda: not there(), 5) and d.front(DEV)); d.sh(field); d.until(there, 5)
    d.sh(f'settings put secure {BOARD} 0'); d.eq('somebody has no use for it', (bool(d.until(lambda: not there(), 5)), says()), (True, 'mInputShown=true')); d.sh('input text c'); d.ok('and writes', d.until(lambda: 'qabpc' in texts(), 5), texts()); d.sh(f'settings put secure {BOARD} 1'); d.ok('there again', d.until(there, 5)); d.sh('input keyevent 4')
    d.sh(f'settings put secure {BAR} -1'); d.ok('no bar', d.until(lambda: at(*HANDLE) == at(360, 1254) and light(at(360, 1278)), 5), (at(*HANDLE), at(360, 1254))); d.sh('input swipe 360 1276 360 700 200'); time.sleep(1); d.ok('and nothing to swipe up from', d.front(DEV)); d.sh(f'settings put secure {BAR} 2'); d.ok('the bar again', d.until(lambda: not any(at(360, 1254)), 5), at(360, 1254))
    # a finger that comes back has thought better of it, and one on the page has nothing to do with it
    d.sh('input motionevent DOWN 360 1276; input motionevent MOVE 360 900; input motionevent MOVE 360 1270; input motionevent UP 360 1270; input swipe 360 1200 360 700 200'); time.sleep(1); d.ok('it stays', d.front(DEV)); d.sh('input swipe 360 1276 360 700 200'); d.ok('one swipes up to go home', d.front(HOME), d.out('dumpsys window'))
    d.open(DEV); d.sh('input swipe 700 500 300 520 200'); d.ok('one swipes in from a side to go back', d.front(HOME), d.out('dumpsys window'))
    # Back and Home, where phones without such swipes have them: lines of light, and the bar belongs to them alone
    button = lambda n: f'input tap {n * 240 - 120} 1232'; ring = lambda: (light(at(344, 1232)), light(at(360, 1232)), light(at(*HANDLE)))
    d.sh(f'settings put secure {BAR} 0'); d.open(DEV); d.ok('buttons', d.until(lambda: ring() == (True, False, False), 5), ring()); d.ok('and nothing where the list of apps would be', not any(light(at(x, 1232)) for x in range(570, 631, 2))); d.sh(field); d.until(lambda: at(360, 678) == (232, 234, 237), 5); d.sh(button(1)); d.ok('Back sends the keyboard away', d.until(lambda: at(360, 678) != (232, 234, 237), 5) and d.front(DEV)); d.sh(button(1)); d.ok('and then goes back', d.front(HOME))
    d.open(DEV); d.sh('input swipe 360 1276 360 700 200'); d.sh(button(3)); time.sleep(.5); d.ok('nobody swipes there', d.front(DEV)); d.sh(button(2)); d.ok('Home goes home', d.front(HOME))
    d.sh(f'settings put secure {BAR} 2')
    # tools send fingers of their own, and the settings lie in the same app as the home screen
    d.a('install', '-r', helper()); swipe = lambda a, b: d.out(f'am instrument -w -e ask "swipe 360 {a} {b}" id.tinydroid.beside/.Helper'); shown = lambda p: f'{PAGES[p]}}}' in d.out('dumpsys window | grep mCurrentFocus')
    preferences(d); swipe(1200, 700); time.sleep(1); d.ok('a tool swipes over the page', shown('Settings')); swipe(1276, 700); d.ok('and up from the bar', d.until(lambda: shown('Home'), 5), d.out('dumpsys window | grep mCurrentFocus'))
    # the settings have a line for each
    for name, key, was, no in (('Keyboard on the screen', BOARD, '1', '0'), ('Buttons', BAR, '2', '0'), ('No bar', BAR, '2', '-1'), ('Swipes', BAR, '0', '2')):
        d.sh(f'settings put secure {key} {was}'); preferences(d); place = lambda: re.search(rf'text="{name}"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', d.out('uiautomator dump /dev/tty'))
        for _ in range(8):
            if place(): break
            d.sh('input swipe 360 1000 360 500 200'); time.sleep(.8)
        m = place()
        if not d.ok(f'a line for it: {name}', m, texts()): continue
        x, y = (int(m[1]) + int(m[3])) // 2, (int(m[2]) + int(m[4])) // 2; d.sh(f'input tap {x} {y}'); d.eq(f'it does something: {name}', (d.until(lambda: on(key) == no, 5), on(key)), (True, no))
    d.sh(f'settings put secure {BOARD} 1; settings put secure {BAR} 2')

def cutout(d):
    """Something is cut out of the screen, as for the camera of a phone. The settings have a line for each kind, and pages of ours begin below it"""
    dump = lambda: d.out('uiautomator dump /dev/tty'); place = lambda n: re.search(rf'text="{n}"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', dump()); on = lambda: d.out('settings get secure display_cutout')
    black, head = lambda: d.picture()[2](360, 40) == (0, 0, 0), lambda: (lambda m: m and int(m[4]))(place('Settings'))
    preferences(d); d.eq('a whole screen', (on(), black(), head()), ('none', False, 160))
    for name, kind, deep in (('Notch', 'notch', 96), ('Hole', 'hole', 80), ('Nothing', 'none', 48)):
        preferences(d)
        for _ in range(8):
            if place(name): break
            d.sh('input swipe 360 1000 360 500 200'); time.sleep(.8)
        m = place(name)
        if not d.ok(f'a line for it: {name}', m, dump()): continue
        d.sh(f'input tap {(int(m[1]) + int(m[3])) // 2} {(int(m[2]) + int(m[4])) // 2}'); d.eq(f'it does something: {name}', (d.until(lambda: on() == kind, 5), on()), (True, kind))
        d.ok(f'one sees it: {name}', d.until(lambda: black() == (kind != 'none'), 5)); d.ok(f'the head of the page reaches below it: {name}', d.until(lambda: head() == 112 + deep, 5), head())
    d.sh('settings put secure display_cutout notch')
    with d.away(): pass
    preferences(d); d.eq('it is there after a new start', (on(), bool(d.until(black, 5))), ('notch', True)); d.sh('settings delete secure display_cutout'); d.ok('and nothing is what it comes with', d.until(lambda: not black(), 5), on())

def network(d):
    """Where the computer is for an app, `adb reverse` and `adb forward`"""
    import http.server, socketserver
    big = os.urandom(3 << 20); md5 = lambda b: f'{len(b)} {hashlib.md5(b).hexdigest()}'
    class Page(http.server.BaseHTTPRequestHandler):
        def do_GET(s): b = big if s.path == '/big' else s.path.encode(); s.send_response(200); s.send_header('Content-Length', str(len(b))); s.end_headers(); s.wfile.write(b)
        def log_message(s, *a): pass
    class Echo(socketserver.BaseRequestHandler):
        def handle(s):
            while (b := s.request.recv(65536)): s.request.sendall(b)
    class Tcp(socketserver.ThreadingTCPServer): daemon_threads = True; allow_reuse_address = True; request_queue_size = 32
    web, echo = Tcp(('127.0.0.1', 0), Page), Tcp(('127.0.0.1', 0), Echo); W, E = web.server_address[1], echo.server_address[1]
    udp = socket.socket(socket.AF_INET, socket.SOCK_DGRAM); udp.bind(('127.0.0.1', 0)); U = udp.getsockname()[1]
    def pong():
        while True: b, a = udp.recvfrom(99); udp.sendto(b'pong ' + b, a)
    for f in (web.serve_forever, echo.serve_forever, pong): threading.Thread(target=f, daemon=True).start()
    n = [0]
    def asks(what, *a):
        """One more thing that the app is to do; its mark"""
        n[0] += 1; d.out(f'am start -n {DEV}/id.tinydroid.dev.Main --es tag t{n[0]} --es do {what} ' + ' '.join(a)); return f't{n[0]}'
    def gets(what, url, b): t = asks('get', '--es url', f"'{url}'"); d.hears(what, f'^got {t} {md5(b)}$')
    d.open(DEV); gets('the computer is 10.0.2.2', f'http://10.0.2.2:{W}/a', b'/a'); gets('a lot from there', f'http://10.0.2.2:{W}/big', big)
    asks('udp', f'--es host 10.0.2.2 --ei port {U}'); d.hears('datagrams', '^udp pong ping from 10.0.2.2$')
    for h in ('127.0.0.1', 'localhost'): asks('get', f'--es url http://{h}:{W}/a'); d.hears(f'{h} is the device', '^get: java.net.ConnectException: Failed to connect to .*' + h); d.out('logcat -c')
    # adb reverse, as Metro and Flutter want it
    d.says('reverse --list: nothing', 0, r'\A\Z', 'reverse', '--list'); d.says('reverse', 0, r'\A(8081)?\Z', 'reverse', 'tcp:8081', f'tcp:{W}'); d.says('reverse --list', 0, f'^\\S+ tcp:8081 tcp:{W}$', 'reverse', '--list')
    gets('reverse: a page', 'http://localhost:8081/b', b'/b'); gets('reverse: by the number', 'http://127.0.0.1:8081/c', b'/c'); gets('reverse: a lot', 'http://localhost:8081/big', big)
    l = [asks('get', "--es url 'http://localhost:8081/big'") for _ in range(6)]; [d.hears('reverse: several at once', f'^got {t} {md5(big)}$') for t in l]
    d.says('reverse --no-rebind', 1, 'cannot rebind existing socket', 'reverse', '--no-rebind', 'tcp:8081', f'tcp:{E}'); d.says('reverse: another place', 0, '', 'reverse', 'tcp:8081', f'tcp:{E}')
    t = asks('send', '--ei port 8081 --ei n 3000000'); d.hears('reverse: a lot in both directions', f'^back {t} the same$')
    c, p = d.a('reverse', 'tcp:0', f'tcp:{W}'); d.ok('reverse: a free port', c == 0 and p.isdigit() and int(p) > 1023, p); gets('and it is there', f'http://localhost:{p}/d', b'/d')
    d.open(DEV); gets('reverse: after a change of the app', f'http://localhost:{p}/e', b'/e'); d.eq('reverse --list: both', len(d.a('reverse', '--list')[1].split('\n')), 2)
    asks('serve', '--ei port 8090'); d.hears('a port of the app', '^serves 8090$'); d.says('reverse: a port that is taken', 1, 'cannot bind listener: Address already in use', 'reverse', 'tcp:8090', f'tcp:{W}')
    d.says('reverse --remove', 0, r'\A\Z', 'reverse', '--remove', f'tcp:{p}'); d.says('reverse --remove: it is gone', 1, f"listener 'tcp:{p}' not found", 'reverse', '--remove', f'tcp:{p}'); d.out('logcat -c'); asks('get', f'--es url http://127.0.0.1:{p}/a'); d.hears('and refuses', '^get: java.net.ConnectException')
    q = socket.create_server(('127.0.0.1', 0)); D = q.getsockname()[1]; q.close(); d.a('reverse', 'tcp:8082', f'tcp:{D}'); d.out('logcat -c'); asks('get', '--es url http://127.0.0.1:8082/a'); d.hears('reverse: nobody on the computer', '^get: java')
    d.says('reverse --remove-all', 0, r'\A\Z', 'reverse', '--remove-all'); d.eq('nothing is left', d.a('reverse', '--list'), (0, ''))
    # adb forward to a server in the app
    def talk(port, b):
        with socket.create_connection(('127.0.0.1', port), 10) as s:
            threading.Thread(target=lambda: s.sendall(b), daemon=True).start(); r = b''; s.settimeout(10)
            try:
                while len(r) < len(b) and (x := s.recv(65536)): r += x
            except OSError as e: return f'{e!r} after {len(r)}'
            return r == b
    asks('serve'); N = d.hears('a server in the app', '^serves (\\d+)$')[1]; c, P = d.a('forward', 'tcp:0', f'tcp:{N}'); d.ok('forward: a free port', c == 0 and P.isdigit(), P); P = int(P)
    d.like('forward --list', f'^{d.name} tcp:{P} tcp:{N}$', d.a('forward', '--list')[1]); d.eq('forward: a little', talk(P, b'x'), True)
    from concurrent.futures import ThreadPoolExecutor
    with ThreadPoolExecutor(5) as x: d.eq('forward: a lot in both directions, five at once', list(x.map(lambda k: talk(P, big[k * 7:]), range(5))), [True] * 5)
    d.until(lambda: len(re.findall('^over$', d.out('logcat -d -v raw -s Dev'), re.M)) == 6); d.eq('the server sees the ends', len(re.findall('^over$', d.out('logcat -d -v raw -s Dev'), re.M)), 6)
    # what somebody sends just before he closes arrives
    with socket.create_connection(('127.0.0.1', P)) as s: s.sendall(big[:200000])
    d.ok('one who only sends', d.until(lambda: len(re.findall('^over$', d.out('logcat -d -v raw -s Dev'), re.M)) == 7))
    d.says('forward --no-rebind', 1, 'cannot rebind existing socket', 'forward', '--no-rebind', f'tcp:{P}', 'tcp:1'); d.out(f'am force-stop {DEV}'); d.front(HOME)
    with socket.create_connection(('127.0.0.1', P), 5) as s:
        s.settimeout(5); r = None
        try: r = s.recv(9)
        except OSError as e: r = b'' if isinstance(e, ConnectionResetError) else repr(e)
        d.eq('forward: nobody is there', r, b'')
    d.open(DEV); asks('serve', f'--ei port {N}'); d.hears('the server is back', f'^serves {N}$'); d.eq('forward: after a change of the app', talk(P, big[:100000]), True)
    asks('local', '--es name dev.sock'); d.hears('a local server', '^serves dev.sock$'); c, L = d.a('forward', 'tcp:0', 'localabstract:dev.sock'); d.eq('forward: a local socket', talk(int(L), big[:300000]), True)
    d.says('forward --remove', 0, r'\A\Z', 'forward', '--remove', f'tcp:{L}'); d.says('forward --remove-all', 0, r'\A\Z', 'forward', '--remove-all'); d.eq('forward --list: nothing', d.a('forward', '--list')[1], '')
    # when adb goes, so do its listeners
    d.a('reverse', 'tcp:8081', f'tcp:{W}'); d.a('disconnect', d.name, dev=False); d.until(lambda: 'connected to' in d.a('connect', d.name, dev=False)[1]); d.eq('reverse: gone with the connection', d.a('reverse', '--list'), (0, ''))

def wifi(d):
    """The switch of the Wi-Fi, and the airplane mode: what the settings say, what an app hears of it, and what becomes of its connections"""
    import http.server
    # a page that says whether it reaches its server, and so does a frame of another site in it
    script = b"""<body><script>
        let was; const outer = window == parent, say = s => outer ? console.log(s) : parent.postMessage('frame ' + s, '*'); onmessage = e => say(e.data);
        if (outer) document.body.appendChild(document.createElement('iframe')).src = `http://localhost:${location.port}/script`;
        setInterval(async () => { let s; try { await fetch('/a', { cache: 'no-store' }); s = 'reaches it ' } catch (e) { s = 'reaches nothing ' } s += navigator.onLine; if (s != was) say(was = s) }, 200)
        </script>"""
    class Page(http.server.BaseHTTPRequestHandler):
        def do_GET(s): b = script if s.path == '/script' else s.path.encode(); s.send_response(200); s.send_header('Content-Type', 'text/html'); s.send_header('Content-Length', str(len(b))); s.end_headers(); s.wfile.write(b)
        def log_message(s, *a): pass
    web = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Page); W = web.server_address[1]; threading.Thread(target=web.serve_forever, daemon=True).start()
    q = socket.create_server(('127.0.0.1', 0)); H = q.getsockname()[1]
    says = lambda: d.out('for k in wifi_on airplane_mode_on mobile_data; do settings get global $k; done').split('\n')
    def asks(what, *a, pkg=DEV): d.out('logcat -c'); d.out(f'am start -n {pkg}/id.tinydroid.dev.Main --es do {what} ' + ' '.join(a))
    def online(what, on, pkg=DEV): asks('online', pkg=pkg); d.hears(what, '^online' + f' {str(on).lower()}' * 3 + '$')
    def gets(what, rx, url): asks('get', f"--es tag t --es url '{url}'"); d.hears(what, rx)
    def turns(what, command, state, *news):
        """The command says nothing, the settings are like that afterwards, and this is what the app hears"""
        d.out('logcat -c'); d.says(what, 0, r'\A\Z', 'shell', command); d.eq(f'{what}: the settings', says(), state)
        for n in news: d.hears(f'{what}: {n}', f'^{n}$')
    OFF, ON = ('net lost', 'net wifi 1', 'net DISCONNECTED', 'net connected false'), ('net available', 'net wifi 3', 'net CONNECTED', 'net connected true')
    page, fan = f'http://10.0.2.2:{W}/a', lambda: d.picture()[2](646, 28)
    d.open(DEV); d.eq('at first', says(), ['1', '0', '0']); online('there is a network', True); gets('a page', '^got t ', page); d.a('reverse', 'tcp:8081', f'tcp:{W}'); bright = fan()
    asks('net'); d.hears('an app listens', '^net available$'); asks('holds', f'--es host 10.0.2.2 --ei port {H}'); d.hears('a connection', '^holds$')
    turns('off', 'svc wifi disable', ['0', '0', '0'], *OFF, 'holds: java.net.SocketException: Software caused connection abort'); d.ok('off: one sees it', d.until(lambda: fan() != bright, 5), bright)
    online('off: there is none', False); gets('off: an address', '^get: java.net.ConnectException: Failed to connect to /10.0.2.2:', page); gets('off: a name', '^get: java.net.UnknownHostException', 'http://example.org/'); gets('off: what adb reverse brings is still there', '^got t ', 'http://localhost:8081/a')
    d.open(REL); online('off: the next app', False, REL)
    with d.away(): pass
    d.eq('off: after a new start', says(), ['0', '0', '0']); d.open(DEV); online('off: an app after a new start', False)
    asks('net'); d.hears('off: an app that begins to listen', '^net connected false$'); asks('load', f'--es url {page}'); d.hears('off: a download waits', '^load 4$')
    turns('on', 'svc wifi enable', ['1', '0', '0'], *ON, 'load 8'); d.ok('on: one sees it', d.until(lambda: fan() == bright, 5), (fan(), bright)); online('on: there is a network', True); gets('on: a page', '^got t ', page)
    turns('on once more', 'svc wifi enable', ['1', '0', '0']); time.sleep(.5); d.eq('on once more: nothing is new', d.out('logcat -d -v raw -s Dev'), '')
    turns('mobile data', 'svc data enable', ['1', '0', '1']); turns('no mobile data', 'svc data disable', ['1', '0', '0'])
    air = 'cmd connectivity airplane-mode'; d.says('on the ground', 0, r'\Adisabled\Z', 'shell', air); turns('in the air', f'{air} enable', ['3', '1', '0'], 'net airplane true', *OFF); d.says('in the air: it says so', 0, r'\Aenabled\Z', 'shell', air)
    turns('Wi-Fi in the air', 'svc wifi enable', ['2', '1', '0'], *ON); turns('down again', f'{air} disable', ['1', '0', '0'], 'net airplane false'); online('down again: there is a network', True)
    turns('off on the ground', 'svc wifi disable', ['0', '0', '0'], *OFF); turns('off in the air', f'{air} enable', ['0', '1', '0'], 'net airplane true'); turns('off after the flight', f'{air} disable', ['0', '0', '0'], 'net airplane false'); online('off after the flight: there is none', False)
    turns('by the settings', 'settings put global wifi_on 1', ['1', '0', '0'], *ON); online('by the settings: there is a network', True)
    d.sh('settings delete global wifi_on'); online('deleted wifi_on stays online', True); d.sh('settings put global wifi_on 1')
    for c, code in (('svc wifi', 1), ('svc data maybe', 1), (f'{air} maybe', 255)): d.says(f'no: {c}', code, r'\[enable\|disable\]', 'shell', c)
    # pages, if there is a browser for them
    if os.environ.get('TINYDROID_BROWSER') or any(shutil.which(x) for x in ('google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser')):
        goes, page, frame = f'--es url http://10.0.2.2:{W}/script', 'web reaches ', 'web frame reaches '
        asks('web', goes); d.hears('a page of the internet', f'^{page}it true$', 30); d.hears('a frame of another site in it', f'^{frame}it true$')
        turns('off with a page', 'svc wifi disable', ['0', '0', '0'], page + 'nothing false', frame + 'nothing false'); turns('on with a page', 'svc wifi enable', ['1', '0', '0'], page + 'it true', frame + 'it true')
        turns('off before a page', 'svc wifi disable', ['0', '0', '0'], page + 'nothing false'); asks('web', goes); d.hears('a page that begins without a network', '^web error net::ERR_INTERNET_DISCONNECTED$'); turns('on after a page', 'svc wifi enable', ['1', '0', '0'])
    # the switch in the settings of the device
    def row(): m = re.search(r'content-desc="Wi-Fi"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', d.out('uiautomator dump /dev/tty')); return m and [int(x) for x in m.groups()]
    preferences(d)
    if d.ok('the device has a switch, too', d.until(lambda: row() or d.out('input swipe 360 1000 360 500 200; sleep 1') and None, 60)):
        for n in '01': l, t, r, b = row(); d.out(f'input tap {(l + r) // 2} {(t + b) // 2}'); d.ok(f'pressed: {n}', d.until(lambda: says()[0] == n, 5), says())
    d.out('svc wifi enable'); d.a('reverse', '--remove-all'); web.shutdown(); q.close()

def streams(d):
    """`adb logcat` that was there before the app goes on in the process of the app, and what Flutter does with that"""
    reads = d.reads
    def sees(what, r, rx, many=1): d.ok(what, d.until(lambda: len(re.findall(rx, r[1](), re.M)) == many) and r[0].poll() is None, f'exit code {r[0].poll()}\n{r[1]()[-1200:]}')
    d.out(f'am force-stop {DEV}'); d.front(HOME); d.out('logcat -c; log -t Dev old')
    with reads('plain', 'logcat', '-s', 'Dev:V') as plain, reads('flutter', 'shell', '-x', 'logcat', '-v', 'time', '-T', "'01-01 00:00:00.000'") as flutter, reads('tail', 'logcat', '-v', 'raw', '-T', '1', '-s', 'Dev') as tail, reads('some', 'logcat', '-v', 'raw', '-m', '4', '-s', 'Dev') as some, reads('grep', 'shell', 'logcat -v raw -s Dev | cat') as piped:
        for r, n in ((plain, 'logcat'), (flutter, 'as Flutter'), (tail, '-T 1'), (some, '-m 4'), (piped, 'with a pipe')): sees(f'{n}: what was there before', r, r'\bold$')
        d.out('log -t Dev before'); d.open(DEV, '--es do serve')
        for r, n in ((plain, 'logcat'), (flutter, 'as Flutter'), (tail, '-T 1')): sees(f'{n}: goes on in the next app', r, rf'\bopen {DEV}$'); sees(f'{n}: nothing is missing or there twice', r, r'\b(old|before)$', 2)
        d.ok('-m 4: ends when it has had enough, over both processes', d.until(lambda: some[0].poll() == 0) and re.fullmatch(rf'old\nbefore\nopen {DEV}\nserves \d+\n', some[1]()), some[1]())
        # (a filter in the device has no place in the next process: that one says so by its end)
        d.ok('with a pipe: it ends', d.until(lambda: piped[0].poll() is not None), piped[1]())
        # a port that the app names in its log, forwarded and used
        if d.ok('the port is in the log', d.until(lambda: re.search(r'serves (\d+)$', flutter[1](), re.M)), flutter[1]()[-600:]):
            N = re.search(r'serves (\d+)$', flutter[1](), re.M)[1]; c, P = d.a('forward', 'tcp:0', f'tcp:{N}'); d.ok('it can be forwarded', c == 0 and P.isdigit(), P)
            with socket.create_connection(('127.0.0.1', int(P)), 10) as s: s.settimeout(10); s.sendall(b'hello'); d.eq('and answers', s.recv(5, socket.MSG_WAITALL), b'hello')
            d.a('forward', '--remove', f'tcp:{P}')
        d.out(f'am force-stop {DEV}'); d.front(HOME); d.open(DEV)
        for r, n in ((plain, 'logcat'), (flutter, 'as Flutter')): sees(f'{n}: home and into an app again', r, rf'\bopen {DEV}$', 2)
        d.eq('the log begins once', plain[1]().count('beginning of main'), 1)
    # the filter that the shell had exported goes with the reader over the change of the app
    d.out(f'am force-stop {DEV}'); d.front(HOME); d.out("logcat -c; log -t Dev old")
    with reads('envtags', 'shell', 'export ANDROID_LOG_TAGS="Dev:I *:S"; logcat -v tag') as env1:
        sees('env filter: the chosen line before the app', env1, r'\bold$')
        d.out('log -t Quiet noise')
        sees('env filter: and only that, another tag stays out', env1, r'\bold$')
        d.open(DEV)
        sees('env filter: the app of the next process', env1, rf'\bopen {DEV}$')
        d.out('log -t Quiet again'); d.out('log -t Dev late')
        sees('env filter: the app side keeps the same words', env1, r'\blate$')
        d.ok('env filter: no line of another tag crossed, on either side', env1[0].poll() is None and 'noise' not in env1[1]() and 'again' not in env1[1](), env1[1]()[-600:])
        d.out(f'am force-stop {DEV}'); d.front(HOME)

def tools(d):
    """What Android Studio, Gradle, Flutter and React Native send, word for word, and what they look for in the answers"""
    A = f'{DEV}/id.tinydroid.dev.Main'
    # Android Studio and Gradle (ddmlib): what device is it?
    p = dict(re.findall(r'^\[(.*?)\]: \[(.*)\]$', d.out('getprop'), re.M)); d.eq('getprop', [p.get(k) for k in ('ro.build.version.sdk', 'ro.product.cpu.abi', 'ro.product.cpu.abilist', 'ro.build.version.codename', 'dev.bootcomplete', 'sys.boot_completed', 'ro.debuggable', 'ro.sf.lcd_density')], ['30', 'arm64-v8a', 'arm64-v8a', 'REL', '1', '1', '0', '320'])
    d.eq('big games are not kept away by little memory', d.out('pm has-feature android.hardware.ram.low').strip(), 'false')
    d.eq('there is no SIM card, and no telephone', (p.get('gsm.sim.state') == 'READY', d.out('pm has-feature android.hardware.telephony').strip()), (False, 'false'))
    d.like('features', '^abb_exec$', d.a('features')[1]); d.says('users', 0, r'\A0\Z', 'shell', 'am get-current-user'); d.like('cmd -l', '^  package$', d.out('cmd -l'))
    # Run: a session, each step by a command of its own
    size = os.path.getsize(APK['dev']); d.a('uninstall', DEV)
    def session(run):
        c, s = run('install-create', '-r', '-t', '--user', 'current', '--full', '--dont-kill', '--skip-verification', '-S', str(size)); m = re.fullmatch(r'Success: created install session \[(\d+)\]', s)
        if not d.ok('install-create', c == 0 and m, s): return
        d.eq('install-write', run('install-write', '-S', str(size), m[1], '0_dev', '-', input=open(APK['dev'], 'rb').read()), (0, f'Success: streamed {size} bytes')); d.eq('install-commit', run('install-commit', m[1]), (0, 'Success')); d.like('install-commit again', '^Failure \\[', run('install-commit', m[1])[1])
    session(lambda *a, **k: d.a('shell', 'cmd package ' + ' '.join(a), **k)); session(lambda *a, **k: d.a('shell', 'pm ' + ' '.join(a), **k)); session(lambda *a, **k: d.a('exec-in' if 'write' in a[0] else 'exec-out', 'cmd package ' + ' '.join(a), **k) if 'write' not in a[0] else (0, d.service(b'exec:cmd package ' + ' '.join(a).encode(), k['input'])))
    session(lambda *a, **k: (0, d.service(b'abb_exec:' + b'\0'.join(x.encode() for x in ('package', *a)), k.get('input', b''))))
    d.a('push', APK['dev'], '/data/local/tmp/dev.apk'); d.says('pm install of a file', 0, r'\ASuccess\Z', 'shell', 'pm install -r -t "/data/local/tmp/dev.apk"'); d.out('rm "/data/local/tmp/dev.apk"')
    d.says('an app that somebody else has signed', 1, r'Failure \[INSTALL_FAILED_UPDATE_INCOMPATIBLE: Package id.tinydroid.dev signatures do not match', 'install', '-r', other_dev())
    # an update whose signature does not cover the file, and one signed only the old way, may not replace the app
    for name, apk in (('tampered', tampered_dev()), ('only signed the old way', old_dev()), ('with a signing block entry twice', twice_dev()), ('with another public key than in its certificate', key_dev())):
        d.says(f'an update that is {name}', 1, r'Failure \[INSTALL_FAILED_UPDATE_INCOMPATIBLE: Package id.tinydroid.dev signatures do not match.*Uninstall the old one first', 'install', '-r', apk)
    d.says('the app that was there is still there', 0, '^Success$', 'install', '-r', APK['dev'])
    d.like('list of packages', f'^package:{DEV}$', d.out(f'pm list packages --user 0 {DEV}')); d.like('path', f'^package:/data/app/.*apk$', d.out(f'pm path --user 0 {DEV}')); d.says('no path', 1, r'\A\Z', 'shell', 'pm path no.such')
    d.out(f'am force-stop {DEV}'); d.front(HOME); d.like('am start', '^Starting: Intent { act=android.intent.action.MAIN cat=\\[android.intent.category.LAUNCHER\\] flg=0x10000000 cmp=id.tinydroid.dev/.Main }$', d.out(f'am start -n "{A}" -a android.intent.action.MAIN -c android.intent.category.LAUNCHER')); d.front(DEV)
    d.eq('pidof', (d.sh(f'pidof {DEV}'), d.sh(f'pidof -s {DEV}'), d.sh('pidof no.such')), ((0, '4321'), (0, '4321'), (1, ''))); d.says('an activity that is not there', 1, '^Error: Activity class {id.tinydroid.dev/id.tinydroid.dev.None} does not exist.$', 'shell', f'am start -n {DEV}/.None')
    # a debugger: there is none, and nobody waits for one
    d.says('am start -D', 0, 'Warning: Tinydroid has no debugger \\(JDWP\\)', 'shell', f'am start -D -S -n {A}'); d.ok('it opens all the same', d.front(DEV)); d.says('am set-debug-app', 0, 'no debugger \\(JDWP\\)', 'shell', f'am set-debug-app -w {DEV}'); d.says('adb jdwp', 0, r'\ATinydroid has no debugger \(JDWP\)\Z', 'jdwp')
    # how long a start takes, in another process and in this one
    for how, first in (('COLD', f'am force-stop {DEV}; sleep 0.5'), ('COLD', 'true'), ('HOT', 'true')):
        if first != 'true': d.out(first); d.front(HOME)
        s = d.out(f'am start -W {"-S " if how == "COLD" else ""}-n {A}'); m = re.search(r'^Status: ok\nLaunchState: (\w+)\nActivity: id.tinydroid.dev/.Main\nTotalTime: (\d+)\nWaitTime: \d+\nComplete$', s, re.M); d.ok(f'am start -W: {how}', m and m[1] == how and 0 < int(m[2]) < 9000, s)
    # logcat, as each of them reads it
    d.out("log -p w -t Tag1 'first line\nsecond'; log -t flutter 'The Dart VM service is listening on http://127.0.0.1:40000/abc=/'"); D, T = r'\d\d-\d\d', r'\d\d:\d\d:\d\d\.\d{3}'
    for v, rx in {'threadtime': rf'^{D} {T}  4321 +\d+ W Tag1    : second$', 'time': rf'^{D} {T} W/Tag1    \( 4321\): first line$', 'long': rf'^\[ {D} {T}  4321: *\d+ W/Tag1     \]\nfirst line\nsecond\n$', 'long -v epoch': rf'^\[ +\d{{10}}\.\d{{3}}  4321: *\d+ W/Tag1     \]$', 'brief': r'^W/Tag1    \( 4321\): second$', 'threadtime,year,zone,uid': rf'^\d{{4}}-{D} {T} [+-]\d{{4}} 10085  4321 +\d+ W Tag1    : second$', 'tag,usec': '^W/Tag1    : second$', 'process': r'^W\( 4321\) second  \(Tag1\)$', 'color': '^\x1b\\[38;5;166m.*second\x1b\\[0m$'}.items(): d.like(f'logcat -v {v}', rx, d.out(f"logcat -d -v {v} -s Tag1") + '\n')
    d.like('Flutter waits for this', r'I/flutter \( 4321\): The Dart VM service is listening on http://127.0.0.1:40000/abc=/$', d.a('shell', '-x', "logcat -v time -d -T '01-01 00:00:00.000'")[1]); d.like('logcat --pid', 'flutter', d.a('logcat', '-d', '--pid=4321', '-b', 'main,system,crash')[1]); d.eq('logcat: a log that is empty', d.a('logcat', '-d', '-b', 'events')[1], ''); d.says('logcat: no such format', 1, 'Invalid parameter "x" to -v', 'logcat', '-d', '-v', 'x'); d.says('logcat: non-ASCII option', 1, 'unknown option', 'logcat', '-é')
    d.eq('shell substitution with spaces and slash', d.out('''x="a b c"; y="a,b,c"; z="a/b/c"; echo "${x// /_}|${y//,/ }|${z//"/"/_}"'''), 'a_b_c|a b c|a_b_c')
    # Flutter
    d.eq('a mark beside the app', d.out(f'echo -n 0123abcd > /data/local/tmp/sky.{DEV}.sha1; cat /data/local/tmp/sky.{DEV}.sha1'), '0123abcd'); d.like('flutter run', '^Starting: ', d.out(f'am start -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -f 0x20000000 --ez enable-dart-profiling true --ez enable-checked-mode true --ez verify-entry-points true {A}')); d.like('flutter: memory', '^ +TOTAL ', d.out(f'dumpsys meminfo {DEV} -d')); d.says('flutter: a folder of the app', 0, '^cache$', 'shell', f'run-as {DEV} ls')
    # React Native
    d.eq('run-android', (d.a('reverse', 'tcp:8081', 'tcp:8081')[0], d.a('reverse', '--remove-all')[0]), (0, 0)); d.says('the menu for developers', 0, r'\A\Z', 'shell', 'input keyevent 82'); d.says('reload', 0, r'\A\Z', 'shell', 'input text "RR"')
    # a link with a name that an app has for itself: it opens that app, whatever is there
    link = lambda p, x: f"am start -a android.intent.action.VIEW -d '{p}://{x}'"
    def goes(what, x): d.ok(f'{what}: it opens its app', d.front(REL), d.out('dumpsys window | grep mCurrentFocus')); d.hears(f'{what}: that gets the link', f'^link {re.escape(REL)}://{x}$')
    d.out(f'am force-stop {DEV}; am force-stop {REL}'); d.front(HOME); d.says('a link on the home screen', 0, rf'\AStarting: Intent {{ act=android.intent.action.VIEW dat={REL}://', 'shell', link(REL, 'home')); goes('on the home screen', 'home')
    d.says('in the app itself', 0, '^Starting: ', 'shell', link(REL, 'here')); goes('in the app itself', 'here'); d.open(DEV); d.says('in another app', 0, '^Starting: ', 'shell', link(REL, 'there')); goes('in another app', 'there')
    d.open(DEV, '--es do knows --es url', f'{REL}://from'); d.hears('an app does not see who takes it', '^knows false$'); d.out(f'am start -n {A} --es do goes --es url {REL}://from'); goes('one that an app opens', 'from')
    d.open(DEV); d.eq('who opens it', d.out(f'cmd package resolve-activity --brief -a android.intent.action.VIEW -d {REL}://x').split('\n')[-1:], [f'{REL}/{DEV}.Main']); d.like('all who do', f'^    {REL}/{DEV}.Main$', d.out(f'cmd package query-activities --brief -a android.intent.action.VIEW -d {REL}://x'))
    d.says('one that nobody opens', 1, 'unable to resolve Intent', 'shell', link('no.such', 'x')); d.ok('and the app is still there', d.front(DEV))
    # (the tests that somebody else has signed have the pages of the app, and its links as well)
    d.open(REL); d.says('two that open it', 0, '^Starting: ', 'shell', link(DEV, 'x')); two = lambda: (lambda s: 'Open with' in s and re.findall(r'text="Dev"[^>]*bounds="\[(\d+),(\d+)\]', s))(d.out('uiautomator dump /dev/tty')); b = d.until(lambda: len(two() or '') == 2 and two())
    if d.ok('somebody has to say which', b, d.out('uiautomator dump /dev/tty')): d.sh('input tap {} {}'.format(*b[0])); d.ok('and that one opens', d.until(lambda: d.out(f'pidof {DEV}; pidof id.tinydroid.other') == '4321'), d.out('ps -A | grep 4321')); d.hears('with the link', f'^link {re.escape(DEV)}://x$')
    # an app in parts: a base, and later one that is added
    r = subprocess.run(['bash', f'{HERE}/tests/split/build.sh', f'{d.dir}/parts'], capture_output=True, text=True); S = f'{d.dir}/parts/'; d.says('install-multiple', 0, '^Success$', 'install-multiple', *(S + x for x in ('base.apk', 'config.arm64_v8a.apk', 'config.in.apk'))); d.says('one more part', 0, '^Success$', 'install-multiple', '-p', 'id.tinydroid.split', S + 'feature.apk'); d.eq('all of them are there', len(d.out('pm path id.tinydroid.split').split('\n')), 4)
    d.says('uninstall', 0, r'\ASuccess\Z', 'uninstall', 'id.tinydroid.split'); d.says('uninstall again', 1, '^Failure \\[DELETE_FAILED_INTERNAL_ERROR\\]$', 'uninstall', 'id.tinydroid.split')

def looks(d):
    """What somebody chooses for the device from outside, as the buttons of a panel do it: dark or light, how large letters are, how it is held; what he copies, and which apps there are"""
    def app(p=DEV): d.sh(f'logcat -c; am start -n {p}/id.tinydroid.dev.Main --es do looks'); m = d.heard('^looks (.*)$'); return m and m[1]
    d.open(DEV); d.eq('as it comes', app(), 'light light 1.0 28.0 upright'); d.eq('nobody has asked for the dark', d.sh('cmd uimode night'), (0, 'Night mode: no'))
    # it is so at once, and for the next app
    d.eq('dark', d.sh('cmd uimode night yes'), (0, 'Night mode: yes')); d.eq('the app is dark', app(), 'dark dark 1.0 28.0 upright'); d.like('the device says it', ' night ', d.out('am get-config'))
    d.open(REL); d.eq('and the next app', app(REL), 'dark dark 1.0 28.0 upright'); d.eq('light', d.sh('cmd uimode night no'), (0, 'Night mode: no')); d.eq('it is light again', app(REL), 'light light 1.0 28.0 upright')
    for x in ('maybe', 'auto'): d.says(f'the night cannot be "{x}"', 255, "^Error: mode must be 'yes' or 'no'", 'shell', f'cmd uimode night {x}')
    d.sh('settings put system font_scale 1.3'); d.eq('larger letters', app(REL), 'light light 1.3 36.0 upright'); d.open(DEV); d.eq('in the next app, too', app(), 'light light 1.3 36.0 upright')
    for x in ('put system font_scale much', 'put system font_scale -1', 'delete system font_scale'): d.sh('settings put system font_scale 1.3; settings ' + x); d.eq(f'{x}: as they were', app(), 'light light 1.0 28.0 upright')
    d.sh('settings put system font_scale 1.0')
    # whoever turns it, the settings and the display say the same
    held = lambda: (d.out('settings get system user_rotation'), re.findall('mCurrentOrientation=(.)', d.out('dumpsys display')))
    d.sh('cmd window user-rotation lock 1'); d.eq('lying', app(), 'light light 1.0 28.0 lying'); d.eq('and everybody knows it', held(), ('1', ['1']))
    d.sh('settings put system accelerometer_rotation 0; settings put system user_rotation 0'); d.eq('upright again, by the settings', app(), 'light light 1.0 28.0 upright'); d.eq('and that, too', held(), ('0', ['0']))
    d.eq('it stays on', (d.sh('svc power stayon true'), d.out('settings get global stay_on_while_plugged_in'), d.sh('svc power stayon usb'), d.out('settings get global stay_on_while_plugged_in'), d.sh('svc power stayon ac'), d.out('settings get global stay_on_while_plugged_in'), d.sh('svc power stayon wireless'), d.out('settings get global stay_on_while_plugged_in'), d.sh('svc power stayon false'), d.out('settings get global stay_on_while_plugged_in')), ((0, ''), '7', (0, ''), '2', (0, ''), '1', (0, ''), '4', (0, ''), '0'))
    d.eq('copied', (d.sh("cmd clipboard set text 'a\u00f1  b'"), d.sh('cmd clipboard get text')), ((0, ''), (0, 'a\u00f1  b'))); d.sh('input tap 200 540; input keyevent 279'); d.ok('and pasted', d.until(lambda: 'text="a\u00f1  b"' in d.out('uiautomator dump /dev/tty')), d.out('uiautomator dump /dev/tty'))
    d.open(REL); d.eq('released: what was copied, and something else', (d.sh('cmd clipboard get text'), d.sh('cmd clipboard set text c'), d.sh('cmd clipboard get text')), ((0, 'a\u00f1  b'), (0, ''), (0, 'c')))
    d.open(DEV); d.eq('the next app has that, too', d.out('cmd clipboard get text'), 'c'); d.eq('an empty one', (d.sh("cmd clipboard set text ''"), d.sh('cmd clipboard get text')), ((0, ''), (0, '')))
    # every app that can be opened
    q = 'cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.LAUNCHER'; s = d.out(q); l = re.findall(r'^    (\S+)/\S+$', s, re.M); one = '    priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true\n    '
    d.ok('the apps', {DEV, REL} <= set(l) and HOME not in l and len(set(l)) == len(l) and s.startswith(f'{len(l)} activities found:\n  Activity #0:\n{one}'), s); d.eq('one of them', d.out(f'{q} -p {DEV}'), f'1 activities found:\n  Activity #0:\n{one}{DEV}/.Main'); d.eq('only its name', d.out(q.replace('--brief', '--components') + f' {DEV}'), f'{DEV}/.Main'); d.eq('none', d.sh(f'{q} -p no.such'), (0, 'No activities found'))
    d.eq('who runs, without a headline', (d.out('ps -A -o pid=,name='), d.out('ps -A -o pid,name').split('\n')[0]), (f'4321 {DEV}', 'PID NAME'))

class Look:
    """Somebody who has the page of --serve open"""
    def __init__(self, d):
        self.d, self.size, self.over, self.why = d, None, None, None; self.s = socket.create_connection(('127.0.0.1', d.port + 1), 20); at, b = f'localhost:{d.port + 1}', b''
        self.s.sendall(f'GET /ws HTTP/1.1\r\nHost: {at}\r\nOrigin: http://{at}\r\nSec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\n\r\n'.encode())
        while not b.endswith(b'\r\n\r\n'): b += self.exactly(1)
        self.s.settimeout(None); threading.Thread(target=self.read, daemon=True).start()
    def __enter__(self): return self
    def __exit__(self, *a): self.s.close()
    def exactly(self, n):
        b = b''
        while len(b) < n:
            x = self.s.recv(n - len(b))
            if not x: raise EOFError
            b += x
        return b
    def read(self):
        """A picture comes in pieces, and the last one has the bit 0x80. The next one comes when this one has been seen"""
        b = b''
        try:
            while True:
                k, n = self.exactly(2); x = self.exactly(n if n < 126 else int.from_bytes(self.exactly(2 if n == 126 else 8), 'big'))
                if k == 0x81: continue
                assert k & 0x7f in (0, 2), f'{k:02x} begins no message'; b += x
                if k & 0x80: self.picture(b); b = b''; self.s.sendall(b'\x81\x82\0\0\0\0ok')
        except (EOFError, OSError, AssertionError) as e: self.over = repr(e)
    def picture(self, b):
        """How large the screen is, which part of it this is, and runs of equal pixels and of others"""
        W, H, l, t, w, h = struct.unpack('<6H', b[:12]); at, o = 12, bytearray()
        while at < len(b):
            n = int.from_bytes(b[at:at + 4], 'little'); at += 4
            if n >> 31: n = (n & 0x7fffffff) * 4; o += b[at:at + n]; at += n
            else: o += b[at:at + 4] * n; at += 4
        assert len(o) == w * h * 4, f'{len(o)} bytes for {w}x{h}'
        if self.size != (W, H): self.size, self.dots = (W, H), bytearray(W * H * 4)
        for y in range(h): i = ((t + y) * W + l) * 4; self.dots[i:i + w * 4] = o[y * w * 4:][:w * 4]
    def same(self, what):
        """It shows what a screenshot shows (but for the bar at the top, which changes every second)"""
        def look():
            w, h, at = self.d.picture()
            if self.size != (w, h): self.why = self.size, (w, h); return False
            n = sum(max(abs(a - b) for a, b in zip(self.dots[(y * w + x) * 4:][:3], at(x, y))) > 8 for y in range(80, h, 37) for x in range(5, w, 31)); self.why = f'{n} points are something else'; return n == 0
        self.d.ok(what, self.d.until(look, 8) and not self.over, (self.why, self.over))

class Film:
    """The other end of a server of scrcpy 4.0, as the device panel of T3 Code speaks to it (serve-emu)"""
    COUNT = 0
    def __init__(self, d, more='', video=True, control=True, meta=True):
        Film.COUNT += 1; self.d, self.id, self.all, self.over = d, f'{0x1a2b3c00 + Film.COUNT:08x}', [], None
        self.port = int(d.a('forward', 'tcp:0', f'localabstract:scrcpy_{self.id}')[1]); d.sh('mkdir -p /data/local/tmp; echo no jar > /data/local/tmp/film.jar'); self.out = f'{d.dir}/film-{self.id}'
        with open(self.out, 'wb') as o: self.p = subprocess.Popen([d.adb, '-s', d.name, 'shell', f'CLASSPATH=/data/local/tmp/film.jar app_process / com.genymobile.scrcpy.Server 4.0 scid={self.id} log_level=info audio=false tunnel_forward=true max_size=1280 max_fps=60 video_codec_options=i-frame-interval=10 clipboard_autosync=false {more}'], env=d.env, stdin=subprocess.DEVNULL, stdout=o, stderr=o)
        self.there = d.until(lambda: f'@scrcpy_{self.id}' in d.out('cat /proc/net/unix') or self.p.poll() is not None, 10) and self.p.poll() is None
        self.v = self.c = None
        if not self.there: return
        if video: self.v = socket.create_connection(('127.0.0.1', self.port), 20)
        if control: self.c = socket.create_connection(('127.0.0.1', self.port), 20)
        if video and meta:
            h = self.exactly(81); self.head = (h[0], h[1:65].rstrip(b'\0').decode(), h[65:69], *struct.unpack('>III', h[69:])); self.size = self.head[-2:]
            threading.Thread(target=self.read, daemon=True).start()
    def __enter__(self): return self
    def __exit__(self, *a):
        for s in (self.v, self.c):
            if s: s.close()
        self.p.kill(); self.p.wait(); self.d.a('forward', '--remove', f'tcp:{self.port}')
    def exactly(self, n):
        b = b''
        while len(b) < n:
            x = self.v.recv(n - len(b))
            if not x: raise EOFError
            b += x
        return b
    def read(self):
        """(when, what, microseconds, bytes) of every packet"""
        self.v.settimeout(None)
        try:
            while True:
                h = self.exactly(12); a, n = struct.unpack('>QI', h)
                if a >> 63: self.size = struct.unpack('>II', h[4:]); self.all.append((time.time(), 'session', 0, self.size)); continue
                self.all.append((time.time(), 'config' if a >> 62 & 1 else 'key' if a >> 61 & 1 else 'delta', a & (1 << 61) - 1, self.exactly(n)))
        except (EOFError, OSError) as e: self.over = repr(e)
    def kinds(self, since=0): return [x[1] for x in self.all[since:]]
    def tell(self, *m): self.c.sendall(b''.join(m))
    def finger(self, action, x, y, who=2 ** 64 - 2): self.tell(struct.pack('>BBQIIHHHII', 2, action, who, x, y, *self.size, 0 if action == 1 else 0xffff, 0, 0))
    def tap(self, x, y): self.finger(0, x, y); self.finger(1, x, y)
    def key(self, k): self.tell(*(struct.pack('>BBIII', 0, a, k, 0, 0) for a in (0, 1)))
    def shows(self):
        """Width and height of what a decoder has now, and the brightness of a point"""
        l = list(self.all); at = max((i for i, x in enumerate(l) if x[1] == 'config'), default=None)
        if at is None: return 0, 0, None
        f, (w, h) = f'{self.d.dir}/film-{self.id}.h264', self.size; open(f, 'wb').write(b''.join(x[3] for x in l[at:] if x[1] != 'session'))
        r = subprocess.run([decoder(), f, f + '.yuv'], capture_output=True, text=True); b = open(f + '.yuv', 'rb').read() if os.path.exists(f + '.yuv') else b''; n = w * h * 3 // 2; os.path.exists(f + '.yuv') and os.remove(f + '.yuv')
        if len(b) < n or len(b) % n or r.returncode or ' 0 broken' not in r.stdout: self.d.ok('it can be decoded', False, (r.returncode, r.stdout[-300:], r.stderr[-300:], len(b), n)); return 0, 0, None
        return w, h, lambda x, y: b[len(b) - n + y * w + x]
    def pace(self, since=0):
        """Milliseconds from one picture to the next while something moves, as the film itself says: half of them are no longer"""
        t = [x[2] for x in self.all[since:] if x[1] in ('key', 'delta') and len(x[3]) > 300]; return statistics.median(b - a for a, b in zip(t, t[1:])) / 1000 if len(t) > 9 else 1e9
    def same(self, what, by=1, off=0, was=None):
        """The film shows what a screenshot shows, or this one from before: that many times smaller, and so far from the top"""
        def look():
            w, h, at = self.shows(); sw, sh, dot = was or self.d.picture(); h -= 2 * off
            if not at or abs(sw / by - w) > 1 or abs(sh / by - h) > 1: self.why = (w, h, sw, sh); return False
            v, part = [], lambda k: range(int(k * by), max(int((k + 1) * by), int(k * by) + 1))
            for y in range(4, h - 4, 19):
                for x in range(4, w - 4, 17): r, g, b = (sum(c) / len(c) for c in zip(*(dot(i, j) for i in part(x) for j in part(y)))); v.append(abs(16 + (.2126 * r + .7152 * g + .0722 * b) * 219 / 255 - at(x, y + off)))
            self.why = f'on the average {sum(v) / len(v):.2f} away, {sum(e > 24 for e in v)} of {len(v)} points are something else'; return sum(v) / len(v) < 2.5 and sum(e > 24 for e in v) * 50 < len(v)
        self.d.ok(what, self.d.until(look, 8), (self.why, self.kinds()[-9:], self.over))
def smooth(d, film):
    """A list moves under a finger. `film` does what it is given, and says how far the pictures that it has of that are from each other, in milliseconds"""
    preferences(d); time.sleep(1); l = []
    while len(l) < 4 and min(l, default=99) > 28: l.append(film(lambda: d.sh('input swipe 360 1000 360 300 900; input swipe 360 300 360 1000 900; sleep .5')))
    d.ok('what moves is as smooth as on the screen', min(l) <= 28, l)
def windows(d):
    """A window over the app comes and goes as its style says, and what lies behind it gets darker with it. How long that takes somebody has set: here ten times as long, and then no time at all"""
    def look():
        """Where the red one begins, and how bright it is above it"""
        w, h, at = d.picture(); return next((y for y in range(300, h, 4) if at(360, y)[0] > 2 * at(360, y)[1]), h), at(360, 300)[0]
    def seen(do, s):
        """All that is to be seen from then on, one after the other"""
        l, end = [look()], time.time() + s; do()
        while time.time() < end: l.append(look())
        return [a for a, b in zip(l, [None, *l]) if a != b]
    comes, goes = lambda: d.sh(f'am start -n {DEV}/id.tinydroid.dev.Main --es do over'), lambda: d.sh('input keyevent BACK')
    d.open(DEV, '--es do still'); d.hears('a white page', '^still$'); d.until(lambda: look() == (1280, 255))
    for times in 10, 0:
        d.sh(f'settings put global window_animation_scale {times}')
        for what, do, end in ('comes', comes, (648, 128)), ('goes', goes, (1280, 255)):
            l = seen(do, 4.5 if times else 1.5); d.ok(f'{times}: it {what}', abs(l[-1][0] - end[0]) < 5 and abs(l[-1][1] - end[1]) < 3, l)
            for k, name in enumerate(('where it is', 'how bright it is behind it')):
                v = [x[k] for x, y in zip(l, [(None, None), *l]) if x[k] != y[k]]; d.ok(f'{times}: it {what}, {name}', v in (sorted(v), sorted(v)[::-1]) and (len(v) > 7 if times else len(v) == 2), v)
    d.sh('settings delete global window_animation_scale')
def film(d):
    """Somebody films the screen and holds a finger on the picture"""
    d.open(DEV); d.sh('logcat -c'); wait = lambda f, t=5: d.until(f, t)
    with Film(d) as f:
        if not d.ok('the server is there', f.there, open(f.out).read()): return
        d.eq('what it says first', f.head, (0, d.out('getprop ro.product.model'), b'h264', 0x80000000, 720, 1280)); d.ok('parameters, and a picture that needs none before it', wait(lambda: f.kinds()[:2] == ['config', 'key']), f.kinds())
        d.eq('its file is not left behind', d.sh('test -e /data/local/tmp/film.jar'), (1, ''))
        d.like('for every browser', '^0000000167 ?42e0', f.all[0][3].hex()); d.ok('nobody else can call', f'@scrcpy_{f.id}' not in d.out('cat /proc/net/unix')); f.same('the app')
        # nothing happens, and somebody still wants to know that it is not over
        time.sleep(1); n = len(f.all); time.sleep(5); l = f.all[n:]; d.ok('a screen that stands still costs nothing', 2 <= len(l) and sum(len(x[3]) for x in l) < 4000 and 'key' not in f.kinds(n), [(x[1], len(x[3])) for x in l]); d.ok('and it is told no more often than that (the bar at the top changes every second)', len(l) < 12, len(l))
        n = len(f.all); f.tell(b'\x11'); d.ok('a new beginning', wait(lambda: f.kinds(n)[:1] == ['config'] and 'key' in f.kinds(n)[1:3], 2), f.kinds(n)); f.same('and the same picture')
        t = [x[2] for x in f.all if x[1] in ('key', 'delta')]; d.ok('time goes on', t == sorted(t) and t[-1] - t[0] > 4e6, t)
        # hands
        n = len(f.all); t = time.time(); f.tap(200, 200); d.hears('a finger', '^pressed 1$'); d.ok('one sees that', wait(lambda: len(f.all) > n and max(len(x[3]) for x in f.all[n:]) > 100), f.kinds(n)); f.same('and what has come of it')
        f.finger(0, 200, 200); f.finger(0, 300, 200, 7); f.finger(1, 300, 200, 7); f.finger(1, 200, 200); d.hears('a second finger is not the first one', '^pressed 2$'); d.sh('sleep .3'); d.ok('and is nothing by itself', not d.heard('^pressed 3$', .5), d.last)
        f.tap(200, 540); w = 'a\u00e9 b'.encode(); f.tell(b'\x01' + struct.pack('>I', len(w)) + w); d.ok('text', wait(lambda: 'text="a\u00e9 b"' in d.out('uiautomator dump /dev/tty')), d.out('uiautomator dump /dev/tty')); f.key(67); d.ok('a key', wait(lambda: 'text="a\u00e9 "' in d.out('uiautomator dump /dev/tty')), d.out('uiautomator dump /dev/tty')); f.same('what was written')
        def moving(it): n = len(f.all); it(); return f.pace(n)
        smooth(d, moving); f.same('and sharp when it has come to rest'); d.open(DEV)
        # the device goes over to another app, and with it the film
        n = len(f.all); f.finger(0, 200, 200); d.open(REL); f.finger(1, 200, 200); d.ok('another app: the film goes on', wait(lambda: 'key' in f.kinds(n), 12) and not f.over and f.p.poll() is None, (f.kinds(n), f.over, open(f.out).read())); f.same('and shows that one'); d.ok('it has the size that it had', 'session' not in f.kinds(), f.kinds(n))
        t = [x[2] for x in f.all if x[1] in ('key', 'delta')]; d.ok('time goes on there, too', t == sorted(t), t[-9:])
        f.tap(200, 200); d.hears('released: a finger', '^pressed 1$'); f.key(4); d.ok('released: a key', d.front(HOME), d.out('dumpsys window | grep mCurrentFocus'))
        # windows that nobody may take a picture of
        n = len(f.all); d.open(DEV, cls='id.tinydroid.dev.Main\\$Secret'); wait(lambda: 'key' in f.kinds(n), 12); d.ok('a secret window is black', wait(lambda: (lambda at: at and {at(360, 640), at(100, 1200), at(700, 400)} == {16})(f.shows()[2])), (f.kinds(n), f.over)); f.key(4); d.ok('it is not secret any more', wait(lambda: (lambda at: at and at(360, 640) > 40)(f.shows()[2])), f.kinds(n))
        # it is turned
        d.open(DEV); n = len(f.all); d.sh('wm set-user-rotation lock 1'); d.ok('turned: a picture of another size', wait(lambda: 'session' in f.kinds(n) and f.size == (1280, 720)), (f.kinds(n), f.size)); d.ok('and it begins anew', wait(lambda: (lambda k: k[k.index('session') + 1:][:2] == ['config', 'key'])(f.kinds(n))), f.kinds(n)); f.same('the app, lying')
        d.sh('logcat -c'); f.tap(200, 200); d.hears('a finger there', '^pressed'); d.sh('wm set-user-rotation lock 0'); d.ok('and back', wait(lambda: f.size == (720, 1280)), f.size); f.same('the app, standing')
        # two at a time, and one that is smaller
        with Film(d, 'max_size=640', control=False) as g:
            d.ok('another one', g.there and g.head[-2:] == (360, 640), g.there and g.head); g.same('half as large', 2); f.same('and the first one')
        with Film(d, 'video=false send_dummy_byte=false send_device_meta=false send_stream_meta=false send_frame_meta=false', video=False) as g:
            g.size = (360, 640); d.sh('logcat -c'); g.tap(200, 200); d.hears('one without a picture: the dots are those of the screen', '^pressed'); g.c.settimeout(.3)
            try: r = g.c.recv(9)
            except socket.timeout: r = 'nothing'
            d.eq('that says nothing', r, 'nothing')
        with Film(d, 'raw_stream=true control=false cleanup=false', control=False, meta=False) as g: d.like('nothing but the stream', '^00000001 ?67', g.exactly(9).hex()); d.eq('and this file stays', d.out('cat /data/local/tmp/film.jar'), 'no jar')
        f.v.close(); f.c.close(); d.ok('it ends with its connections', d.until(lambda: f.p.poll() is not None, 5) and f.p.returncode == 0, (f.p.poll(), open(f.out).read()))
    # there is a page for the screen, and nobody looks at it: what that has not seen is nothing new for a film
    d.p.terminate(); d.p.wait(); d.go('--serve', str(d.port + 1))
    with Film(d) as f:
        d.ok('a page that nobody looks at: there is a film', f.there and wait(lambda: 'key' in f.kinds()), f.kinds()); time.sleep(2); n = len(f.all); time.sleep(5); d.ok('and nothing new when nothing happens', len(f.all) - n < 12, len(f.all) - n); n = len(f.all); d.open(DEV); d.ok('but it goes on', wait(lambda: 'key' in f.kinds(n), 12), f.kinds(n)); f.same('and shows the app')
    with d.away(): pass
    d.says('another version', 1, r'server version \(4.0\) does not match the client \(3.3\)', 'shell', 'CLASSPATH=/data/local/tmp/film.jar app_process / com.genymobile.scrcpy.Server 3.3 tunnel_forward=true audio=false')
    d.says('another program', 1, 'app_process: ', 'shell', 'CLASSPATH=/data/local/tmp/film.jar app_process / some.other.Main')
def aside(d):
    """What a shell lets go on beside itself (`&`): it has a number, for whoever wants to know of it later, and goes on when the shell is over"""
    d.open(DEV); there = lambda n: d.sh(f'test -d /proc/{n}'); t = time.time(); n = d.out('sleep 60 >/dev/null 2>&1 & echo $!'); d.ok('nobody waits for it', n.isdigit() and time.time() - t < 9, (n, time.time() - t)); d.eq('it is there', there(n), (0, ''))
    d.eq('under its name', d.out(f"tr '\\0' ' ' < /proc/{n}/cmdline; echo; cat /proc/{n}/comm; ps -A -o pid=,user=,name= | grep {n}; pidof sleep; kill -0 {n} && echo yes"), f'sleep 60 \nsleep\n{n} shell sleep\n{n}\nyes')
    a = d.out(f'cat /proc/{n}/stat').rsplit(')', 1)[-1].split(); up = float(d.out('cat /proc/uptime').split()[0]); d.ok('and since when', len(a) == 50 and a[0] == 'S' and 0 <= up - int(a[19]) / 100 < 30, (a, up)); d.ok('in the list of all', n in d.out('ls /proc').split(), d.out('ls /proc'))
    d.eq('not for an app', d.sh(f'run-as {DEV} test -d /proc/{n}'), (1, '')); d.eq('told to go', d.sh(f'kill {n}'), (0, '')); d.eq('it has gone', there(n), (1, '')); d.says('nobody is there any more', 1, 'No such process', 'shell', f'kill {n}')
    # whoever may still say something to the shell keeps it open, as on a phone
    d.eq('beside each other', d.out('(sleep 1; echo later) & echo now'), 'now\nlater'); d.eq('somebody waits for all of them', d.out('(sleep 1; echo a) & (sleep .3; echo b) & wait; echo c'), 'b\na\nc')
    d.eq('and whoever reads from it', d.out('{ (sleep .3; echo b) & echo a; } | cat; x=$( (sleep .3; echo d) & echo c); echo $x'), 'a\nb\nc d')
    d.eq('for one, and how it ended', d.out('(exit 3) & wait $!; echo $?; sleep 60 & kill $!; wait $!; echo $?; wait 1; echo $?'), '3\n143\n127'); d.eq('it has no input', d.a('shell', 'cat & wait; echo b', input=b'a\n'), (0, 'b'))
    d.eq('two have two numbers', len(set(d.out('sleep 1 & echo $!; sleep 1 & echo $!').split())), 2); d.eq('in the name of an app', d.out(f"run-as {DEV} sh -c '(id -u; echo a > files/aside) & wait; cat files/aside'"), '10085\na')
    d.eq('it is done some time', (d.sh('(sleep 1; echo a > /data/local/tmp/aside) >/dev/null 2>&1 &'), d.until(lambda: d.out('cat /data/local/tmp/aside 2>/dev/null') == 'a', 5), d.sh('rm /data/local/tmp/aside')), ((0, ''), True, (0, '')))

class Shot(Film):
    """What screenrecord has made: a file with the pictures of a film"""
    def __init__(self, d, name, until=1e9):
        self.d, self.id, self.over = d, os.path.basename(name), None; f = f'{d.dir}/{self.id}'; d.a('pull', name, f); b = open(f, 'rb').read()
        def boxes(b):
            while b:
                n = int.from_bytes(b[:4], 'big'); assert 8 <= n <= len(b), (n, len(b)); yield b[4:8].decode(), b[8:n]; b = b[n:]
        def inside(b, *way):
            for k in way: b = dict(boxes(b))[k]
            return b
        def table(k, skip): t = inside(st, k); return list(struct.unpack(f'>{len(t) // 4}I', t))[skip:]
        self.order = [k for k, _ in boxes(b)]; md = inside(b, 'moov', 'trak', 'mdia'); st = inside(md, 'minf', 'stbl'); _, _, _, scale, long = struct.unpack('>5I', inside(md, 'mdhd')[:20]); self.long = long / scale
        a = inside(st, 'stsd')[8:]; a = dict(boxes(a))['avc1']; self.size = struct.unpack('>HH', a[24:28]); c = inside(a[78:], 'avcC'); n = c[7] + c[6] * 256; self.all = [(0, 'config', 0, b'\0\0\0\1' + c[8:8 + n] + b'\0\0\0\1' + c[8 + n + 3:])]
        long, sizes, keys, at = table('stts', 2), table('stsz', 3), table('stss', 2), table('stco', 2)[0]; long = [x for k, x in zip(long[::2], long[1::2]) for _ in range(k)]; self.sums = (len(long) == len(sizes) and sum(long) / scale == self.long and at + sum(sizes) + 4 == b.rindex(b'moov'))
        t = 0
        for i, (n, x) in enumerate(zip(sizes, long)):
            if t / scale > until: break
            p, o = b[at:at + n], b''
            while p: k = int.from_bytes(p[:4], 'big'); o += b'\0\0\0\1' + p[4:4 + k]; p = p[4 + k:]
            self.all.append((0, 'key' if i + 1 in keys else 'delta', t * 10 ** 6 // scale, o)); at += n; t += x
def record(d):
    """screenrecord: the screen in a file, for whoever works with the device from outside (as agent-device does it)"""
    f, g = '/sdcard/film.mp4', '/sdcard/other.mp4'; gone = lambda n: d.until(lambda: d.sh(f'test -d /proc/{n}') == (1, ''), 5); size = lambda f: int(d.out(f'stat -c %s {f} 2>/dev/null') or 0)
    def begins(more='', f=f): return d.out(f'screenrecord {more} {f} >/dev/null 2>{f}.err & echo pid:$!').removeprefix('pid:')
    def ends(what, *n):
        for x in n: d.eq(f'{what}: told to stop', d.sh(f'kill -2 {x}'), (0, ''))
        d.ok(f'{what}: it has stopped', all(gone(x) for x in n), d.out('ps -A')); d.eq(f'{what}: no complaints', d.out(f'cat {f}.err'), '')
    d.open(DEV); d.sh(f'rm -f {f} {g}'); t = time.time(); n = begins('--bit-rate 8000000')
    if not d.ok('it goes on by itself', n.isdigit() and time.time() - t < 9, n): return
    d.ok('there is something at once', d.until(lambda: size(f), 1), d.out(f'cat {f}.err')); who = lambda: (d.out(f"tr '\\0' '\\n' < /proc/{n}/cmdline"), d.out(f'cat /proc/{n}/stat').rsplit(')', 1)[-1].split()[19:20], d.out('ps -A -o pid=,name= | grep screenrecord')); was = who(); d.eq('who it is', was[::2], (f'screenrecord\n--bit-rate\n8000000\n{f}', f'{n} screenrecord'))
    d.sh('input tap 200 200; sleep 1'); before, at = d.picture(), time.time() - t; time.sleep(1); d.open(REL); d.eq('another app: it is still the same one', who(), was); time.sleep(2); ends('a film', n); long = time.time() - t
    s = Shot(d, f); d.eq('a file that everybody knows', (s.order, s.size, s.sums, s.kinds()[:2]), (['ftyp', 'mdat', 'moov'], (720, 1280), True, ['config', 'key'])); d.ok('as long as it took', long - 4 < s.long < long + 1, (s.long, long)); s.same('it shows what there is at the end')
    p = Shot(d, f, at); d.ok('there are more pictures than that', 2 < len(p.all) < len(s.all), (len(p.all), len(s.all))); p.same('and what there was before', was=before)
    # the device is turned: the film is as large as it was
    d.open(DEV); n = begins(); time.sleep(1); d.sh('wm set-user-rotation lock 1'); time.sleep(2); ends('turned', n); s = Shot(d, f); d.eq('turned: its size', s.size, (720, 1280)); s.same('turned: all of the screen, smaller', 1280 / 720, 438); w, h, at = s.shows(); d.ok('turned: nothing beside it', at and {at(x, y) for x in (3, 360, 716) for y in (3, 430, 850, 1276)} == {16}, at and [at(360, y) for y in range(424, 450)]); d.sh('wm set-user-rotation lock 0')
    # two at a time, and one that is smaller
    n = begins(), begins('--size=360x640', g); d.ok('two at a time', all(d.until(lambda: size(x) > 999, 5) for x in (f, g)) and n[0] != n[1], n); ends('two', *n); Shot(d, f).same('one of them'); Shot(d, g).same('and the smaller one', 2)
    def moving(it): n = begins(); time.sleep(.5); it(); ends('smooth', n); return Shot(d, f).pace()
    smooth(d, moving); Shot(d, f).same('and sharp when it has come to rest')
    # somebody waits for it
    t = time.time(); d.says('so long and no longer', 0, '^$', 'shell', f'screenrecord --time-limit 2 {f}'); t = time.time() - t; s = Shot(d, f); d.ok('two seconds', 2 <= t < 8 and 1.9 < s.long < 3, (t, s.long))
    pid = lambda: d.until(lambda: d.out('pidof screenrecord'), 5)
    with d.reads('waits', 'shell', f'screenrecord {f}') as (p, said): n = pid(); d.open(REL); time.sleep(1); d.eq('it goes on in the next app, and somebody still waits', (d.out('pidof screenrecord'), p.poll()), (n, None)); d.sh('pkill -INT screenrecord'); d.ok('it is stopped by its name', d.until(lambda: p.poll() is not None, 5) and p.returncode == 0 and said() == '', (p.poll(), said()))
    Shot(d, f).same('and has shown that one')
    with d.reads('leaves', 'shell', f'screenrecord {f}') as (p, said): n = pid(); d.ok('and again', n and d.until(lambda: size(f) > 999, 5), n)
    d.ok('whoever waited has gone: so does it', gone(n), d.out('ps -A')); Shot(d, f).same('and the film is whole'); n = begins(); d.sh(f'kill -9 {n}'); d.ok('it can be ended at once', gone(n), d.out('ps -A'))
    for a, c, e in (('', 2, r'Must specify output file \(see --help\)\.'), (f'--size 12 {f}', 2, "Invalid size '12', must be width x height"), (f'--bit-rate 5 {f}', 2, r'Bit rate 5bps outside acceptable range \[100000,200000000\]'), (f'--time-limit 999 {f}', 2, r'Time limit 999s outside acceptable range \[1,180\]'), (f'--wow {f}', 2, 'unknown option -- wow'), ('/system/film.mp4', 1, "Unable to open '/system/film.mp4': Read-only file system")): d.says(f'no: screenrecord {a}', c, e, 'shell', f'screenrecord {a}')
    d.sh(f'rm -f {f}* {g}*')
def change(d):
    """A command that comes while one app makes way for the next: what was asked for last is what opens, and whoever has asked hears so"""
    start = lambda p, *a: ' '.join(('am start', *a, f'-n {p}/id.tinydroid.dev.Main')); gohome = 'am start -a android.intent.action.MAIN -c android.intent.category.HOME'
    stop, x = f'am force-stop {DEV}', '/data/local/tmp/x.apk'; d.a('push', APK['dev'], x)
    for c, p in ((f'{stop}; {start(REL)}', REL), (f'{stop} & {start(REL)} & wait', REL), (f'{stop}; am start -a android.intent.action.VIEW -d dev://there -p {REL}', REL), (f'{stop}; am start -a android.intent.action.VIEW -d {REL}://there', REL), (f'{stop}; {start(DEV, "-S")}', DEV), (f'pm clear {DEV}; monkey -p {REL} -c android.intent.category.LAUNCHER 1', REL),
                 (f'pm install -r {x} && {start(DEV)}', DEV), (f'{start(REL)}; {gohome}', HOME), (f'{start(REL)}; {stop}', REL), (f'input keyevent 3; {start(DEV)}', DEV)):
        d.open(DEV); d.says(f'answered: {c}', 0, '^done$', 'shell', f'{c}; echo done')
        # (it is there, and nothing comes after it)
        there = d.front(p); time.sleep(1); d.ok(f'{p} opens: {c}', there and d.front(p), d.out('ps -A | grep 4321; dumpsys window | grep mCurrentFocus'))
    d.open(DEV); d.says('-W waits for it', 0, '^Status: ok$', 'shell', f'{stop}; {start(REL, "-W")}')
    d.open(DEV); d.says('one that has just gone does not open', 1, r'Activity class \{.*\} does not exist\.', 'shell', f'pm uninstall {DEV}; {start(DEV)}'); d.ok('but the home screen', d.front(HOME), d.out('ps -A | grep 4321')); d.sh(f'pm install {x}'); d.open(DEV)
    d.says('and by another connection: it stops', 0, '', 'shell', stop); d.says('it opens', 0, '^Starting: ', 'shell', start(DEV)); d.ok('it is there', d.front(DEV))
    for _ in range(5):
        d.open(DEV); s = d.out(f'input keyevent 3; n=0; while [ $n -lt 500 ]; do {start(REL)}; {start(DEV)}; n=$((n + 1)); done'); l = re.findall(r'^Starting: .* cmp=([\w.]+)/', s, re.M)
        d.ok('the last one that it says it starts is there', l and d.front(l[-1]), f'{len(l)} times, the last one {l[-1:]}, and there is\n' + d.out('ps -A | grep 4321'))
    d.sh(f'rm {x}')
def decoder():
    """core/examples/avc.rs, which makes pictures of a stream"""
    if not getattr(decoder, 'at', None): subprocess.run(['cargo', 'build', '--profile', 'quick', '-q', '-p', 'tinydroid-core', '--example', 'avc'], cwd=HERE, check=True, capture_output=True); decoder.at = f'{HERE}/target/quick/examples/avc'
    return decoder.at
PARTS = (quiet, roomy, calm, hands, scripts, instrument, beside, shell, change, aside, installer, pictures, named, looks, home, bar, below, cutout, windows, film, record, network, wifi, streams, tools)
def helper():
    """tests/beside, as people get it"""
    o, src = f'{HERE}/target/beside.apk', f'{HERE}/tests/beside'
    if not os.path.exists(o) or os.path.getmtime(o) < max(os.path.getmtime(os.path.join(p, f)) for p, _, l in os.walk(src) for f in l): subprocess.run(['bash', f'{HERE}/tests/apk.sh', src, o], env=os.environ | {'RELEASE': '1'}, capture_output=True, check=True)
    return o
def other_dev():
    """The app under its own name, signed with another key"""
    o = f'{HERE}/target/dev2.apk'; b = os.environ.get('TOOLS') or os.path.expanduser('~/tinydroid-tools')
    subprocess.run(['java', '-jar', f'{b}/android-15/lib/apksigner.jar', 'sign', '--ks', f'{HERE}/target/other.keystore', '--ks-pass', 'pass:android', '--out', o, APK['dev']], capture_output=True, check=True); return o
def tampered_dev():
    """The app with one byte changed after it was signed"""
    o = f'{HERE}/target/dev-tampered.apk'; b = bytearray(open(APK['dev'], 'rb').read()); i = zipfile.ZipFile(APK['dev']).getinfo('classes.dex'); n, e = struct.unpack_from('<HH', b, i.header_offset + 26); b[i.header_offset + 30 + n + e + 100] ^= 1; open(o, 'wb').write(b); return o
def block(b):
    eocd = b.rfind(b'PK\x05\x06'); cd = struct.unpack_from('<I', b, eocd + 16)[0]; size = struct.unpack_from('<Q', b, cd - 24)[0]; at = cd - size - 8
    o, found = at + 8, None
    while o + 12 <= cd - 24:
        n, id = struct.unpack_from('<QI', b, o)
        if id == 0xf05368c0: return eocd, cd, at, o, 8 + n
        if id == 0x7109871a: found = eocd, cd, at, o, 8 + n
        o += 8 + n
    if found: return found
    raise ValueError('no signing block entry')
def twice_dev():
    """The app with its signing block entry in the block twice; what is signed does not cover the block"""
    o = f'{HERE}/target/dev-twice.apk'; b = bytearray(open(APK['dev'], 'rb').read()); eocd, cd, at, entry, n = block(b)
    b[cd - 24:cd - 24] = b[entry:entry + n]
    for q in (at, cd + n - 24): struct.pack_into('<Q', b, q, struct.unpack_from('<Q', b, q)[0] + n)
    struct.pack_into('<I', b, eocd + n + 16, cd + n); open(o, 'wb').write(b); return o
def key_dev():
    """The app with one byte of the signer's public key changed; the signature still checks against the certificate"""
    o = f'{HERE}/target/dev-key.apk'; b = bytearray(open(APK['dev'], 'rb').read()); _, _, _, entry, _ = block(b)
    def part(q):
        n = struct.unpack_from('<I', b, q)[0]; return q + 4, n
    q, _ = part(entry + 12); q, _ = part(q)  # the sequence, then the first signer
    q, n = part(q); q += n  # its signed data
    if struct.unpack_from('<I', b, entry + 8)[0] == 0xf05368c0: q += 8  # the oldest and newest Android of a v3 signer
    q, n = part(q); q += n  # its signatures
    q, n = part(q); b[q + n - 1] ^= 1  # its public key
    open(o, 'wb').write(b); return o
def old_dev():
    """The app signed only with the scheme of Android before 7, by the same key"""
    o = f'{HERE}/target/dev-v1.apk'; b = os.environ.get('TOOLS') or os.path.expanduser('~/tinydroid-tools')
    subprocess.run(['java', '-jar', f'{b}/android-15/lib/apksigner.jar', 'sign', '--ks', f'{b}/debug.keystore', '--ks-pass', 'pass:android', '--v1-signing-enabled', 'true', '--v2-signing-enabled', 'false', '--v3-signing-enabled', 'false', '--out', o, APK['dev']], capture_output=True, check=True); return o
if __name__ == '__main__':
    if sys.argv[1] == 'halves': halves(int(sys.argv[2])); sys.exit()
    APK = build(); d = Device(os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2]), int(os.environ.get('PORT', 6300)), os.environ.get('ADB') or shutil.which('adb') or os.path.expanduser('~/tinydroid-tools/platform-tools/adb'))
    try:
        for n in ('dev', 'rel', 'other'): d.says(f'install {n}', 0, '^Success$', 'install', '-r', APK[n])
        for f in PARTS:
            if sys.argv[3:] and f.__name__ not in sys.argv[3:]: continue
            t = time.time(); f(d); print(f'{f.__name__}: {time.time() - t:.0f} s', flush=True)
    finally: d.end()
    print(f'{d.n - d.bad} ok, {d.bad} failed'); sys.exit(d.bad > 0)
