// Gente, mensagens e arquivos inventados num servidor vazio, e o retrato do que cada um vê: o mesmo antes
// e depois da troca.
import assert from 'node:assert/strict';

// Um PNG de um ponto só, inteiro.
const FOTO = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
  'base64',
);

/** A conexão que o Node guarda pode ser a do servidor que acabou de sair: aí pede-se outra vez. */
export const buscar = (...pedido) => fetch(...pedido).catch(() => fetch(...pedido));

export async function inventar(base) {
  async function pedir(rota, { corpo, sessao, servidor, cru, tipo } = {}) {
    const r = await buscar(base + rota, {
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

  const gente = {};
  for (const apelido of ['ana', 'beto', 'caio']) {
    const senha = `senha-de-${apelido}-no-ensaio`;
    const { token } = await pedir('/cadastrar', { corpo: { apelido, senha, senhaRepetida: senha } });
    gente[apelido] = { senha, token };
  }
  const { ana, beto, caio } = gente;
  const casa = (await pedir('/servidores/criar', { corpo: { nome: 'Casa' }, sessao: ana.token })).servidor.id;
  const { codigo } = (await pedir('/servidores/convite', { corpo: {}, sessao: ana.token, servidor: casa })).convite;
  for (const p of [beto, caio]) await pedir('/servidores/entrar', { corpo: { codigo }, sessao: p.token });
  for (const p of [ana, beto, caio]) p.id = (await pedir('/eu', { sessao: p.token, servidor: casa })).eu.id;

  const salas = (await pedir('/rooms', { sessao: ana.token, servidor: casa })).rooms;
  const sala = salas.find((s) => s.tipo === 'texto').id;
  for (let i = 0; i < 150; i++) {
    const p = [ana, beto, caio][i % 3];
    await pedir('/mensagens', { corpo: { sala, texto: `mensagem ${i}, com ç, 😀 e "aspas"` }, sessao: p.token, servidor: casa });
  }
  await pedir('/eu/foto', { cru: FOTO, tipo: 'image/png', sessao: beto.token, servidor: casa });
  await pedir('/amigos/pedir', { corpo: { apelido: 'ana' }, sessao: beto.token });
  await pedir('/amigos/responder', { corpo: { alvo: beto.id, aceitar: true }, sessao: ana.token });
  const conversa = (await pedir('/conversas/abrir', { corpo: { alvo: ana.id }, sessao: beto.token })).conversa.id;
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
    const { foto } = (await pedir('/eu', { sessao: beto.token, servidor: casa })).eu;
    const bytes = Buffer.from(await (await buscar(`${base}/arquivos/${foto}`)).arrayBuffer());
    assert.deepEqual(bytes, FOTO, 'a foto é a mesma');
    const semTempo = (chave, valor) => (/vist[oa]|online|atividade|agora/i.test(chave) ? undefined : valor);
    return JSON.parse(JSON.stringify(visto, semTempo));
  }

  return { pedir, gente, casa, sala, retrato };
}
