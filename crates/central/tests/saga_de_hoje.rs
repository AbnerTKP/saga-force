//! O mesmo arquivo de banco passando pelo servidor da Saga em Node e por este, nos dois sentidos.
//!
//! Precisa do Node e da pasta `server` da Saga com as dependências instaladas. Nada é escrito lá:
//!   SAGA_LEGACY=../app-comunicacao/server cargo test -p central -- --ignored

use std::path::{Path, PathBuf};
use std::process::Command;

use central::banco::{self, Banco, Db};
use central::contas::{self, Anotadas, conta_da_sessao};
use central::mensagens::{self, Conteudo};
use central::migracoes::MIGRACOES;
use central::presenca::Atividades;
use central::relogio::agora;
use central::repositorios::Papel;
use central::{arquivos, cargos, conversas, membros, plataforma, salas};
use serde_json::{Value, json};

/// Uma pasta temporária que some no fim.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Self {
        let pasta = std::env::temp_dir().join(format!("central-{nome}-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        Pasta(pasta)
    }

    fn banco(&self, nome: &str) -> String {
        self.0.join(nome).to_str().unwrap().to_owned()
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Roda um trecho de JavaScript de dentro da pasta da Saga. `dado` chega lá como `dado`, e o que o
/// trecho põe em `saida` volta para cá.
fn no_node(dado: Value, trecho: &str) -> Value {
    let saga =
        std::env::var("SAGA_LEGACY").expect("diga em SAGA_LEGACY onde está o server da Saga");
    // O cargo roda o teste na pasta da crate; o caminho se dá a partir da raiz.
    let saga = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(saga);
    let codigo = format!(
        "const dado = JSON.parse(process.env.DADO); let saida = null;\n{trecho}\nconsole.log(JSON.stringify(saida));"
    );
    let rodou = Command::new("node")
        .args(["--no-warnings", "--input-type=module", "-e", &codigo])
        .current_dir(saga)
        .env("DADO", dado.to_string())
        .output()
        .expect("o Node precisa estar instalado");
    let erro = String::from_utf8_lossy(&rodou.stderr);
    assert!(rodou.status.success(), "{erro}");
    serde_json::from_slice(&rodou.stdout).unwrap()
}

/// Tudo o que define o esquema, do jeito que o SQLite o guarda.
fn esquema(db: &Db) -> Vec<String> {
    textos(
        db,
        "SELECT json_array(type, name, tbl_name, sql) FROM sqlite_master ORDER BY type, name",
    )
}

fn textos(db: &Db, sql: &str) -> Vec<String> {
    let mut consulta = db.prepare(sql).unwrap();
    let linhas = consulta.query_map([], |l| l.get(0)).unwrap();
    linhas.map(Result::unwrap).collect()
}

#[test]
#[ignore = "roda o código da Saga; ver o alto do arquivo"]
fn o_banco_novo_e_o_mesmo_que_o_do_node() {
    let pasta = Pasta::nova("esquema");
    let do_node = pasta.banco("node.db");
    no_node(
        json!({ "banco": do_node }),
        "const { abrirBanco, garantirServidor } = await import('./banco.mjs');
         const db = abrirBanco(dado.banco);
         garantirServidor(db, { nome: 'Casa', salas: ['Geral', 'Jogos'] });
         db.close();",
    );
    let daqui = banco::abrir(&pasta.banco("rust.db")).unwrap();
    banco::garantir_servidor(&daqui, "Casa", &["Geral".into(), "Jogos".into()]).unwrap();
    // Aberto sem passar pelas nossas migrações, para comparar o que o Node deixou.
    let do_node = Db::open(&do_node).unwrap();

    assert_eq!(esquema(&daqui), esquema(&do_node));
    for (sql, quantas) in [
        ("SELECT n || '' FROM migracoes ORDER BY n", MIGRACOES.len()),
        ("SELECT json_array(id, nome, criado_por) FROM servidores", 1),
        (
            "SELECT json_array(id, servidor_id, nome, ordem, tipo, papel, privada) FROM salas",
            2,
        ),
        (
            "SELECT json_array(id, servidor_id, nome, cor, nivel, dono, permissoes) FROM cargos",
            2,
        ),
    ] {
        let linhas = textos(&daqui, sql);
        assert_eq!(linhas, textos(&do_node, sql), "{sql}");
        assert_eq!(linhas.len(), quantas, "{sql}");
    }
}

#[test]
#[ignore = "roda o código da Saga; ver o alto do arquivo"]
fn o_banco_povoado_pelo_node_abre_com_tudo_dentro() {
    let pasta = Pasta::nova("povoado");
    let caminho = pasta.banco("saga.db");
    let la = no_node(
        json!({ "banco": caminho }),
        "const b = await import('./banco.mjs'), c = await import('./contas.mjs'), m = await import('./membros.mjs');
         const s = await import('./salas.mjs'), t = await import('./mensagens.mjs'), a = await import('./amigos.mjs');
         const v = await import('./conversas.mjs'), p = await import('./plataforma.mjs'), k = await import('./cargos.mjs');
         const db = b.abrirBanco(dado.banco);
         const casa = b.garantirServidor(db, { nome: 'Casa', salas: ['Geral'] }).id;
         const nova = (apelido) => {
           const senha = 'segredo123';
           const r = c.criarContaEEntrar(db, { apelido, senha, senhaRepetida: senha });
           m.garantirMembro(db, casa, r.usuario, { dono: 'Abner' });
           return r;
         };
         const abner = nova('Abner'), bruno = nova('João'), caio = nova('caio');
         p.garantirDonoDaSaga(db, 'abner');
         const eu = m.buscarMembro(db, casa, abner.usuario.id);
         const papo = s.criarSala(db, casa, eu, { nome: 'papo', tipo: 'texto' });
         const moderador = k.listarCargos(db, casa).find((x) => x.nome === 'Moderador');
         m.definirCargo(db, casa, eu.id, bruno.usuario.id, moderador.id);
         s.editarSala(db, casa, eu, { id: papo.id, privada: true, cargos: [moderador.id] });
         t.enviarMensagem(db, casa, eu, papo.id, 'olá, çedilha e 🎧');
         t.enviarMensagem(db, casa, eu, papo.id, '', null, { noDisco: 'a'.repeat(32) + '.bin', nome: 'coisas.zip', bytes: 12 });
         t.enviarDoBot(db, casa, eu, papo.id, { texto: '♪ Tocando', bot: { tipo: 'texto', texto: '♪ Tocando' } });
         m.banir(db, casa, eu.id, caio.usuario.id);
         a.pedir(db, abner.usuario, { alvo: bruno.usuario.id });
         a.responder(db, bruno.usuario, abner.usuario.id, true);
         const conversa = v.abrir(db, abner.usuario, bruno.usuario.id).id;
         v.enviar(db, abner.usuario, conversa, 'só nós dois');
         const { codigo } = c.emitirCodigoDeRecuperacao(db, bruno.usuario.id, abner.usuario.id);
         const email = c.pedirEmail(db, abner.usuario.id, 'abner@exemplo.com');
         saida = {
           casa, papo: papo.id, conversa, codigo, codigoDoEmail: email.codigo,
           abner: { id: eu.id, token: abner.token }, bruno: bruno.usuario.id, caio: caio.usuario.id,
           mensagens: t.listarMensagens(db, casa, eu, papo.id), membros: m.listarMembros(db, casa).map((x) => x.nome),
         };
         db.close();",
    );
    let numero = |v: &Value| v.as_i64().unwrap();
    let (casa, papo) = (numero(&la["casa"]), numero(&la["papo"]));
    let (abner, bruno) = (numero(&la["abner"]["id"]), numero(&la["bruno"]));

    let banco = Banco::novo(banco::abrir(&caminho).unwrap());
    {
        let db = banco.usar();
        assert_eq!(textos(&db, "PRAGMA integrity_check"), ["ok"]);
        let token = la["abner"]["token"].as_str().unwrap();
        let conta = conta_da_sessao(&db, &Anotadas::default(), token).unwrap();
        assert_eq!(conta.unwrap().id, abner, "a sessão do Node não valeu aqui");
        assert!(plataforma::eh_dono_da_saga(&db, abner).unwrap());

        let eu = membros::buscar(&db, casa, abner).unwrap().unwrap();
        let lidas = mensagens::listar(&db, casa, &eu, papo, None).unwrap();
        assert_eq!(json!(lidas), la["mensagens"]);
        let nomes: Vec<String> = membros::listar(&db, casa)
            .unwrap()
            .into_iter()
            .map(|m| m.nome)
            .collect();
        assert_eq!(json!(nomes), la["membros"]);
        let caio = membros::buscar(&db, casa, numero(&la["caio"])).unwrap();
        assert!(membros::impedimento(caio.as_ref(), agora()).is_some());
        let moderador = cargos::listar(&db, casa).unwrap()[0].id;
        assert_eq!(
            salas::ver(&db, casa, papo).unwrap()["cargos"],
            json!([moderador])
        );
        let minhas = conversas::minhas(&db, &Atividades::default(), bruno, &Default::default());
        assert_eq!(minhas.unwrap()[0]["previa"], "só nós dois");
    }

    // A senha, o código do dono e o do e-mail, todos com o scrypt do Node.
    contas::entrar(&banco, &json!({ "apelido": "joão", "senha": "segredo123" })).unwrap();
    let recuperar = json!({
        "apelido": "joão", "codigo": la["codigo"], "senha": "outra-senha", "senhaRepetida": "outra-senha",
    });
    contas::recuperar_senha(&banco, &recuperar, |_| {}).unwrap();
    let conta = contas::confirmar_email(&banco, abner, la.get("codigoDoEmail")).unwrap();
    assert_eq!(conta.email.as_deref(), Some("abner@exemplo.com"));
}

#[test]
#[ignore = "roda o código da Saga; ver o alto do arquivo"]
fn o_que_se_escreve_aqui_o_node_le() {
    let pasta = Pasta::nova("volta");
    let caminho = pasta.banco("force.db");
    let senha = "çenha com espaço 🎧";
    let pedido = json!({ "apelido": "Ana", "senha": senha, "senhaRepetida": senha });
    let (token, codigo, id, sala) = {
        let banco = Banco::novo(banco::abrir(&caminho).unwrap());
        let sessao = contas::criar_conta_e_entrar(&banco, &pedido, false).unwrap();
        let id = sessao.conta.id;
        let (emitido, _) = contas::emitir_codigo_de_recuperacao(&banco, id, None, agora()).unwrap();
        let db = banco.usar();
        let casa = banco::garantir_servidor(&db, "Casa", &["Geral".into()]).unwrap();
        let eu = membros::garantir(&db, casa, &sessao.conta, None).unwrap();
        let sala = salas::criar(&db, casa, &eu, &json!({ "nome": "papo", "tipo": "texto" }));
        let sala = sala.unwrap().id;
        let conteudo = Conteudo {
            texto: "daqui",
            ..Conteudo::default()
        };
        mensagens::enviar(&db, casa, &eu, sala, &conteudo).unwrap();
        (sessao.token, emitido.codigo, id, sala)
    };
    let png = [
        b"\x89PNG\r\n\x1a\n".as_slice(),
        &[0; 8],
        &16_u32.to_be_bytes(),
        &16_u32.to_be_bytes(),
        &[7; 40],
    ]
    .concat();
    let limite = arquivos::limite_da_imagem(Papel::Foto);
    let nome = arquivos::salvar_imagem(&pasta.0, &png, limite).unwrap();

    let la = no_node(
        json!({
            "banco": caminho, "token": token, "codigo": codigo, "senha": senha, "sala": sala,
            "png": png, "pasta": pasta.0,
        }),
        "const b = await import('./banco.mjs'), c = await import('./contas.mjs'), m = await import('./membros.mjs');
         const t = await import('./mensagens.mjs'), f = await import('./arquivos.mjs');
         const db = b.abrirBanco(dado.banco);
         const daSessao = c.usuarioDaSessao(db, dado.token)?.id;
         const entrou = c.entrar(db, { apelido: 'ana', senha: dado.senha }).usuario.id;
         const eu = m.buscarMembro(db, 1, entrou);
         const texto = t.listarMensagens(db, 1, eu, dado.sala)[0].texto;
         const nova = { senha: 'outra-senha', senhaRepetida: 'outra-senha' };
         const trocou = c.recuperarSenha(db, { apelido: 'Ana', codigo: dado.codigo, ...nova }).usuario.id;
         const arquivo = f.salvarImagem(dado.pasta, Buffer.from(dado.png), 'foto');
         saida = { daSessao, entrou, trocou, texto, arquivo, dono: eu.cargo.dono };
         db.close();",
    );
    assert_eq!(
        la,
        json!({
            "daSessao": id, "entrou": id, "trocou": id, "texto": "daqui", "arquivo": nome, "dono": true,
        })
    );
}
