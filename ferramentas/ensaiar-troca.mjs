// O dia da troca inteiro, com gente inventada e contêineres de verdade: a Saga no ar com contas e
// mensagens, a troca, a volta e a troca outra vez. Roda no GitHub, que tem Docker:
//
//   node ferramentas/ensaiar-troca.mjs <pasta server da Saga>
//
// Usa os mesmos scripts do dia, com `VPS=aqui`. Nunca se roda na VPS.
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const raiz = resolve(import.meta.dirname, '..');
const base = 'http://127.0.0.1:3001';
const t = mkdtempSync(join(tmpdir(), 'troca-'));
const daSaga = resolve(process.argv[2]);
const ambiente = {
  ...process.env,
  VPS: 'aqui',
  DA_SAGA: daSaga,
  DO_FORCE: join(t, 'saga-force'),
};
assert.ok(!existsSync(join(daSaga, 'dados/cantinho.db')), 'a pasta da Saga já tem banco: isto é só para ensaio');

const passo = (texto) => console.log(`\n### ${texto}`);
const script = (nome, ...args) =>
  execFileSync('bash', [join(raiz, 'ferramentas', nome), ...args], { cwd: raiz, env: ambiente, stdio: 'inherit' });
const naSaga = (...args) =>
  execFileSync('docker', ['compose', '-f', join(daSaga, 'docker-compose.ip.yml'), ...args], { stdio: 'inherit' });
const tentar = async (f) => { try { return await f(); } catch { return null; } };

async function esperar(diz, f) {
  for (let i = 0; i < 300; i++) {
    if (await tentar(f)) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`não aconteceu: ${diz}`);
}

async function pedir(rota, { corpo, sessao, servidor, cru, tipo } = {}) {
  const r = await fetch(base + rota, {
    method: corpo || cru ? 'POST' : 'GET',
    headers: {
      'content-type': tipo ?? 'application/json',
      ...(sessao && { 'x-sessao': sessao }),
      ...(servidor && { 'x-servidor': String(servidor) }),
    },
    body: cru ?? (corpo && JSON.stringify(corpo)),
  });
  const texto = await r.text();
  assert.ok(r.ok, `${rota}: ${r.status} ${texto}`);
  return JSON.parse(texto);
}

// Um PNG de um ponto só, inteiro.
const FOTO = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
  'base64',
);

passo('a Saga de hoje no ar');
mkdirSync(join(daSaga, 'dados'), { recursive: true });
writeFileSync(join(daSaga, '.env'), [
  'LIVEKIT_API_KEY=chave', `LIVEKIT_API_SECRET=${'segredo-de-ensaio-'.repeat(3)}`, 'LIVEKIT_HOST=http://127.0.0.1:9',
  'LIVEKIT_PUBLIC_URL=ws://127.0.0.1:9', 'DONO=ana', 'SEM_NOTAS=1', '',
].join('\n'));
naSaga('up', '-d', '--build', 'token');
await esperar('a Saga responder', async () => (await fetch(`${base}/health`)).ok);

passo('gente, mensagens, conversa e arquivo');
const gente = {};
for (const apelido of ['ana', 'beto', 'caio']) {
  const senha = `senha-de-${apelido}-no-ensaio`;
  gente[apelido] = { senha, ...(await pedir('/cadastrar', { corpo: { apelido, senha, senhaRepetida: senha } })) };
}
const { ana, beto, caio } = gente;
const casa = (await pedir('/servidores/criar', { corpo: { nome: 'Casa' }, sessao: ana.token })).servidor.id;
const { codigo } = (await pedir('/servidores/convite', { corpo: {}, sessao: ana.token, servidor: casa })).convite;
for (const p of [beto, caio]) await pedir('/servidores/entrar', { corpo: { codigo }, sessao: p.token });
const salas = (await pedir('/rooms', { sessao: ana.token, servidor: casa })).rooms;
const sala = salas.find((s) => s.tipo === 'texto').id;
for (let i = 0; i < 150; i++) {
  const p = [ana, beto, caio][i % 3];
  await pedir('/mensagens', { corpo: { sala, texto: `mensagem ${i}, com ç, 😀 e "aspas"` }, sessao: p.token, servidor: casa });
}
await pedir('/eu/foto', { cru: FOTO, tipo: 'image/png', sessao: beto.token });
await pedir('/amigos/pedir', { corpo: { apelido: 'ana' }, sessao: beto.token });
await pedir('/amigos/responder', { corpo: { alvo: beto.usuario.id, aceitar: true }, sessao: ana.token });
const conversa = (await pedir('/conversas/abrir', { corpo: { alvo: ana.usuario.id }, sessao: beto.token })).conversa.id;
await pedir('/mensagens', { corpo: { conversa, texto: 'só entre nós' }, sessao: beto.token });

/** O que cada um vê, sem o que muda sozinho com o tempo. */
async function retrato() {
  const visto = {};
  for (const [nome, p] of Object.entries(gente)) {
    for (const rota of ['/eu', '/servidor', '/servidores', '/amigos', `/mensagens?sala=${sala}&depois=0`, '/sons']) {
      visto[`${nome} ${rota}`] = await pedir(rota, { sessao: p.token, servidor: casa });
    }
  }
  visto.conversa = await pedir(`/mensagens?conversa=${conversa}&depois=0`, { sessao: ana.token });
  const { foto } = (await pedir('/eu', { sessao: beto.token })).usuario;
  const bytes = Buffer.from(await (await fetch(`${base}/arquivos/${foto}`)).arrayBuffer());
  assert.deepEqual(bytes, FOTO, 'a foto é a mesma');
  return JSON.parse(JSON.stringify(visto, (chave, valor) => (/vist[oa]|online|atividade|agora/i.test(chave) ? undefined : valor)));
}

/** Quanto tempo ninguém foi atendido, medido por fora enquanto o script roda. */
async function semAtender(fazer) {
  const script = `let fora=0,ultimo=Date.now();setInterval(async()=>{try{if((await fetch('${base}/health',{signal:AbortSignal.timeout(900)})).ok){const a=Date.now();fora=Math.max(fora,a-ultimo);ultimo=a;}}catch{}},50);process.on('SIGTERM',()=>{console.log(fora);process.exit()})`;
  const { spawn } = await import('node:child_process');
  const vigia = spawn(process.execPath, ['-e', script], { stdio: ['ignore', 'pipe', 'inherit'] });
  let fora = '';
  vigia.stdout.on('data', (d) => { fora += d; });
  await new Promise((r) => setTimeout(r, 500));
  fazer();
  await new Promise((r) => setTimeout(r, 500));
  vigia.kill();
  await new Promise((r) => vigia.on('close', r));
  return Number(fora);
}

const naSagaDeHoje = await retrato();

passo('conferir não muda quem atende');
script('publicar-servidor.sh', '--conferir');
assert.equal((await fetch(`${base}/atualizacao?sistema=windows`)).status, 404, 'quem atende ainda é a Saga');

passo('um servidor quebrado não chega a entrar no ar');
const binario = join(raiz, 'pacote/servidor/saga-central');
const bom = join(t, 'saga-central');
copyFileSync(binario, bom);
copyFileSync('/bin/false', binario);
const quebrado = spawnSync('bash', [join(raiz, 'ferramentas/publicar-servidor.sh')], { cwd: raiz, env: ambiente, encoding: 'utf8' });
copyFileSync(bom, binario);
assert.notEqual(quebrado.status, 0, quebrado.stdout);
assert.ok((await fetch(`${base}/health`)).ok, 'a Saga continua no ar');

passo('a troca');
const fora = await semAtender(() => script('publicar-servidor.sh'));
console.log(`ninguém foi atendido por ${(fora / 1000).toFixed(1)} s`);
assert.equal((await fetch(`${base}/atualizacao?sistema=windows`)).status, 200, 'quem atende é o do FORCE');
assert.deepEqual(await retrato(), naSagaDeHoje, 'cada um vê o mesmo de antes, com a mesma sessão');
const { senha } = caio;
await pedir('/entrar', { corpo: { apelido: 'caio', senha } });
await pedir('/mensagens', { corpo: { sala, texto: 'escrita no servidor novo' }, sessao: caio.token, servidor: casa });

passo('a volta');
const depoisDaTroca = await retrato();
script('publicar-servidor.sh', '--voltar');
assert.equal((await fetch(`${base}/atualizacao?sistema=windows`)).status, 404, 'quem atende é a Saga');
assert.deepEqual(await retrato(), depoisDaTroca, 'o que se escreveu no servidor novo continua lá');
await pedir('/entrar', { corpo: { apelido: 'caio', senha } });

passo('a troca outra vez, e a primeira versão do app');
script('publicar-servidor.sh');
assert.deepEqual(await retrato(), depoisDaTroca);
const pacote = join(raiz, 'pacote/9.9.9');
mkdirSync(pacote, { recursive: true });
const instalador = Buffer.from('um instalador de mentira '.repeat(5000));
for (const fim of ['exe', 'AppImage']) writeFileSync(join(pacote, `SAGA-FORCE-9.9.9.${fim}`), instalador);
script('publicar-app.sh', '9.9.9', 'Uma nota com "aspas", $cifrão e ç', "E outra d'água");
const { versao, arquivo } = await pedir('/atualizacao?sistema=linux');
const baixado = Buffer.from(await (await fetch(`${base}/atualizacao/${arquivo.nome}`)).arrayBuffer());
assert.deepEqual([versao, arquivo.tamanho], ['9.9.9', instalador.length]);
assert.equal(createHash('sha256').update(baixado).digest('hex'), arquivo.sha256);
assert.equal((await pedir('/atualizacao?sistema=mac')).versao, null);

console.log('\nO ensaio da troca passou inteiro.');
