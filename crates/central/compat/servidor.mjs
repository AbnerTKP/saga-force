// O que os quatro testes daqui têm de diferente dos da Saga: em vez do `index.mjs`, sobem o binário
// em Rust. O resto deles é cópia, para que um teste que falhe aponte um defeito do porte.
import { spawn } from 'node:child_process';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

function exigir(nome, oQue) {
  const valor = process.env[nome];
  if (!valor) throw new Error(`Defina ${nome} com ${oQue}.`);
  return resolve(valor);
}

const BINARIO = exigir('SAGA_CENTRAL', 'o caminho do binário saga-central');

/** Sobe o servidor com o ambiente do teste. Só em 127.0.0.1: em todos, o firewall do Windows pergunta. */
export const iniciar = ({ env, ...opcoes }) =>
  spawn(BINARIO, [], { env: { ...env, ESCUTA: '127.0.0.1' }, windowsHide: true, ...opcoes });

/** O servidor da Saga em Node, para comparar com ele. Ele escuta em todos os endereços; aqui, só neste. */
export function iniciarSaga(opcoes) {
  const soAqui = `import net from 'node:net';
    const escutar = net.Server.prototype.listen;
    net.Server.prototype.listen = function (porta, pronto) { return escutar.call(this, Number(porta), '127.0.0.1', pronto); };`;
  const argumentos = ['--no-warnings', '--import', `data:text/javascript,${encodeURIComponent(soAqui)}`, 'index.mjs'];
  return spawn(process.execPath, argumentos, { cwd: exigir('SAGA_LEGACY', 'a pasta server da Saga'), windowsHide: true, ...opcoes });
}

/** Encerra e espera: no Windows o banco continua aberto por um instante, e apagar a pasta dava EBUSY. */
export async function encerrar(processo) {
  if (!processo || processo.exitCode !== null) return;
  const saiu = new Promise((r) => processo.once('exit', r));
  processo.kill();
  await saiu;
}

/** Um módulo da Saga, ou um pacote instalado nela: os testes conferem contra as constantes de lá. */
export function daSaga(modulo) {
  const servidor = join(exigir('SAGA_LEGACY', 'a pasta server da Saga'), 'index.mjs');
  return import(pathToFileURL(createRequire(servidor).resolve(modulo)));
}
