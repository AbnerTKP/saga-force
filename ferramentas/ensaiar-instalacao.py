"""A vida inteira do app num Windows, do jeito que chega a quem usa: a Saga o instala, ele entra na conta
sozinho, tira a antiga, se atualiza, aguenta uma versão com defeito, abre com o Windows e sai do computador.

    ferramentas/ensaiar-instalacao.sh        faz os dois pacotes de ensaio e chama este

Acontece numa área de trabalho à parte, que não aparece na tela de ninguém, com uma Saga de mentira, um
servidor local e um canto do registro que o Windows não olha. O app de ensaio se recusa a falar com a
produção. As fotos ficam em `fotos/ens-*.bmp`."""
import ctypes as C, ctypes.wintypes as W, hashlib, json, os, pathlib, shutil, socket, sqlite3, subprocess, sys, tempfile, time
import urllib.request, urllib.error, winreg
from struct import pack

F = pathlib.Path(__file__).resolve().parent.parent
(F / 'fotos').mkdir(exist_ok=True)
NOME = 'SAGA FORCE'
CHAVE = '25323771-893b-5899-8a59-fe279377e339'
TOKEN = 'token-de-mentira-fedcba9876543210'
u, k, g, adv = C.WinDLL('user32', use_last_error=True), C.WinDLL('kernel32', use_last_error=True), C.WinDLL('gdi32'), C.WinDLL('advapi32')
for f, r, a in [
    (u.CreateDesktopW, W.HANDLE, [W.LPCWSTR, C.c_void_p, C.c_void_p, W.DWORD, W.DWORD, C.c_void_p]),
    (u.CloseDesktop, W.BOOL, [W.HANDLE]), (u.SetThreadDesktop, W.BOOL, [W.HANDLE]),
    (u.PostMessageW, W.BOOL, [W.HWND, W.UINT, W.WPARAM, W.LPARAM]), (u.IsIconic, W.BOOL, [W.HWND]),
    (u.IsWindowVisible, W.BOOL, [W.HWND]), (u.GetWindowTextW, C.c_int, [W.HWND, W.LPWSTR, C.c_int]),
    (u.GetWindowThreadProcessId, W.DWORD, [W.HWND, C.POINTER(W.DWORD)]), (u.GetClientRect, W.BOOL, [W.HWND, C.c_void_p]),
    (u.GetDC, W.HDC, [W.HWND]), (u.ReleaseDC, C.c_int, [W.HWND, W.HDC]), (u.PrintWindow, W.BOOL, [W.HWND, W.HDC, W.UINT]),
    (g.CreateCompatibleDC, W.HDC, [W.HDC]), (g.CreateDIBSection, W.HBITMAP, [W.HDC, C.c_void_p, W.UINT, C.c_void_p, W.HANDLE, W.DWORD]),
    (g.SelectObject, W.HGDIOBJ, [W.HDC, W.HGDIOBJ]), (g.DeleteObject, W.BOOL, [W.HGDIOBJ]), (g.DeleteDC, W.BOOL, [W.HDC]),
    (adv.CredDeleteW, W.BOOL, [W.LPCWSTR, W.DWORD, W.DWORD]),
    (u.GetWindowPlacement, W.BOOL, [W.HWND, C.c_void_p]),
]: f.restype, f.argtypes = r, a

class SI(C.Structure):
    _fields_ = [('cb', W.DWORD), ('r', W.LPWSTR), ('desk', W.LPWSTR), ('title', W.LPWSTR)] + [(n, W.DWORD) for n in 'x y xs ys xc yc fa fl'.split()] + [('sw', W.WORD), ('r2', W.WORD), ('r3', C.c_void_p), ('i', W.HANDLE), ('o', W.HANDLE), ('e', W.HANDLE)]
class PI(C.Structure):
    _fields_ = [('p', W.HANDLE), ('t', W.HANDLE), ('pid', W.DWORD), ('tid', W.DWORD)]

feito, abertos = [], set()
def ok(certo, diz):
    feito.append((bool(certo), diz)); print(('  ok   ' if certo else '  ERRO ') + diz, flush=True)
def esperar(diz, f, prazo=30.):
    fim = time.time() + prazo
    while time.time() < fim:
        r = f()
        if r: return r
        time.sleep(.1)
    print(f'  (não aconteceu em {prazo:.0f} s: {diz})', flush=True)

# ---- a área invisível ----
MESA = f'saga-force-ensaio-{os.getpid()}'
mesa = u.CreateDesktopW(MESA, None, None, 0, 0x10000000, None)
assert mesa, C.get_last_error()
def abrir(programa, *args, **env):
    si, pi = SI(), PI(); si.cb = C.sizeof(SI); si.desk = MESA
    linha = C.create_unicode_buffer(subprocess.list2cmdline([str(programa), *map(str, args)]))
    amb = ''.join(f'{a}={b}\0' for a, b in {**os.environ, **AMB, **env}.items()) + '\0'
    amb = C.create_unicode_buffer(amb, len(amb))
    assert k.CreateProcessW(None, linha, None, None, False, 0x400, amb, str(E), C.byref(si), C.byref(pi)), C.get_last_error()
    k.CloseHandle(W.HANDLE(pi.t)); abertos.add(pi.pid)
    return pi.pid, W.HANDLE(pi.p)
def terminou(h, prazo):
    k.WaitForSingleObject(h, int(prazo * 1000)); c = W.DWORD(); k.GetExitCodeProcess(h, C.byref(c)); return c.value
def janelas():
    achadas = []
    @C.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
    def cada(h, _):
        if u.IsWindowVisible(h):
            t = C.create_unicode_buffer(200); u.GetWindowTextW(h, t, 200); p = W.DWORD(); u.GetWindowThreadProcessId(h, C.byref(p))
            achadas.append((h, t.value, p.value))
        return True
    u.EnumDesktopWindows(W.HANDLE(mesa), cada, 0)
    return achadas
def telinha(): return [h for h, t, _ in janelas() if t == 'Instalando o SAGA FORCE']
def do_app(): return [(h, p) for h, t, p in janelas() if t == NOME]
def caminho(pid):
    h = k.OpenProcess(0x1000, False, pid)
    if not h: return ''
    b = C.create_unicode_buffer(1000); n = W.DWORD(1000); k.QueryFullProcessImageNameW(W.HANDLE(h), 0, b, C.byref(n)); k.CloseHandle(W.HANDLE(h)); return b.value
def foto(h, nome):
    """O que a janela desenhou, pedido ao próprio Windows."""
    r = W.RECT(); u.GetClientRect(h, C.byref(r)); w, a = r.right, r.bottom
    if not w or not a: return
    dc = u.GetDC(h); m = g.CreateCompatibleDC(dc); bits = C.c_void_p()
    cab = pack('<IiiHHIIiiII', 40, w, -a, 1, 32, 0, 0, 0, 0, 0, 0)
    bmp = g.CreateDIBSection(dc, cab, 0, C.byref(bits), None, 0); g.SelectObject(m, bmp)
    u.PrintWindow(h, m, 3)
    dados = C.string_at(bits, w * a * 4)
    alvo = F / 'fotos' / f'{nome}.bmp'
    alvo.write_bytes(pack('<2sIHHI', b'BM', 54 + len(dados), 0, 0, 54) + cab + dados)
    g.DeleteObject(bmp); g.DeleteDC(m); u.ReleaseDC(h, dc)
    return len(set(dados[i:i + 4] for i in range(0, len(dados), 4004)))

# ---- o servidor novo, com a conta de quem usava a Saga ----
E = pathlib.Path(tempfile.mkdtemp(prefix='saga-force-ensaio-'))
REG = rf'Software\SAGA FORCE ensaio\{E.name}'
with socket.socket() as s: s.bind(('127.0.0.1', 0)); P = s.getsockname()[1]
BASE = f'http://127.0.0.1:{P}'
AMB = dict(SAGA_FORCE_ENSAIO=str(E), SAGA_SERVIDOR=BASE)
ATU = E / 'servidor' / 'atualizacoes'; ATU.mkdir(parents=True)
lista = []
def publicar(versao, pacote, nota):
    nome = f'SAGA-FORCE-{versao}.exe'; shutil.copy(pacote, ATU / nome); dados = pacote.read_bytes()
    lista.append(dict(versao=versao, em=int(time.time() * 1000), notas=[nota], arquivos=dict(windows=dict(nome=nome, tamanho=len(dados), sha256=hashlib.sha256(dados).hexdigest()))))
    (ATU / 'versoes.json').write_text(json.dumps(lista, ensure_ascii=False), encoding='utf8')
def pacote(v): return F / 'target' / 'ensaio' / v / f'SAGA-FORCE-{v}.exe'
def pede(rota, corpo=None, tok=None, srv=None):
    h = {'content-type': 'application/json'}
    if tok: h['x-sessao'] = tok
    if srv: h['x-servidor'] = str(srv)
    r = urllib.request.Request(BASE + rota, json.dumps(corpo).encode() if corpo is not None else None, h)
    try: return json.loads(urllib.request.urlopen(r, timeout=10).read() or b'{}')
    except urllib.error.HTTPError as e: raise SystemExit(f'{rota}: {e.code} {e.read().decode()}')
env = {a: b for a, b in os.environ.items() if a not in ('RESEND_KEY', 'GIPHY_KEY')}
env.update(PORT=str(P), ESCUTA='127.0.0.1', BANCO=str(E / 'servidor/b.db'), DONO='zeca', LIVEKIT_API_KEY='k',
           LIVEKIT_API_SECRET='segredo-de-teste-com-mais-de-32-letras', LIVEKIT_HOST='http://127.0.0.1:9', LIVEKIT_PUBLIC_URL='ws://127.0.0.1:9')
publicar('1.0.0', pacote('1.0.0'), 'A Saga agora é a SAGA FORCE')
srv = subprocess.Popen([str(F / 'target/debug/saga-central.exe')], env=env, cwd=E, stdout=open(E / 'srv.log', 'w'), stderr=subprocess.STDOUT)

def reg(sub, nome):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, REG + '\\' + sub) as c: return winreg.QueryValueEx(c, nome)[0]
    except OSError: return None
def anotar(sub, nome, valor):
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, REG + '\\' + sub) as c: winreg.SetValueEx(c, nome, 0, winreg.REG_SZ, valor)
def apagar(chave):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, chave, 0, winreg.KEY_ALL_ACCESS) as c:
            while True:
                try: apagar(chave + '\\' + winreg.EnumKey(c, 0))
                except OSError: break
        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, chave)
    except OSError: pass
def fechar_app():
    for h, _ in do_app(): u.PostMessageW(h, 0x10, 0, 0)
def logado(desde):
    """Se a conta falou com o servidor depois de uma hora."""
    con = sqlite3.connect(E / 'servidor/b.db');
    try: return (con.execute('select max(vista_em) from sessoes').fetchone()[0] or 0) >= desde
    finally: con.close()

try:
    assert esperar('o servidor subir', lambda: srv.poll() is None and not urllib.request.urlopen(BASE + '/health', timeout=2).read() is None) if not time.sleep(1.5) else 0
    ze = pede('/cadastrar', dict(apelido='zeca', senha='uma-senha-de-teste', senhaRepetida='uma-senha-de-teste'))
    con = sqlite3.connect(E / 'servidor/b.db')
    con.execute('insert into sessoes (token_hash, usuario_id, criada_em, vista_em) select ?, usuario_id, 1, 1 from sessoes', [hashlib.sha256(TOKEN.encode()).hexdigest()])
    con.commit(); con.close()

    # ---- a Saga de mentira ----
    ldb = E / 'saga/Local Storage/leveldb'; ldb.mkdir(parents=True)
    for n in ('000005.ldb', '000008.ldb'): shutil.copy(F / 'crates/nucleo/testes/guardado' / n, ldb)
    tira = E / 'Uninstall Saga.exe'
    fonte = E / 't.cs'; fonte.write_text('class T{static void Main(string[] a){System.IO.File.WriteAllText(System.AppDomain.CurrentDomain.BaseDirectory+"tirou.txt",string.Join(" ",a));}}')
    # De janela: o Windows 11 abre o terminal de um programa de console na tela da pessoa, mesmo chamado daqui.
    subprocess.run([r'C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe', '/nologo', '/target:winexe', f'/out:{tira}', str(fonte)], check=True, stdout=subprocess.DEVNULL)
    anotar(rf'Uninstall\{CHAVE}', 'DisplayName', 'Saga 0.83.2')
    anotar(rf'Uninstall\{CHAVE}', 'UninstallString', f'"{tira}" /currentuser')
    anotar('Run', 'Saga', '"Saga.exe" --ao-iniciar')
    # A janelinha que ela deixa na frente ao se atualizar.
    tela = "Add-Type -A PresentationFramework;$w=New-Object Windows.Window;$w.Title='Saga';$w.Topmost=$true;$w.ShowDialog()|Out-Null"
    abrir(r'C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe', '-NoProfile', '-STA', '-Command', tela)
    ok(esperar('a janelinha da Saga', lambda: [1 for _, t, _ in janelas() if t == 'Saga'], 40), 'a janelinha da Saga de mentira está na frente')

    print('1. a Saga baixou a "atualização" e chama o instalador')
    t0 = time.time(); _, h = abrir(pacote('1.0.0'), '--updated', '/S', '--force-run', '--ensaio', E)
    vistas = []; achou = esperar('o app abrir', lambda: vistas.extend(telinha()) or do_app(), 40); ok(not vistas, 'sem telinha nossa: a da Saga já está lá'); ok(achou, f'o SAGA FORCE abriu {time.time() - t0:.1f} s depois')
    janela, pid = achou[0]; abertos.add(pid)
    ok(caminho(pid).endswith(r'programas\SAGA FORCE\SAGA FORCE.exe'), 'quem abriu foi o instalado')
    ok(terminou(h, 35) == 0, 'o instalador terminou bem')
    ok(esperar('a janelinha sumir', lambda: not [1 for _, t, _ in janelas() if t == 'Saga'], 5), 'a janelinha da Saga fechou')
    ok(reg(rf'Uninstall\{NOME}', 'DisplayVersion') == '1.0.0', 'está em Aplicativos instalados')
    ok((E / 'mesa' / f'{NOME}.lnk').exists() and (E / 'menu' / f'{NOME}.lnk').exists(), 'tem os atalhos')
    ok((reg('Run', NOME) or '').endswith('--encolhido'), 'abre com o Windows, encolhido')

    print('2. o login e os ajustes vieram da Saga')
    ajustes = E / 'dados/ajustes.json'
    ok(esperar('os ajustes', ajustes.exists, 20), 'entrou sem pedir senha')
    a = json.loads(ajustes.read_text(encoding='utf8')); ok('0.4' in json.dumps(a), 'o volume que ele tinha escolhido veio junto')
    ok(esperar('tirar a Saga', (E / 'tirou.txt').exists, 20), 'com o servidor novo no ar, a Saga antiga saiu do computador')
    ok((E / 'tirou.txt').read_text() == '/currentuser /S', 'e saiu calada'); ok(reg('Run', 'Saga') is None, 'e não abre mais com o Windows')
    time.sleep(2); ok((foto(janela, 'ens-1') or 0) > 5, 'a janela desenhou')

    print('3. abrir de novo com ele aberto')
    prog = E / 'programas' / NOME / f'{NOME}.exe'
    _, h = abrir(prog); ok(terminou(h, 10) == 0 and len(do_app()) == 1, 'não abre outro')

    print('4. fechar e abrir com uma versão nova no servidor')
    fechar_app(); ok(esperar('fechar', lambda: not caminho(pid), 10), 'fechou')
    publicar('1.0.1', pacote('1.0.1'), 'Conserto de teste')
    t0 = time.time(); _, _ = abrir(prog)
    h1 = esperar('a tela de baixar', do_app, 15)
    if h1: time.sleep(.6); foto(h1[0][0], 'ens-2')
    tel = esperar('a telinha', telinha, 60); time.sleep(.3); ok(tel and (foto(tel[0], 'ens-telinha') or 0) > 5, 'a telinha diz que está atualizando')
    ok(esperar('trocar', lambda: reg(rf'Uninstall\{NOME}', 'DisplayVersion') == '1.0.1', 60), f'trocou sozinho para a 1.0.1 em {time.time() - t0:.1f} s')
    novo = esperar('voltar', lambda: [x for x in do_app() if not h1 or x[1] != h1[0][1]], 40); ok(novo, f'voltou aberto {time.time() - t0:.1f} s depois do clique')
    ok(esperar('a telinha sumir', lambda: not telinha(), 5), 'e a telinha sumiu')
    agora = int(time.time() * 1000) - 3000
    ok(esperar('logar', lambda: logado(agora - 60_000) and not (E / 'nada').exists(), 10), 'a conta falou com o servidor')
    time.sleep(3); foto(novo[0][0], 'ens-3'); pid = novo[0][1]
    ok(len(list((E / 'programas' / NOME).iterdir())) <= 2, 'não sobrou versão velha além da que estava aberta')

    print('5. uma versão que não pega não prende ninguém')
    fechar_app(); esperar('fechar', lambda: not caminho(pid), 10)
    publicar('1.0.9', pacote('1.0.1'), 'Versão que mente o número')
    abrir(prog); h1 = esperar('abrir', do_app, 15)
    outro = esperar('tentar uma vez', lambda: [x for x in do_app() if x[1] != h1[0][1]], 60); ok(outro, 'tentou uma vez')
    time.sleep(8); agora_ = do_app(); ok(agora_ and agora_[0][1] == outro[0][1], 'e na segunda ficou aberta, sem abrir e fechar para sempre')
    foto(outro[0][0], 'ens-4'); pid = outro[0][1]
    fechar_app(); ok(esperar('fechar', lambda: not caminho(pid), 10), 'fecha normal'); time.sleep(2)
    ok(not do_app(), 'e não volta sozinha')

    print('6. ligando o computador')
    lista.pop(); (ATU / 'versoes.json').write_text(json.dumps(lista), encoding='utf8')
    _, _ = abrir(prog, '--encolhido'); h1 = esperar('abrir', do_app, 15)
    ok(h1 and esperar('encolher', lambda: u.IsIconic(h1[0][0]), 5), 'vem encolhido')
    buf = (C.c_uint32 * 11)(); buf[0] = 44; u.GetWindowPlacement(h1[0][0], buf); r = [C.c_int32(x).value for x in buf[7:11]]
    ok(r[2] - r[0] >= 1080 and r[3] - r[1] >= 700, f'e guarda o tamanho de sempre ({r[2] - r[0]}x{r[3] - r[1]})')
    abrir(prog); ok(esperar('abrir a janela', lambda: not u.IsIconic(h1[0][0]), 10), 'clicar no ícone o abre'); pid = h1[0][1]

    if h1:
        print('7. uma versão que sai com o app aberto')
        publicar('1.0.2', pacote('1.0.1'), 'Com o app aberto'); t0 = time.time()
        ok(esperar('baixar', lambda: list((E / 'dados/atualizacao').glob('*1.0.2.exe')), 40), f'baixou sozinho depois de {time.time() - t0:.1f} s')
        time.sleep(2); foto(h1[0][0], 'ens-5'); antes = prog.stat().st_mtime_ns
        fechar_app(); ok(esperar('trocar', lambda: prog.exists() and prog.stat().st_mtime_ns != antes, 30), 'ao fechar, a versão nova entrou'); time.sleep(3)
        ok(not do_app(), 'sem abrir nada'); lista.pop()
    else:
        fechar_app(); esperar('fechar', lambda: not caminho(pid), 10)

    print('8. tirar do computador')
    _, h = abrir(prog, '--desinstalar'); ok(terminou(h, 10) == 0 and not prog.exists(), 'tirou o programa')
    ok(not (E / 'programas' / NOME).exists() and not (E / 'mesa' / f'{NOME}.lnk').exists() and reg('Run', NOME) is None and reg(rf'Uninstall\{NOME}', 'DisplayName') is None, 'e não deixou atalho nem anotação')
    ok(ajustes.exists(), 'os ajustes ficaram')
finally:
    registro = E / 'dados/registro.txt'
    if registro.exists(): print('--- registro ---\n' + registro.read_text(encoding='utf8')[-2500:])
    print('--- servidor ---\n' + (E / 'srv.log').read_text(encoding='utf8', errors='replace')[-600:])
    for h, t, p in janelas():
        if str(E).lower() in caminho(p).lower() or p in abertos: u.PostMessageW(h, 0x10, 0, 0)
    time.sleep(2)
    for h, t, p in janelas():  # só o que este ensaio abriu
        if str(E).lower() in caminho(p).lower() or p in abertos:
            x = k.OpenProcess(1, False, p); x and k.TerminateProcess(W.HANDLE(x), 1)
    srv.kill(); srv.wait(); apagar(REG); adv.CredDeleteW(f'zed:url=SAGA FORCE {BASE}', 1, 0); u.CloseDesktop(W.HANDLE(mesa))
    time.sleep(1); shutil.rmtree(E, ignore_errors=True)
    for f in pathlib.Path(os.environ['TEMP']).glob('saga-force-*.velho'):
        try: f.unlink()
        except OSError: pass
    erros = [d for c, d in feito if not c]; print(f'{len(feito) - len(erros)} de {len(feito)} certos', *('ERRO: ' + e for e in erros), sep='\n')
    if erros or len(feito) < 36: sys.exit(1)
