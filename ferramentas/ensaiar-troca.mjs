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
import { inventar } from './inventar.mjs';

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
/** 200 é o servidor do FORCE, e 404 o da Saga. A conexão guardada pode ser a do que acabou de sair: tenta de novo. */
const quemAtende = async () => {
  const perguntar = async () => (await fetch(`${base}/atualizacao?sistema=windows`)).status;
  return perguntar().catch(perguntar);
};
const tentar = async (f) => { try { return await f(); } catch { return null; } };

async function esperar(diz, f) {
  for (let i = 0; i < 300; i++) {
    if (await tentar(f)) return;
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`não aconteceu: ${diz}`);
}

passo('a Saga de hoje no ar');
mkdirSync(join(daSaga, 'dados'), { recursive: true });
writeFileSync(join(daSaga, '.env'), [
  'LIVEKIT_API_KEY=chave', `LIVEKIT_API_SECRET=${'segredo-de-ensaio-'.repeat(3)}`, 'LIVEKIT_HOST=http://127.0.0.1:9',
  'LIVEKIT_PUBLIC_URL=ws://127.0.0.1:9', 'DONO=ana', 'SEM_NOTAS=1', '',
].join('\n'));
naSaga('up', '-d', '--build', 'token');
await esperar('a Saga responder', async () => (await fetch(`${base}/health`)).ok);

passo('gente, mensagens, conversa e arquivo');
const { pedir, gente: { caio }, casa, sala, retrato } = await inventar(base);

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
assert.equal(await quemAtende(), 404, 'quem atende ainda é a Saga');

const binario = join(raiz, 'pacote/servidor/saga-central');
const bom = join(t, 'saga-central');
copyFileSync(binario, bom);
const comDefeito = (texto) => {
  writeFileSync(binario, `#!/bin/sh\n${texto}\n`);
  const r = spawnSync('bash', [join(raiz, 'ferramentas/publicar-servidor.sh')], { cwd: raiz, env: ambiente, encoding: 'utf8' });
  copyFileSync(bom, binario);
  console.log(r.stderr.trim().split('\n').at(-1));
  assert.notEqual(r.status, 0, r.stdout);
};
const NAO_ABRE_O_BANCO = 'exit 1';
const MORRE_AO_SUBIR = '[ "$1" = conferir-banco ] || exit 1';

passo('um servidor quebrado não tira a Saga do ar');
comDefeito(NAO_ABRE_O_BANCO);
assert.equal(await quemAtende(), 404, 'a Saga nem parou');
comDefeito(MORRE_AO_SUBIR);
assert.equal(await quemAtende(), 404, 'a Saga voltou sozinha');
assert.deepEqual(await retrato(), naSagaDeHoje);

passo('a troca');
const fora = await semAtender(() => script('publicar-servidor.sh'));
console.log(`ninguém foi atendido por ${(fora / 1000).toFixed(1)} s`);
assert.equal(await quemAtende(), 200, 'quem atende é o do FORCE');
assert.deepEqual(await retrato(), naSagaDeHoje, 'cada um vê o mesmo de antes, com a mesma sessão');
const { senha } = caio;
await pedir('/entrar', { corpo: { apelido: 'caio', senha } });
await pedir('/mensagens', { corpo: { sala, texto: 'escrita no servidor novo' }, sessao: caio.token, servidor: casa });

passo('a volta');
const depoisDaTroca = await retrato();
script('publicar-servidor.sh', '--voltar');
assert.equal(await quemAtende(), 404, 'quem atende é a Saga');
assert.deepEqual(await retrato(), depoisDaTroca, 'o que se escreveu no servidor novo continua lá');
await pedir('/entrar', { corpo: { apelido: 'caio', senha } });

passo('a troca outra vez, e um servidor quebrado por cima do novo');
script('publicar-servidor.sh');
assert.deepEqual(await retrato(), depoisDaTroca);
// Só conferido, o quebrado já é a última imagem construída, e não pode ser ele a "de antes".
writeFileSync(binario, `#!/bin/sh\n${MORRE_AO_SUBIR}\n`);
script('publicar-servidor.sh', '--conferir');
comDefeito(MORRE_AO_SUBIR);
assert.equal(await quemAtende(), 200, 'o servidor de antes voltou sozinho');
assert.deepEqual(await retrato(), depoisDaTroca);

passo('a primeira versão do app');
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
