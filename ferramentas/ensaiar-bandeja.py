"""O X que esconde e o ícone ao lado do relógio, num Windows de verdade.

    cargo build -p central && cargo build -p saga-force --features saga-force/foto
    PYTHONUTF8=1 python ferramentas/ensaiar-bandeja.py

Acontece numa área de trabalho à parte, que não aparece na tela de ninguém, com um servidor local. Lá não há
barra de tarefas: este programa faz o papel dela, anota o que o app pede e clica no ícone dele. As fotos
ficam em `fotos/bandeja-*.bmp`."""
import ctypes as C, ctypes.wintypes as W, hashlib, json, os, pathlib, shutil, socket, sqlite3, subprocess, sys, tempfile, threading, time
import urllib.request
from struct import pack, unpack_from

F = pathlib.Path(__file__).resolve().parent.parent
(F / 'fotos').mkdir(exist_ok=True)
APP, NOME = F / 'target/debug/saga-force.exe', 'SAGA FORCE'
TOKEN = 'token-de-mentira-fedcba9876543210'
u, k, g, adv = C.WinDLL('user32', use_last_error=True), C.WinDLL('kernel32', use_last_error=True), C.WinDLL('gdi32'), C.WinDLL('advapi32')
PROC = C.WINFUNCTYPE(C.c_ssize_t, W.HWND, W.UINT, W.WPARAM, W.LPARAM)
class WC(C.Structure):
    _fields_ = [('style', W.UINT), ('proc', PROC), ('a', C.c_int), ('b', C.c_int), ('inst', W.HANDLE), ('icon', W.HANDLE), ('cur', W.HANDLE), ('bg', W.HANDLE), ('menu', W.LPCWSTR), ('nome', W.LPCWSTR)]
class SI(C.Structure):
    _fields_ = [('cb', W.DWORD), ('r', W.LPWSTR), ('desk', W.LPWSTR), ('title', W.LPWSTR)] + [(n, W.DWORD) for n in 'x y xs ys xc yc fa fl'.split()] + [('sw', W.WORD), ('r2', W.WORD), ('r3', C.c_void_p), ('i', W.HANDLE), ('o', W.HANDLE), ('e', W.HANDLE)]
class PI(C.Structure):
    _fields_ = [('p', W.HANDLE), ('t', W.HANDLE), ('pid', W.DWORD), ('tid', W.DWORD)]
class GUI(C.Structure):
    _fields_ = [('cb', W.DWORD), ('fl', W.DWORD)] + [(n, W.HWND) for n in 'active focus capture menu move caret'.split()] + [('rc', W.RECT)]
for f, r, a in [
    (u.CreateDesktopW, W.HANDLE, [W.LPCWSTR, C.c_void_p, C.c_void_p, W.DWORD, W.DWORD, C.c_void_p]),
    (u.CloseDesktop, W.BOOL, [W.HANDLE]), (u.SetThreadDesktop, W.BOOL, [W.HANDLE]),
    (u.PostMessageW, W.BOOL, [W.HWND, W.UINT, W.WPARAM, W.LPARAM]), (u.IsIconic, W.BOOL, [W.HWND]), (u.IsWindowVisible, W.BOOL, [W.HWND]),
    (u.ShowWindowAsync, W.BOOL, [W.HWND, C.c_int]), (u.GetClassNameW, C.c_int, [W.HWND, W.LPWSTR, C.c_int]),
    (u.GetWindowTextW, C.c_int, [W.HWND, W.LPWSTR, C.c_int]), (u.GetWindowThreadProcessId, W.DWORD, [W.HWND, C.POINTER(W.DWORD)]),
    (u.GetClientRect, W.BOOL, [W.HWND, C.c_void_p]), (u.GetDC, W.HDC, [W.HWND]), (u.ReleaseDC, C.c_int, [W.HWND, W.HDC]),
    (u.PrintWindow, W.BOOL, [W.HWND, W.HDC, W.UINT]), (u.DefWindowProcW, C.c_ssize_t, [W.HWND, W.UINT, W.WPARAM, W.LPARAM]),
    (u.CreateWindowExW, W.HWND, [W.DWORD, W.LPCWSTR, W.LPCWSTR, W.DWORD] + [C.c_int] * 4 + [W.HWND, W.HANDLE, W.HANDLE, C.c_void_p]),
    (g.CreateCompatibleDC, W.HDC, [W.HDC]), (g.CreateDIBSection, W.HBITMAP, [W.HDC, C.c_void_p, W.UINT, C.c_void_p, W.HANDLE, W.DWORD]),
    (g.SelectObject, W.HGDIOBJ, [W.HDC, W.HGDIOBJ]), (g.DeleteObject, W.BOOL, [W.HGDIOBJ]), (g.DeleteDC, W.BOOL, [W.HDC]),
    (adv.CredDeleteW, W.BOOL, [W.LPCWSTR, W.DWORD, W.DWORD]),
]: f.restype, f.argtypes = r, a

feito = []
def ok(certo, diz): feito.append((bool(certo), diz)); print(('  ok   ' if certo else '  ERRO ') + diz, flush=True); return certo
def esperar(f, prazo=20.):
    fim = time.time() + prazo
    while time.time() < fim:
        r = f()
        if r: return r
        time.sleep(.03)
def continua(f, por=1.):
    """Se uma coisa vale o tempo todo, e não só no instante em que se olhou."""
    fim = time.time() + por
    while time.time() < fim:
        if not f(): return False
        time.sleep(.05)
    return True

MESA = f'saga-force-bandeja-{os.getpid()}'
mesa = u.CreateDesktopW(MESA, None, None, 0, 0x10000000, None); assert mesa, C.get_last_error()
assert u.SetThreadDesktop(mesa), C.get_last_error()
abertos = []
def abrir(*args):
    si, pi = SI(), PI(); si.cb = C.sizeof(SI); si.desk = MESA
    amb = ''.join(f'{a}={b}\0' for a, b in {**os.environ, **AMB}.items()) + '\0'
    amb = C.create_unicode_buffer(amb, len(amb)); linha = C.create_unicode_buffer(subprocess.list2cmdline([str(APP), *args]))
    assert k.CreateProcessW(None, linha, None, None, False, 0x400 | 0x08000000, amb, str(E), C.byref(si), C.byref(pi)), C.get_last_error()
    k.CloseHandle(W.HANDLE(pi.t)); abertos.append(W.HANDLE(pi.p)); return pi.pid, W.HANDLE(pi.p)
def vivo(h): return k.WaitForSingleObject(h, 0) == 0x102
def saiu(h, prazo=10): return k.WaitForSingleObject(h, int(prazo * 1000)) == 0
def janelas(classe=None, titulo=None, pid=None):
    achadas = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cada(h, _):
        c, t, p = C.create_unicode_buffer(200), C.create_unicode_buffer(200), W.DWORD()
        u.GetClassNameW(h, c, 200); u.GetWindowTextW(h, t, 200); u.GetWindowThreadProcessId(h, C.byref(p))
        if classe in (None, c.value) and titulo in (None, t.value) and pid in (None, p.value): achadas.append(h)
        return True
    u.EnumDesktopWindows(W.HANDLE(mesa), cada, 0); return achadas
def foto(h, nome):
    r = W.RECT(); u.GetClientRect(h, C.byref(r)); w, a = r.right, r.bottom
    if not w or not a: return 0
    dc = u.GetDC(h); m = g.CreateCompatibleDC(dc); bits = C.c_void_p(); cab = pack('<IiiHHIIiiII', 40, w, -a, 1, 32, 0, 0, 0, 0, 0, 0)
    bmp = g.CreateDIBSection(dc, cab, 0, C.byref(bits), None, 0); g.SelectObject(m, bmp); u.PrintWindow(h, m, 3); dados = C.string_at(bits, w * a * 4)
    (F / 'fotos' / f'bandeja-{nome}.bmp').write_bytes(pack('<2sIHHI', b'BM', 54 + len(dados), 0, 0, 54) + cab + dados)
    g.DeleteObject(bmp); g.DeleteDC(m); u.ReleaseDC(h, dc); return len({dados[i:i + 4] for i in range(0, len(dados), 4004)})
def gasto(h):
    t = [W.FILETIME() for _ in range(4)]; k.GetProcessTimes(h, *map(C.byref, t)); return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) / 1e7 for x in t[2:])

# ---- a barra de tarefas de mentira ----
pedidos = []
def texto(b, onde, letras): return b[onde:onde + 2 * letras].decode('utf-16le').split('\0')[0]
@PROC
def barra(h, m, w, l):
    if m == 0x4A:
        qual, quanto, onde = (C.c_size_t.from_address(l).value, W.DWORD.from_address(l + 8).value, C.c_size_t.from_address(l + 16).value)
        if qual != 1: return 0
        b = C.string_at(onde, quanto); o_que, _, dono, _, flags, recado, icone = unpack_from('<7I', b, 4)
        pedidos.append(dict(o_que=o_que, dono=dono, flags=flags, recado=recado, icone=icone, dica=texto(b, 32, 128) if flags & 4 else '', aviso=texto(b, 296, 256) if flags & 16 else '', titulo=texto(b, 812, 64) if flags & 16 else ''))
        return 1
    return u.DefWindowProcW(h, m, w, l)
def por_a_barra():
    pronta = threading.Event()
    def vive():
        assert u.SetThreadDesktop(mesa)
        c = WC(proc=barra, nome='Shell_TrayWnd'); u.RegisterClassW(C.byref(c))
        assert u.CreateWindowExW(0, 'Shell_TrayWnd', '', 0x80000000, 0, 0, 0, 0, None, None, None, None); pronta.set(); m = W.MSG()
        while u.GetMessageW(C.byref(m), None, 0, 0) > 0: u.DispatchMessageW(C.byref(m))
    threading.Thread(target=vive, daemon=True).start(); assert pronta.wait(5)
def feitos(o_que): return [p for p in pedidos if p['o_que'] == o_que]
def avisos(): return [p for p in pedidos if p['aviso']]
NIM_ADD, NIM_DELETE, NIM_VERSAO, CLIQUE, MENU, FECHAR = 0, 2, 4, 0x400, 0x7B, 0x10
def no_icone(evento, x=200, y=300): p = feitos(NIM_ADD)[-1]; u.PostMessageW(p['dono'], p['recado'], y << 16 | x, 1 << 16 | evento)

E = pathlib.Path(tempfile.mkdtemp(prefix='saga-force-ensaio-'))
with socket.socket() as s: s.bind(('127.0.0.1', 0)); P = s.getsockname()[1]
BASE = f'http://127.0.0.1:{P}'; AMB = dict(SAGA_FORCE_ENSAIO=str(E), SAGA_SERVIDOR=BASE)
(E / 'servidor').mkdir(); ldb = E / 'saga/Local Storage/leveldb'; ldb.mkdir(parents=True)
for n in ('000005.ldb', '000008.ldb'): shutil.copy(F / 'crates/nucleo/testes/guardado' / n, ldb)
env = {a: b for a, b in os.environ.items() if a not in ('RESEND_KEY', 'GIPHY_KEY')}
env.update(PORT=str(P), ESCUTA='127.0.0.1', BANCO=str(E / 'servidor/b.db'), DONO='zeca', SEM_NOTAS='1', LIVEKIT_API_KEY='k', LIVEKIT_API_SECRET='segredo-de-teste-com-mais-de-32-letras', LIVEKIT_HOST='http://127.0.0.1:9', LIVEKIT_PUBLIC_URL='ws://127.0.0.1:9')
srv = subprocess.Popen([str(F / 'target/debug/saga-central.exe')], env=env, cwd=E, stdout=open(E / 'srv.log', 'w'), stderr=subprocess.STDOUT, creationflags=0x08000000)
def de_pe():
    try: return urllib.request.urlopen(BASE + '/health', timeout=2).read()
    except OSError: return None
ajustes = E / 'dados/ajustes.json'
def sabe():
    try: return json.loads(ajustes.read_text(encoding='utf8')).get('sabe_da_bandeja')
    except (OSError, ValueError): return None

try:
    assert esperar(de_pe)
    r = urllib.request.Request(BASE + '/cadastrar', json.dumps(dict(apelido='zeca', senha='uma-senha-de-teste', senhaRepetida='uma-senha-de-teste')).encode(), {'content-type': 'application/json'}); urllib.request.urlopen(r).read()
    con = sqlite3.connect(E / 'servidor/b.db')
    con.execute('insert into sessoes (token_hash, usuario_id, criada_em, vista_em) select ?, usuario_id, 1, 1 from sessoes', [hashlib.sha256(TOKEN.encode()).hexdigest()]); con.commit(); con.close()

    def a_do_app(pid): return next((j for j in janelas(titulo=NOME, pid=pid) if u.IsWindowVisible(j)), None)
    print('1. sem barra de tarefas')
    pid, h = abrir(); j = esperar(lambda: a_do_app(pid)); assert ok(j, 'o app abriu')
    u.PostMessageW(j, FECHAR, 0, 0); ok(saiu(h, 15), 'sem ícone, o X fecha de verdade, e ninguém perde o app')

    print('2. a barra nasce depois do app')
    pid, h = abrir(); j = esperar(lambda: a_do_app(pid)); assert j
    assert esperar(ajustes.exists), 'não entrou na conta'
    ouve = esperar(lambda: janelas(classe='SAGA FORCE bandeja', pid=pid))[0]
    por_a_barra(); u.PostMessageW(ouve, u.RegisterWindowMessageW('TaskbarCreated'), 0, 0)
    ok(esperar(lambda: feitos(NIM_VERSAO)), 'o ícone apareceu'); p = feitos(NIM_ADD)[-1]
    ok(p['dica'] == NOME and p['icone'], f'com o desenho e o nome: {p["dica"]}')

    print('3. o X')
    def escondida(): return not u.IsWindowVisible(j)
    u.PostMessageW(j, FECHAR, 0, 0); ok(esperar(escondida, 5) and continua(lambda: escondida() and vivo(h)), 'a janela sumiu e o app continua aberto')
    ok(esperar(avisos, 5), 'e contou onde ele fica'); a = avisos()[-1]; print(f'         "{a["titulo"]}" / "{a["aviso"]}"')
    ok(a['aviso'].endswith('Sair.'), 'com o texto inteiro'); ok(esperar(sabe, 10), 'e anotou que já contou')

    print('4. o clique no ícone')
    def na_frente():
        t = W.DWORD(); linha = u.GetWindowThreadProcessId(j, C.byref(t)); i = GUI(cb=C.sizeof(GUI)); u.GetGUIThreadInfo(linha, C.byref(i))
        return u.IsWindowVisible(j) and not u.IsIconic(j) and i.active == j
    no_icone(CLIQUE); ok(esperar(na_frente, 5) and continua(na_frente), 'a janela voltou, e ativa'); ok(foto(j, '1-voltou') > 5, 'e desenhada')
    u.PostMessageW(j, FECHAR, 0, 0); ok(esperar(escondida, 5) and continua(escondida) and len(avisos()) == 1, 'no segundo X, some sem repetir o aviso')
    _, h2 = abrir(); ok(saiu(h2) and esperar(na_frente, 5), 'abrir pelo atalho traz a mesma janela')
    u.ShowWindowAsync(j, 6); esperar(lambda: u.IsIconic(j)); u.PostMessageW(j, FECHAR, 0, 0); ok(esperar(escondida, 5), 'encolhida, o X também esconde')
    no_icone(CLIQUE); ok(esperar(na_frente, 5), 'e o ícone a traz do tamanho de sempre')

    print('5. o peso')
    esperar(lambda: False, 3); c = gasto(h); time.sleep(5); aberta = (gasto(h) - c) / .05
    u.PostMessageW(j, FECHAR, 0, 0); esperar(escondida, 5); time.sleep(1); c = gasto(h); time.sleep(5); fora = (gasto(h) - c) / .05
    ok(fora <= aberta + 1, f'processador: {aberta:.1f}% de um núcleo com a janela à vista, {fora:.1f}% escondida')

    print('6. o menu')
    def menus(): return [m for m in janelas(classe='#32768', pid=pid) if u.IsWindowVisible(m)]
    dono = feitos(NIM_ADD)[-1]['dono']
    def tecla(t): u.PostMessageW(dono, 0x100, t, 1); time.sleep(.1)
    def abrir_o_menu():
        """Com o botão direito apertado o Windows não dá o teclado ao menu, e quem está jogando neste computador o
        aperta. Solta-o só para a fila do ícone; o mouse de verdade não fica sabendo."""
        eu, dela = k.GetCurrentThreadId(), u.GetWindowThreadProcessId(dono, None); assert u.AttachThreadInput(eu, dela, True)
        e = (C.c_ubyte * 256)(); u.GetKeyboardState(e); e[1] = e[2] = 0; u.SetKeyboardState(e)
        no_icone(MENU); m = esperar(menus, 5); u.AttachThreadInput(eu, dela, False); return m
    m = abrir_o_menu(); ok(m, 'o botão direito abre o menu')
    if m: time.sleep(.3); foto(m[0], '2-menu')
    tecla(0x1B); ok(esperar(lambda: not menus(), 5) and vivo(h), 'Esc o fecha, e nada acontece')
    abrir_o_menu(); tecla(0x28); tecla(0x0D); ok(esperar(na_frente, 5), 'a primeira escolha abre a janela')
    u.PostMessageW(j, FECHAR, 0, 0); esperar(escondida, 5)
    abrir_o_menu(); tecla(0x28); tecla(0x28); tecla(0x0D); ok(saiu(h, 10), 'e Sair fecha o app de vez')
    c = W.DWORD(); k.GetExitCodeProcess(h, C.byref(c)); ok(c.value == 0, f'sem quebrar (código {c.value})'); ok(feitos(NIM_DELETE), 'o ícone foi embora junto')
finally:
    registro = E / 'dados/registro.txt'
    if registro.exists(): print('--- registro ---\n' + registro.read_text(encoding='utf8')[-1500:])
    for h in abertos: vivo(h) and k.TerminateProcess(h, 1)  # só o que este ensaio abriu
    srv.kill(); srv.wait(); adv.CredDeleteW(f'zed:url=SAGA FORCE {BASE}', 1, 0)
    for h in abertos: k.WaitForSingleObject(h, 5000)
    shutil.rmtree(E, ignore_errors=True)
    erros = [d for c, d in feito if not c]; print(f'{len(feito) - len(erros)} de {len(feito)} certos', *('ERRO: ' + e for e in erros), sep='\n')
    if erros or len(feito) < 21: sys.exit(1)
