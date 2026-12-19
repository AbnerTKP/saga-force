// O mesmo roteiro contra o servidor em Node e contra este, cada um no seu banco, com a comparação do
// status, dos cabeçalhos e do corpo inteiro de cada resposta, e do que cada um pediu ao LiveKit.
//
// Os testes da Saga conferem o que alguém lembrou de conferir; este acha o campo que sobrou, faltou
// ou mudou de tipo sem ninguém perceber.
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { encerrar, iniciar, iniciarSaga } from './servidor.mjs';

const pasta = mkdtempSync(join(tmpdir(), 'lado-a-lado-'));
const lados = {};
const processos = [];
const livekits = [];

/** Um LiveKit de mentira por lado, que guarda o que pediram e responde a gente que o roteiro puser. */
async function livekitDeMentira() {
  const mundo = { salas: [], gente: {}, pedidos: [] };
  const servidor = createServer(async (req, res) => {
    let corpo = '';
    for await (const c of req) corpo += c;
    const pedido = corpo ? JSON.parse(corpo) : {};
    const metodo = req.url.split('/').at(-1);
    const passe = JSON.parse(Buffer.from(req.headers.authorization.split('.')[1], 'base64url'));
    if (pedido.nonce) pedido.nonce = `<acaso de ${pedido.nonce.length}>`;
    if (!metodo.startsWith('List')) mundo.pedidos.push({ rota: req.url, pedido, pode: passe.video });
    res.setHeader('content-type', 'application/json');
    if (metodo === 'ListRooms') return res.end(JSON.stringify({ rooms: mundo.salas }));
    if (metodo === 'ListParticipants') return res.end(JSON.stringify({ participants: mundo.gente[pedido.room] ?? [] }));
    res.end('{}');
  });
  await new Promise((r) => servidor.listen(0, '127.0.0.1', r));
  return { mundo, servidor, endereco: `http://127.0.0.1:${servidor.address().port}` };
}

async function portaLivre() {
  const s = createServer();
  await new Promise((r) => s.listen(0, '127.0.0.1', r));
  const { port } = s.address();
  await new Promise((r) => s.close(r));
  return port;
}

async function subir(nome, como) {
  const livekit = await livekitDeMentira();
  livekits.push(livekit.servidor);
  const porta = await portaLivre();
  const processo = como({
    env: {
      ...process.env,
      PORT: String(porta),
      ROOMS: 'Geral,Jogos',
      DONO: 'abner',
      BANCO: join(pasta, nome, 'teste.db'),
      LIVEKIT_API_KEY: 'devkey',
      LIVEKIT_API_SECRET: 'secret-de-teste-bem-longo',
      LIVEKIT_HOST: livekit.endereco,
      LIVEKIT_PUBLIC_URL: 'ws://exemplo:7880',
      SEM_NOTAS: '1',
      PIX_CHAVE: '11.222.333/0001-81',
      PIX_NOME: 'Saga Teste',
      PIX_CIDADE: 'Campinas',
      GIPHY_KEY: '',
      RESEND_KEY: '',
      EMAIL_DE: '',
    },
    stdio: ['ignore', 'ignore', 'pipe'],
  });
  processos.push(processo);
  const lado = { livekit, base: `http://127.0.0.1:${porta}`, erros: '', passos: [] };
  processo.stderr.on('data', (d) => { if (!String(d).includes('Experimental')) lado.erros += d; });
  for (let i = 0; i < 100; i++) {
    try { if ((await fetch(`${lado.base}/health`)).ok) return lado; } catch { /* ainda subindo */ }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`o servidor ${nome} não subiu: ${lado.erros}`);
}

before(async () => {
  const { mkdirSync } = await import('node:fs');
  for (const nome of ['node', 'rust']) mkdirSync(join(pasta, nome));
  [lados.node, lados.rust] = await Promise.all([subir('node', iniciarSaga), subir('rust', iniciar)]);
});

after(async () => {
  await Promise.all(processos.map(encerrar));
  for (const l of livekits) { l.closeAllConnections(); l.close(); }
  rmSync(pasta, { recursive: true, force: true });
});

// --- o que muda de um lado para o outro sem ser diferença -------------------------------------------

/** O que é sorteado ou é a hora vira uma marca, e o resto fica como veio. */
function arrumar(valor, chave = '') {
  if (Array.isArray(valor)) return valor.map((v) => arrumar(v, chave));
  if (valor && typeof valor === 'object') {
    return Object.fromEntries(Object.entries(valor).map(([k, v]) => [k, arrumar(v, k)]));
  }
  if (typeof valor === 'number' && valor > 1_700_000_000_000) return '<hora>';
  if (typeof valor !== 'string') return valor;
  if (valor.split('.').length === 3 && valor.startsWith('eyJ')) {
    const { exp, nbf, iat, jti, ...resto } = JSON.parse(Buffer.from(valor.split('.')[1], 'base64url'));
    const dura = exp - nbf;
    return { crachá: valor.split('.')[0], ...resto, dura };
  }
  if (chave === 'token' && /^[\w-]{20,}$/.test(valor)) return `<sessão de ${valor.length}>`;
  if (chave === 'codigo' && /^ ?[A-Z2-9]{4}-?[A-Z2-9]{4} ?$/i.test(valor)) return `<código de ${valor.length}>`;
  // Cada música e cada playlist da fila, que o servidor batiza.
  if (['uid', 'id', 'playlist'].includes(chave) && /^[0-9a-z]{8}$/.test(valor)) return '<da fila>';
  if (/^[0-9a-f-]{8,36}$/.test(valor) && !/\./.test(valor)) return `<acaso de ${valor.length}>`;
  return valor;
}

const CABECALHOS = [
  'content-type', 'cache-control', 'content-disposition', 'access-control-allow-origin',
  'access-control-allow-headers', 'access-control-allow-methods', 'connection',
];

/** Manda o pedido e anota a resposta para a comparação. Devolve o corpo, para o passo seguinte usar. */
async function pedir(lado, metodo, rota, { corpo, cru, sessao, servidor, cabecalhos = {} } = {}) {
  const r = await fetch(lado.base + rota, {
    method: metodo,
    headers: {
      ...(sessao ? { 'x-sessao': sessao } : {}),
      ...(servidor ? { 'x-servidor': String(servidor) } : {}),
      ...cabecalhos,
    },
    body: cru ?? (corpo === undefined ? undefined : JSON.stringify(corpo)),
  });
  const bytes = Buffer.from(await r.arrayBuffer());
  let resposta;
  try { resposta = JSON.parse(bytes); } catch { resposta = { bytes: bytes.length, hash: createHash('md5').update(bytes).digest('hex').replace(/^/, 'md5:') }; }
  lado.passos.push({
    pedido: `${metodo} ${rota.replace(/=[\w.-]{24,}/g, '=…')} ${cru ? `<${cru.length} bytes>` : JSON.stringify(arrumar(corpo ?? null)) ?? ''}`.slice(0, 200),
    status: r.status,
    // O `keep-alive` que o Node escreve já é o padrão do HTTP/1.1; só o `close` diz alguma coisa.
    cabecalhos: Object.fromEntries(CABECALHOS.map((c) => [c, r.headers.get(c)?.replace(/^keep-alive$/, '') || null])),
    resposta: arrumar(resposta),
  });
  return resposta;
}

const PNG = Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), Buffer.alloc(8), Buffer.from([0, 0, 0, 16, 0, 0, 0, 16]), Buffer.alloc(64, 7)]);
const GIF = Buffer.concat([Buffer.from('GIF89a'), Buffer.alloc(40, 3)]);
const MP3 = Buffer.concat([Buffer.from('ID3'), Buffer.alloc(60, 5)]);
const musica = (n) => ({ id: `video${String(n).padStart(6, '0')}`, titulo: `música ${n}`, autor: 'alguém', duracao: 200 + n, origem: 'youtube' });

/** Passa a mesma lista de valores tortos numa rota. */
async function tortos(lado, rota, opcoes, campo, resto = {}, valores = [undefined, null, '', ' ', 0, -1, 1.5, true, [], {}, 'x'.repeat(3000), 'a\nb', [['7']], '7', 1e21]) {
  for (const v of valores) await pedir(lado, 'POST', rota, { ...opcoes, corpo: { ...resto, [campo]: v } });
}

async function roteiro(lado) {
  const { mundo } = lado.livekit;
  const p = (metodo, rota, opcoes) => pedir(lado, metodo, rota, opcoes);
  const senhas = { senha: 'segredo123', senhaRepetida: 'segredo123' };
  const entra = async (apelido) => p('POST', '/cadastrar', { corpo: { apelido, ...senhas } });

  // A porta: saúde, rota que não existe, preflight, corpo torto, sem sessão.
  await p('GET', '/health');
  await p('GET', '/nada');
  await p('POST', '/health');
  await p('DELETE', '/eu');
  await p('OPTIONS', '/rooms');
  await p('GET', '/');
  for (const rota of ['/entrar', '/cadastrar', '/recuperar', '/esqueci', '/mensagens', '/digitando', '/relatos', '/mensagens/gif']) {
    for (const cru of ['', '{', '[]', 'null', '3', '"x"', '{}']) await p('POST', rota, { cru });
  }
  const protegidas = [
    'GET /eu', 'PATCH /eu', 'GET /servidor', 'PATCH /servidor', 'GET /rooms', 'POST /salas/criar', 'POST /salas/editar',
    'POST /categorias/criar', 'POST /eu/presenca', 'POST /eu/senha', 'GET /saga/contas', 'POST /saga/berserk', 'GET /saga/servidores',
    'GET /saga/servidor', 'GET /mensagens', 'POST /mensagens/apagar', 'PATCH /eu/enquadramento', 'PATCH /servidor/enquadramento',
    'POST /mensagens/arquivo', 'POST /mensagens/imagem', 'GET /amigos', 'POST /amigos/pedir', 'POST /conversas/abrir', 'POST /musica',
    'POST /musica/playlist', 'POST /musica/acabou', 'POST /musica/acao', 'POST /musica/comecou', 'GET /musica', 'POST /eu/movimento',
    'POST /token', 'POST /eu/foto', 'POST /servidor/foto', 'GET /sons', 'POST /sons', 'POST /sons/apagar', 'GET /servidores',
    'POST /servidores/criar', 'POST /servidores/convite', 'POST /servidores/entrar', 'POST /servidores/sair', 'GET /servidores/convites',
    'POST /cargos/criar', 'GET /pix', 'GET /giphy', 'POST /giphy/usar', 'POST /moderar', 'POST /eu/email', 'POST /eu/email/confirmar',
    'POST /eu/email/desistir', 'POST /eu/atividade/icone', 'POST /sair',
  ];
  for (const rota of protegidas) await p(...rota.split(' '));

  // Contas.
  const abner = await entra('Abner');
  const bruno = await entra('bruno');
  const caio = await entra('caio');
  const duda = await entra('duda');
  for (const apelido of ['abner', 'ab', 'com espaço', 'x'.repeat(25), 'é_ü.-9', '!!!', 12345, ['abc'], null]) await entra(apelido);
  await p('POST', '/cadastrar', { corpo: { apelido: 'novo', senha: 'curta', senhaRepetida: 'curta' } });
  await p('POST', '/cadastrar', { corpo: { apelido: 'novo', senha: 'segredo123', senhaRepetida: 'outra' } });
  for (const corpo of [{ apelido: 'ABNER', senha: 'segredo123' }, { apelido: 'abner', senha: 'errada' }, { apelido: 'abner', senha: 12 }, { apelido: ' abner ', senha: 'segredo123' }]) {
    await p('POST', '/entrar', { corpo });
  }
  const A = { sessao: abner.token }, B = { sessao: bruno.token }, C = { sessao: caio.token }, D = { sessao: duda.token };
  await p('GET', '/eu', A);
  await p('GET', '/eu', B);
  await p('GET', '/rooms', B);
  await p('GET', '/servidores', B);
  await p('PATCH', '/eu', { ...B, corpo: { nome: 'x' } });

  // Convites, e a casa com gente.
  const convite = (await p('POST', '/servidores/convite', { ...A, corpo: {} })).convite.codigo;
  await tortos(lado, '/servidores/entrar', B, 'codigo');
  await p('POST', '/servidores/entrar', { ...B, corpo: { codigo: ` ${convite.slice(0, 4).toLowerCase()}-${convite.slice(4)} ` } });
  await p('POST', '/servidores/entrar', { ...B, corpo: { codigo: convite } });
  await p('POST', '/servidores/entrar', { ...C, corpo: { codigo: convite } });
  for (const maxUsos of [1, 0, -3, 2.5, '4', 'x', null, true]) await p('POST', '/servidores/convite', { ...A, corpo: { maxUsos } });
  await p('GET', '/servidores/convites', A);
  await p('GET', '/servidores/convites', B);
  await p('GET', '/eu', B);
  for (const servidor of [1, 2, 'x', '1.0', ' 1 ']) await p('GET', '/eu', { ...B, servidor });

  // O servidor e os nomes.
  await p('GET', '/servidor', A);
  await p('GET', '/servidor', B);
  for (const nome of ['Casa Nova', '', 'x', 'x'.repeat(41), null, 42, 'a  b']) {
    await p('PATCH', '/servidor', { ...A, corpo: { nome } });
    await p('PATCH', '/eu', { ...B, corpo: { nome } });
  }
  await p('PATCH', '/servidor', { ...B, corpo: { nome: 'meu' } });
  await p('PATCH', '/eu', { ...B, corpo: { nome: 'Bruno da Silva' } });

  // Cargos.
  const { cargo } = await p('POST', '/cargos/criar', { ...A, corpo: { nome: 'Xerife', nivel: 60, cor: '#ff0000', permissoes: ['banir', 'voar', 'timeout', 'banir'] } });
  for (const corpo of [
    {}, { nome: 'Xerife', nivel: 30 }, { nome: 'a', nivel: 0 }, { nome: 'b', nivel: 100 }, { nome: 'c', nivel: 1.5 }, { nome: 'd', nivel: '20' },
    { nome: 'e', nivel: 20, cor: 'vermelho' }, { nome: 'f', nivel: 20, cor: '#FFF', permissoes: 'banir' }, { nome: 'x'.repeat(33), nivel: 5 }, { nome: ['g'], nivel: 5 },
  ]) await p('POST', '/cargos/criar', { ...A, corpo });
  await p('POST', '/cargos/criar', { ...B, corpo: { nome: 'meu', nivel: 5 } });
  for (const corpo of [
    { id: cargo.id, nome: 'Delegado' }, { id: cargo.id, nivel: 61 }, { id: cargo.id, cor: null }, { id: cargo.id, permissoes: ['mutar'] }, { id: cargo.id, permissoes: {} },
    { id: cargo.id, nivel: 'x' }, { id: cargo.id, nome: '' }, { id: 9999, nome: 'z' }, { nome: 'z' }, { id: String(cargo.id), nome: 'Guarda' },
  ]) await p('POST', '/cargos/editar', { ...A, corpo });
  await p('POST', '/cargos/apagar', { ...B, corpo: { id: cargo.id } });
  const cargos = (await p('GET', '/servidor', A)).cargos;
  const moderador = cargos.find((c) => c.nome === 'Moderador');

  // Moderação.
  const moderar = (quem, corpo) => p('POST', '/moderar', { ...quem, corpo });
  const id = { a: abner.eu.id, b: bruno.eu.id, c: caio.eu.id, d: duda.eu.id };
  await moderar(B, { acao: 'banir', alvo: id.c });
  await moderar(A, { acao: 'cargo', alvo: id.b, cargo: moderador.id });
  await moderar(A, { acao: 'cargo', alvo: id.b, cargo: 9999 });
  await moderar(A, { acao: 'cargo', alvo: id.a, cargo: moderador.id });
  await moderar(B, { acao: 'cargo', alvo: id.c, cargo: moderador.id });
  for (const minutos of [5, 0, -1, 'x', null, '10', 2.5, 1e9]) await moderar(B, { acao: 'timeout', alvo: id.c, minutos });
  await moderar(B, { acao: 'timeout', alvo: id.c, minutos: 5 });
  await p('GET', '/eu', C);
  await p('POST', '/token', { ...C, corpo: { room: 'Geral' } });
  await moderar(B, { acao: 'tirarTimeout', alvo: id.c });
  await moderar(A, { acao: 'banir', alvo: id.c });
  await p('GET', '/eu', C);
  await p('GET', '/rooms', C);
  await p('POST', '/servidores/entrar', { ...C, corpo: { codigo: convite } });
  await p('GET', '/servidor', A);
  await moderar(A, { acao: 'desbanir', alvo: id.c });
  for (const idExibido of ['007', 'A7', '#9', 'zé', ' 12 ', 'com espaço', '123456789', 'a/b', null, '', 7]) await moderar(A, { acao: 'id', alvo: id.c, idExibido });
  await moderar(B, { acao: 'id', alvo: id.c, idExibido: '1' });
  for (const acao of ['nada', null, 3, 'mover', 'desconectar', 'mutar', 'banir', 'expulsar']) await moderar(A, { acao, alvo: 9999 });
  await moderar(A, { acao: 'mutar', alvo: id.b });
  await moderar(A, { acao: 'banir' });

  // Salas e categorias.
  const sala = async (nome, tipo, quem = A) => (await p('POST', '/salas/criar', { ...quem, corpo: { nome, tipo } })).sala;
  const papo = await sala('papo', 'texto');
  const bunker = await sala('Bunker', 'voz');
  for (const [nome, tipo] of [['papo', 'voz'], ['PAPO', 'texto'], ['', 'voz'], ['x'.repeat(33), 'voz'], ['z', 'video'], ['a\nb', 'voz'], [null, 'voz'], [5, 'texto'], ['z', null]]) await sala(nome, tipo);
  await sala('z', 'voz', B);
  for (const corpo of [{ id: papo.id, nome: 'conversa' }, { id: papo.id, nome: 'Geral' }, { id: 9999, nome: 'z' }, { nome: 'z' }]) await p('POST', '/salas/renomear', { ...A, corpo });
  const categoria = async (nome, quem = A) => (await p('POST', '/categorias/criar', { ...quem, corpo: { nome } })).categoria;
  const um = await categoria('Um'), dois = await categoria('Dois');
  for (const nome of ['um', '', 'a\nb', 'x'.repeat(33), null, 7]) await categoria(nome);
  await categoria('z', B);
  await p('POST', '/categorias/renomear', { ...A, corpo: { id: um.id, nome: 'Três' } });
  await p('POST', '/categorias/renomear', { ...A, corpo: { id: um.id, nome: 'dois' } });
  await p('POST', '/categorias/renomear', { ...A, corpo: { id: 99, nome: 'z' } });
  await p('POST', '/categorias/ordem', { ...A, corpo: { ids: [dois.id, um.id] } });
  await p('POST', '/categorias/ordem', { ...A, corpo: { ids: [dois.id] } });
  await p('POST', '/categorias/ordem', { ...A, corpo: { ids: [dois.id, 99] } });
  const salas = (await p('GET', '/rooms', A)).rooms;
  await p('POST', '/salas/ordem', { ...A, corpo: { salas: salas.map((s, i) => ({ id: s.id, categoriaId: i % 2 ? um.id : null })).reverse() } });
  await p('POST', '/salas/ordem', { ...A, corpo: { ids: salas.map((s) => s.id) } });
  await p('POST', '/salas/ordem', { ...A, corpo: { ids: [salas[0].id] } });
  await p('POST', '/salas/ordem', { ...A, corpo: { salas: salas.map((s) => ({ id: s.id, categoriaId: 999 })) } });
  await p('POST', '/salas/ordem', { ...B, corpo: { ids: salas.map((s) => s.id) } });
  for (const corpo of [
    { id: bunker.id, privada: true, cargos: [moderador.id] }, { id: bunker.id, nome: 'Toca' }, { id: bunker.id, privada: true, cargos: [] },
    { id: bunker.id, privada: true, cargos: [9999] }, { id: bunker.id, privada: false }, { id: 9999, nome: 'z' }, { id: bunker.id, categoriaId: dois.id },
    { id: bunker.id, privada: true, cargos: [moderador.id] }, { id: papo.id, nome: 'papo', privada: 0 }, {},
  ]) await p('POST', '/salas/editar', { ...A, corpo });
  for (const quem of [A, B, C]) await p('GET', '/rooms', quem);

  // Chat.
  const dizer = async (quem, texto, onde = papo.id) => (await p('POST', '/mensagens', { ...quem, corpo: { sala: onde, texto } })).mensagem;
  const primeira = await dizer(B, 'olá, çedilha 🎧\nsegunda linha');
  await dizer(A, 'oi');
  await tortos(lado, '/mensagens', B, 'texto', { sala: papo.id });
  await tortos(lado, '/mensagens', B, 'sala', { texto: 'x' });
  await dizer(C, 'posso?', bunker.id);
  await p('GET', `/mensagens?sala=${papo.id}`, C);
  for (const q of [`depoisDe=${primeira.id}`, 'depoisDe=x', 'depoisDe=-1', 'depoisDe=', 'depoisDe=0', 'apagadasDesde=x', 'apagadasDesde=1', 'apagadasDesde=', `depoisDe=${primeira.id}&apagadasDesde=1`]) {
    await p('GET', `/mensagens?sala=${papo.id}&${q}`, A);
  }
  for (const s of ['', 'x', '99', bunker.id, salas[0].id]) await p('GET', `/mensagens?sala=${s}`, C);
  await p('POST', '/digitando', { ...B, corpo: { sala: papo.id } });
  await p('POST', '/digitando', { ...B, corpo: { sala: bunker.id } });
  await p('POST', '/digitando', { ...B, corpo: {} });
  await p('GET', `/mensagens?sala=${papo.id}`, A);
  await p('GET', `/mensagens?sala=${papo.id}`, B);
  await p('GET', `/rooms?lidas=${papo.id}:${primeira.id},x:1&lidasConversas=`, C);
  await p('POST', '/mensagens/apagar', { ...C, corpo: { id: primeira.id } });
  await p('POST', '/mensagens/apagar', { ...B, corpo: { id: primeira.id } });
  await p('POST', '/mensagens/apagar', { ...B, corpo: { id: primeira.id } });
  await p('POST', '/mensagens/apagar', { ...D, corpo: { id: primeira.id } });
  await p('GET', `/mensagens?sala=${papo.id}&apagadasDesde=1`, A);

  // Arquivos, de toda forma que sobem e descem.
  const anexo = (await p('POST', `/mensagens/arquivo?sala=${papo.id}&nome=${encodeURIComponent('a/b\\c\n ç.pdf')}&texto=${encodeURIComponent('olha + isso')}`, { ...A, cru: Buffer.from('conteúdo') })).mensagem;
  await p('POST', `/mensagens/arquivo?sala=${papo.id}`, { ...A, cru: Buffer.alloc(0) });
  await p('POST', `/mensagens/arquivo?sala=999&nome=x`, { ...A, cru: Buffer.from('x') });
  const imagem = (await p('POST', `/mensagens/imagem?sala=${papo.id}&texto=veja`, { ...A, cru: PNG })).mensagem;
  await p('POST', `/mensagens/imagem?sala=${papo.id}`, { ...A, cru: Buffer.from('<html>') });
  await p('POST', `/mensagens/imagem?sala=${papo.id}`, { ...A, cru: Buffer.alloc(0) });
  for (const nome of [anexo.arquivo.url, imagem.imagem, 'x.png', '../teste.db', '%2e%2e%2fteste.db', `${'a'.repeat(32)}.png`, '']) await p('GET', `/arquivos/${nome}`);
  await p('POST', `/arquivos/${imagem.imagem}`);
  for (const onde of ['/eu/foto', '/eu/banner', '/servidor/foto', '/servidor/banner']) {
    await p('POST', onde, { ...A, cru: PNG });
    await p('POST', onde, { ...A, cru: GIF });
    await p('POST', onde, { ...A, cru: MP3 });
    await p('POST', onde, { ...B, cru: PNG });
  }
  for (const rota of ['/eu/enquadramento', '/servidor/enquadramento']) {
    for (const corpo of [
      { papel: 'foto', valor: { x: 10, y: 20, zoom: 1.5 } }, { papel: 'banner', valor: { x: -5, y: 500, zoom: 99 } }, { papel: 'capa', valor: {} }, { papel: 'foto', valor: null },
      { papel: 'foto', valor: 'x' }, { papel: 'foto', valor: { x: '10', y: null } }, { papel: 'banner', valor: { x: 33.333333, y: 66.6666, zoom: 1.23456 } }, {},
    ]) await p('PATCH', rota, { ...A, corpo });
    await p('PATCH', rota, { ...B, corpo: { papel: 'foto', valor: { x: 1, y: 2, zoom: 1 } } });
  }
  await p('POST', '/eu/foto', { ...A, cru: PNG });
  await p('GET', '/eu', A);
  await p('POST', '/eu/foto', { ...A, cru: Buffer.alloc(0) });
  const icone = (await p('POST', '/eu/atividade/icone', { ...A, cru: PNG })).imagem;
  await p('POST', '/eu/atividade/icone', { ...A, cru: GIF });
  await p('POST', '/eu/atividade/icone', { ...A, cru: Buffer.alloc(3 * 1024 * 1024, 1) }).catch(() => lado.passos.pop());

  // Sons.
  const som = (await p('POST', `/sons?nome=${encodeURIComponent('bora lá')}`, { ...A, cru: MP3 })).som;
  for (const nome of ['', 'x'.repeat(50), 'bora lá', 'BORA LÁ']) await p('POST', `/sons?nome=${encodeURIComponent(nome)}`, { ...A, cru: MP3 });
  await p('POST', '/sons?nome=foto', { ...A, cru: PNG });
  await p('POST', '/sons?nome=meu', { ...C, cru: MP3 });
  await p('GET', '/sons', C);
  await p('GET', `/arquivos/${som?.arquivo}`);
  for (const corpo of [{ id: 99 }, {}, { id: String(som?.id) }]) await p('POST', '/sons/apagar', { ...A, corpo });

  // Presença e atividade.
  for (const corpo of [
    { status: 'ocupado' }, {}, { status: 'dormindo' }, { status: 3 }, { atividade: null }, { atividade: { nome: 'Celeste', desde: 1, steam: 504230, icone: 'a'.repeat(40) } },
    { atividade: { nome: '  Jogo   de\nfora ', imagem: icone } }, { atividade: { nome: '', imagem: icone } }, { atividade: { nome: 'x', steam: 'y' } }, { atividade: 'Celeste' }, { atividade: { nome: 'x'.repeat(200), imagem: '../x.png' } },
    { status: 'ausente', atividade: { nome: 'Celeste', steam: 504230, icone: 'b'.repeat(40) } }, { status: 'invisivel' }, { status: 'online' },
  ]) {
    await p('POST', '/eu/presenca', { ...A, corpo });
    await p('GET', '/eu', A);
  }

  // Amigos e conversas.
  await tortos(lado, '/amigos/pedir', A, 'apelido');
  await tortos(lado, '/amigos/pedir', A, 'alvo', {}, [null, 0, 'x', 9999, id.a, String(id.a), {}]);
  await p('POST', '/conversas/abrir', { ...A, corpo: { alvo: id.b } });
  await p('POST', '/amigos/pedir', { ...A, corpo: { apelido: 'BRUNO' } });
  await p('POST', '/amigos/pedir', { ...A, corpo: { alvo: id.d } });
  for (const quem of [A, B, D]) await p('GET', '/amigos', quem);
  await p('GET', '/rooms', B);
  await p('POST', '/amigos/responder', { ...A, corpo: { alvo: id.b, aceitar: true } });
  await p('POST', '/amigos/responder', { ...B, corpo: { alvo: id.a, aceitar: true } });
  await p('POST', '/amigos/responder', { ...D, corpo: { alvo: id.a, aceitar: false } });
  await p('POST', '/amigos/responder', { ...D, corpo: { alvo: 9999, aceitar: true } });
  const { conversa } = await p('POST', '/conversas/abrir', { ...A, corpo: { alvo: id.b } });
  await p('POST', '/conversas/abrir', { ...B, corpo: { alvo: id.a } });
  await p('POST', '/conversas/abrir', { ...A, corpo: { alvo: 'x' } });
  const privada = (await p('POST', '/mensagens', { ...A, corpo: { conversa: conversa.id, texto: 'só nós' } })).mensagem;
  for (const c of ['x', 99, null, 0, {}]) await p('POST', '/mensagens', { ...C, corpo: { conversa: c, texto: 'oi' } });
  await p('POST', `/mensagens/imagem?conversa=${conversa.id}`, { ...B, cru: PNG });
  await p('POST', `/mensagens/arquivo?conversa=${conversa.id}&nome=x.zip`, { ...C, cru: Buffer.from('x') });
  await p('POST', '/digitando', { ...B, corpo: { conversa: conversa.id } });
  await p('POST', '/digitando', { ...C, corpo: { conversa: conversa.id } });
  for (const quem of [A, B, C]) await p('GET', `/mensagens?conversa=${conversa.id}&apagadasDesde=1`, quem);
  await p('GET', `/rooms?lidasConversas=${conversa.id}:${privada.id}`, B);
  await p('GET', '/rooms', D);
  await p('POST', '/mensagens/apagar', { ...B, corpo: { id: privada.id } });
  await p('POST', '/mensagens/apagar', { ...A, corpo: { id: privada.id } });
  await p('GET', `/mensagens?conversa=${conversa.id}&apagadasDesde=1`, B);
  await p('POST', '/amigos/desfazer', { ...B, corpo: { alvo: id.a } });
  await p('POST', '/amigos/desfazer', { ...B, corpo: { alvo: id.a } });
  await p('POST', '/mensagens', { ...A, corpo: { conversa: conversa.id, texto: 'e aí' } });
  await p('GET', '/rooms', A);

  // A call, com gente dentro.
  const geral = salas.find((s) => s.name === 'Geral').id, jogos = salas.find((s) => s.name === 'Jogos').id;
  const faixa = (sid, source, muted = false) => ({ sid, source, muted, type: source === 'CAMERA' ? 'VIDEO' : 'AUDIO' });
  const naGeral = () => [
    { identity: `u${id.a}`, name: 'Abner', state: 'ACTIVE', tracks: [faixa('T1', 'MICROPHONE'), faixa('T2', 'CAMERA')], attributes: { tocaMusica: '1' } },
    { identity: `u${id.b}`, name: 'bruno', state: 'ACTIVE', tracks: [faixa('T3', 'MICROPHONE', true), faixa('T4', 'SCREEN_SHARE')], attributes: { surdo: '1', assistindo: `u${id.a}` } },
    { identity: 'u9999', name: 'de fora', tracks: [] },
    { identity: 'intruso', tracks: [faixa('T5', 'MICROPHONE')] },
  ];
  mundo.salas = [{ name: `sala-${geral}`, numParticipants: 0 }, { name: 'outra-coisa', numParticipants: 4 }, { name: `sala-${bunker.id}`, numParticipants: 2 }];
  mundo.gente = { [`sala-${geral}`]: naGeral(), [`sala-${bunker.id}`]: [] };
  await new Promise((r) => setTimeout(r, 1100));
  for (const quem of [A, C]) await p('GET', '/rooms', quem);
  for (const corpo of [{ sala: geral }, { sala: String(geral) }, { room: 'Geral' }, { sala: papo.id }, { sala: bunker.id }, { room: 'nada' }, {}, { sala: 0, room: 'Geral' }]) await p('POST', '/token', { ...C, corpo });
  await p('POST', '/token', { ...A, corpo: { sala: bunker.id }, cabecalhos: { 'x-forwarded-proto': 'https' } });
  await moderar(B, { acao: 'mutar', alvo: id.a });
  await moderar(A, { acao: 'mutar', alvo: id.b });
  await moderar(A, { acao: 'mover', alvo: id.b, sala: geral });
  await moderar(A, { acao: 'mover', alvo: id.b, sala: papo.id });
  await moderar(A, { acao: 'mover', alvo: id.b, sala: jogos });
  await p('POST', '/eu/movimento', B);
  await p('POST', '/eu/movimento', B);
  await moderar(A, { acao: 'mover', alvo: id.c, sala: jogos });
  await moderar(A, { acao: 'desconectar', alvo: id.b });

  // O bot de música.
  const bot = (quem, corpo) => p('POST', '/musica', { ...quem, corpo: { sala: papo.id, ...corpo } });
  await bot(C, { comando: 'tocar', musica: musica(1) });
  await moderar(A, { acao: 'cargo', alvo: id.c, cargo: moderador.id });
  await bot(C, { comando: 'fila' });
  await bot(A, { comando: 'fila' });
  for (const m of [null, {}, { ...musica(1), id: 'curto' }, { ...musica(1), duracao: 0 }, { ...musica(1), duracao: 1e9 }, { ...musica(1), titulo: '' }, { ...musica(1), duracao: '200' }]) await bot(A, { comando: 'tocar', musica: m });
  const tocou = await bot(A, { comando: 'tocar', musica: musica(1) });
  await bot(A, { comando: 'tocar', musica: { ...musica(2), titulo: ' com\nquebra ', origem: 'nada', autor: 5 } });
  await bot(A, { comando: 'fila' });
  await bot(A, { comando: 'dançar' });
  await bot(A, { comando: 'fila', sala: geral });
  await bot(A, { comando: 'fila', sala: 999 });
  const uid = tocou.musica?.tocando.uid;
  for (const posicao of [0, 3.5, -2, 'x', null, 1e9]) await p('POST', '/musica/comecou', { ...A, corpo: { sala: geral, uid, posicao } });
  await p('POST', '/musica/comecou', { ...C, corpo: { sala: geral, uid, posicao: 0 } });
  await p('POST', '/musica/comecou', { ...A, corpo: { sala: geral, uid: 'outro', posicao: 0 } });
  await p('GET', `/musica?sala=${geral}`, C);
  await p('GET', `/musica?sala=${jogos}`, C);
  await p('GET', '/musica?sala=999', C);
  await p('POST', '/musica/acabou', { ...C, corpo: { sala: geral, uid } });
  await p('POST', '/musica/acabou', { ...A, corpo: { sala: geral, uid, erro: true } });
  await bot(A, { comando: 'pular', uid });
  await bot(A, { comando: 'pular' });
  await bot(A, { comando: 'pular' });
  const lista = { nome: 'Rock\n!', total: 125, quantas: 3, duracao: 900, origem: 'youtube', capa: 'https://exemplo/x.png', musicas: [musica(3), { id: 'ruim' }, musica(4), musica(5)] };
  for (const l of [{}, { ...lista, musicas: [] }, { ...lista, musicas: 'x' }]) await bot(A, { comando: 'tocar', lista: l });
  const p1 = await bot(A, { comando: 'tocar', lista });
  await p('POST', '/musica/playlist', { ...A, corpo: { sala: geral, playlist: p1.playlist, musicas: [musica(6)] } });
  await p('POST', '/musica/playlist', { ...C, corpo: { sala: geral, playlist: p1.playlist, musicas: [musica(7)] } });
  await p('POST', '/musica/playlist', { ...A, corpo: { sala: geral, playlist: 'nada', musicas: 'x' } });
  await bot(A, { comando: 'tocar', lista: { ...lista, nome: '', origem: 'spotify', quantas: 2, total: 2, musicas: [musica(8)] } });
  await bot(A, { comando: 'tocar', musica: musica(9) });
  await bot(A, { comando: 'fila' });
  await bot(A, { comando: 'pular' });
  await bot(A, { comando: 'tirar', playlist: 'nada' });
  await bot(A, { comando: 'tirar', playlist: p1.playlist });
  await bot(A, { comando: 'tirar' });
  await p('POST', '/musica/acao', { ...C, corpo: { sala: geral, acao: 'pular' } });
  await p('POST', '/musica/acao', { ...A, corpo: { sala: geral, acao: 'pular', uid: 'outro' } });
  await p('POST', '/musica/acao', { ...A, corpo: { sala: geral, acao: 'dançar' } });
  await p('POST', '/musica/acao', { ...C, corpo: { sala: geral, acao: 'parar' } });
  await p('POST', '/musica/acao', { ...A, corpo: { sala: geral, acao: 'pular' } });
  await bot(A, { comando: 'parar' });
  await p('GET', `/mensagens?sala=${papo.id}`, A);

  // O dono da Saga.
  for (const quem of [A, B]) {
    await p('GET', '/saga/contas', quem);
    await p('GET', '/saga/servidores', quem);
    for (const s of ['1', '', 'x', '999', '1.5', '-1', '0']) await p('GET', `/saga/servidor?id=${s}`, quem);
  }
  for (const corpo of [{ alvo: id.b, berserk: false }, { alvo: id.b, berserk: 1 }, { alvo: 999, berserk: true }, {}]) await p('POST', '/saga/berserk', { ...A, corpo });
  await p('POST', '/saga/berserk', { ...A, corpo: { alvo: id.b, berserk: false } });
  await p('POST', '/eu/foto', { ...B, cru: GIF });
  for (const corpo of [{ alvo: id.b }, { alvo: id.b, senha: 'errada' }, { alvo: id.a, senha: 'segredo123' }, { alvo: 99, senha: 'segredo123' }]) await p('POST', '/saga/recuperacao', { ...A, corpo });
  const { codigo } = await p('POST', '/saga/recuperacao', { ...A, corpo: { alvo: id.b, senha: 'segredo123' } });
  await p('GET', '/saga/contas', A);
  const nova = { senha: 'outra-senha', senhaRepetida: 'outra-senha' };
  for (const corpo of [{ apelido: 'bruno', codigo: 'AAAAAAAA', ...nova }, { apelido: 'ninguem', codigo, ...nova }, { apelido: 'bruno', codigo, senha: 'a', senhaRepetida: 'a' }, { apelido: 'bruno', codigo: codigo.toLowerCase(), ...nova }]) {
    await p('POST', '/recuperar', { corpo });
  }
  await p('GET', '/eu', B);
  for (const corpo of [{ senhaAtual: 'errada', ...nova }, { senhaAtual: 'segredo123', senha: 'a' }, { senhaAtual: 'segredo123', ...nova }]) await p('POST', '/eu/senha', { ...C, corpo });

  // O resto: e-mail desligado, GIF sem chave, Pix, relatos.
  for (const rota of ['/esqueci', '/eu/email', '/eu/email/confirmar', '/eu/email/desistir']) await p('POST', rota, { ...A, corpo: { conta: 'abner', email: 'a@b.com', codigo: 'AAAAAAAA' } });
  for (const q of ['', '?q=gato', '?q=gato&limite=3']) await p('GET', `/giphy${q}`, A);
  for (const corpo of [{}, { onde: 'usuario.foto', url: 'http://127.0.0.1/x.gif' }, { onde: 'servidor.banner', url: 'https://exemplo.com/x.gif' }, { onde: 'usuario.capa', url: 'x' }, { onde: 7 }]) await p('POST', '/giphy/usar', { ...A, corpo });
  for (const url of ['https://exemplo.com/x.gif', 'file:///x', '', null, 5]) await p('POST', '/mensagens/gif', { ...A, corpo: { sala: papo.id, url } });
  await p('GET', '/pix', D);
  for (const corpo of [{ tipo: 'erro', texto: 'o som sumiu' }, { tipo: 'ideia', texto: 'x' }, { tipo: 'melhoria', texto: '  ' }, { tipo: 'erro', texto: 'x'.repeat(4001) }, { tipo: 'erro', texto: 'sumiu', contexto: 'x', registro: 5 }]) {
    await p('POST', '/relatos', { corpo });
    await p('POST', '/relatos', { ...A, corpo });
  }

  // Servidor novo, e as saídas.
  for (const nome of ['Toca', '', 'x', 'x'.repeat(41), null, 5]) await p('POST', '/servidores/criar', { ...D, corpo: { nome } });
  await p('GET', '/eu', D);
  await p('GET', '/rooms', D);
  await p('POST', '/servidores/sair', D);
  await p('POST', '/servidores/sair', C);
  await p('POST', '/servidores/sair', C);
  for (const corpo of [{ id: um.id }, { id: um.id }, {}]) await p('POST', '/categorias/apagar', { ...A, corpo });
  for (const corpo of [{ id: papo.id }, { id: papo.id }, {}, { id: bunker.id }, { id: geral }, { id: jogos }]) await p('POST', '/salas/apagar', { ...A, corpo });
  for (const corpo of [{ id: cargo.id }, { id: cargo.id }, { id: moderador.id }, { id: cargos.at(-1).id }]) await p('POST', '/cargos/apagar', { ...A, corpo });
  await p('GET', '/servidor', A);
  await p('GET', '/servidores', A);
  await p('POST', '/sair', A);
  await p('GET', '/eu', A);
}

test('o mesmo roteiro recebe as mesmas respostas do Node e do Rust', { timeout: 300_000 }, async () => {
  await Promise.all([roteiro(lados.node), roteiro(lados.rust)]);
  const { node, rust } = lados;
  assert.equal(rust.passos.length, node.passos.length);
  const diferentes = node.passos.flatMap((esperado, i) => {
    try { assert.deepEqual(rust.passos[i], esperado); return []; } catch { return [{ node: esperado, rust: rust.passos[i] }]; }
  });
  for (const d of diferentes) console.error(JSON.stringify(d));
  assert.equal(diferentes.length, 0, `${diferentes.length} de ${node.passos.length} respostas diferentes`);
  assert.deepEqual(rust.livekit.mundo.pedidos, node.livekit.mundo.pedidos);
  assert.ok(node.livekit.mundo.pedidos.length >= 3, 'o roteiro devia ter mexido na call');
  console.log(`${node.passos.length} respostas iguais`);
});
