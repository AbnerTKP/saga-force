//! Duas pessoas usando o dia a dia inteiro contra o servidor de verdade: salas, conversa, anexos,
//! amizade, cargos, moderação e sons. Como rodar está no alto de `saga_de_hoje.rs`.

mod saga;

use nucleo::{
    protocolo::{Cargo, Onde, Permissao},
    salas::Leituras,
};
use saga::{LiveKit, Saga};
use servidor::{Acao, Imagem, Quem, Servidor};
use std::sync::{Arc, Mutex};

const SENHA: &str = "uma-senha-de-teste";

/// O menor PNG que existe: um ponto.
const PONTO: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0d, 0x49, 0x44, 0x41, 0x54,
    0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0, 5, 0, 1, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0, 0,
    0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn conta(saga: &Saga, apelido: &str) -> Servidor {
    let mut cliente = Servidor::novo(&saga.base);
    cliente.cadastrar(apelido, SENHA, SENHA, None).unwrap();
    cliente
}

fn salas(s: &Servidor) -> nucleo::protocolo::Salas {
    s.salas(&Leituras::new(), &Leituras::new()).unwrap()
}

#[test]
#[ignore = "sobe o servidor da Saga; ver o alto de saga_de_hoje.rs"]
fn duas_pessoas_usam_o_dia_a_dia() {
    let saga = Saga::subir(&LiveKit {
        url: "ws://127.0.0.1:9".into(),
        chave: "chave-de-teste".into(),
        segredo: "segredo-de-teste-com-mais-de-32-letras".into(),
    });
    let (mut ana, mut beto) = (conta(&saga, "ana"), conta(&saga, "beto"));
    let casa = ana.criar_servidor("Casa").unwrap();
    ana.no_servidor(Some(casa.id));
    let convite = ana.criar_convite(None).unwrap();
    assert_eq!(ana.convites().unwrap()[0].codigo, convite.codigo);
    assert_eq!(
        beto.entrar_com_convite(&convite.codigo).unwrap().id,
        casa.id
    );
    beto.no_servidor(Some(casa.id));

    // Salas e categorias.
    let geral = ana.criar_sala("recados", false).unwrap();
    let jogos = ana.criar_categoria("Jogos").unwrap();
    let ordem: Vec<_> = salas(&ana)
        .rooms
        .iter()
        .map(|s| (s.id, (s.id == geral.id).then_some(jogos.id)))
        .collect();
    ana.ordenar_salas(&ordem).unwrap();
    ana.renomear_sala(geral.id, "mural").unwrap();
    let depois = salas(&ana);
    let sala = depois.rooms.iter().find(|s| s.id == geral.id).unwrap();
    assert_eq!(
        (sala.name.as_str(), sala.categoria_id),
        ("mural", Some(jogos.id))
    );
    assert_eq!(depois.categorias[0].nome, "Jogos");

    // Conversa na sala, com o que um vê do outro.
    let aqui = Onde::Sala(geral.id);
    let oi = ana.falar(aqui, "oi, gente").unwrap();
    beto.estou_digitando(aqui).unwrap();
    let vi = ana.mensagens(aqui, 0, 0).unwrap();
    assert_eq!(vi.mensagens.last().unwrap().texto, "oi, gente");
    assert_eq!(vi.digitando[0].nome, "beto");
    let nova = |s: &Servidor| {
        let salas = salas(s);
        salas
            .rooms
            .iter()
            .find(|s| s.id == geral.id)
            .unwrap()
            .nao_lidas
    };
    assert_eq!(nova(&beto), 1);

    let quanto = Arc::new(Mutex::new(Vec::new()));
    let anota = quanto.clone();
    let foto = beto
        .falar_com_arquivo(aqui, None, "olha & diz: 100%?", PONTO.to_vec(), move |f| {
            anota.lock().unwrap().push(f)
        })
        .unwrap();
    assert_eq!(foto.texto, "olha & diz: 100%?");
    assert_eq!(quanto.lock().unwrap().last(), Some(&1.));
    let url = ana.url_do_arquivo(foto.imagem.as_deref().unwrap());
    assert_eq!(ana.baixar(&url).unwrap(), PONTO);
    let anexo = beto
        .falar_com_arquivo(
            aqui,
            Some("lista de compras.txt"),
            "",
            b"ovos".to_vec(),
            |_| (),
        )
        .unwrap()
        .arquivo
        .unwrap();
    assert_eq!(
        (anexo.nome.as_str(), anexo.bytes),
        ("lista de compras.txt", 4)
    );
    assert_eq!(
        ana.baixar(&ana.url_do_arquivo(&anexo.url)).unwrap(),
        b"ovos"
    );

    let agora = beto.mensagens(aqui, oi.id, 0).unwrap().agora;
    ana.apagar_mensagem(oi.id).unwrap();
    assert!(
        beto.mensagens(aqui, oi.id, agora - 1)
            .unwrap()
            .apagadas
            .contains(&oi.id)
    );

    // Cargos, e o que eles deixam fazer.
    let id_do_beto = beto.eu().unwrap().eu.id;
    let cargo = ana
        .gravar_cargo(&Cargo {
            nome: "Ajudante".into(),
            cor: Some("#33aa77".into()),
            nivel: 30,
            permissoes: vec![Permissao::GerirSalas, Permissao::Convidar],
            ..Default::default()
        })
        .unwrap();
    assert!(beto.criar_sala("não pode", false).is_err());
    ana.moderar(id_do_beto, &Acao::Cargo(cargo.id)).unwrap();
    let dele = beto.eu().unwrap().eu.cargo.unwrap();
    assert_eq!(
        dele.permissoes,
        [Permissao::GerirSalas, Permissao::Convidar]
    );
    let secreta = beto.criar_sala("pode", false).unwrap();
    ana.trancar_sala(secreta.id, true, &[]).unwrap();
    assert!(!salas(&beto).rooms.iter().any(|s| s.id == secreta.id));
    ana.apagar_sala(secreta.id).unwrap();
    ana.apagar_categoria(jogos.id).unwrap();

    // Amizade e conversa privada.
    let (quem, ja) = ana.pedir_amizade(&Quem::Apelido("beto".into())).unwrap();
    assert_eq!((quem.id, ja), (id_do_beto, false));
    let pedidos = beto.amigos().unwrap().recebidos;
    beto.responder_amizade(pedidos[0].id, true).unwrap();
    let conversa = ana.abrir_conversa(id_do_beto).unwrap();
    assert!(conversa.pode_escrever);
    ana.falar(Onde::Conversa(conversa.id), "só nós dois")
        .unwrap();
    let la = &salas(&beto).conversas[0];
    assert_eq!(
        (la.previa.as_deref(), la.nao_lidas),
        (Some("só nós dois"), 1)
    );

    // Eu: nome, foto, enquadramento, presença.
    assert_eq!(ana.mudar_meu_nome("Ana Clara").unwrap().nome, "Ana Clara");
    ana.trocar_imagem(Imagem::MinhaFoto, PONTO.to_vec())
        .unwrap();
    let quadro = nucleo::protocolo::Enquadramento {
        x: 20.,
        y: 30.,
        zoom: 2.,
    };
    ana.enquadrar(Imagem::MinhaFoto, Some(quadro)).unwrap();
    assert_eq!(
        ana.presenca(Some("ocupado"), Some(None)).unwrap(),
        "ocupado"
    );
    let dados = beto.dados_do_servidor().unwrap();
    let eu = dados
        .membros
        .iter()
        .find(|m| m.nome == "Ana Clara")
        .unwrap();
    assert!(eu.foto.is_some());
    assert_eq!(eu.enquadramento.foto, Some(quadro));
    assert_eq!(eu.status.as_deref(), Some("ocupado"));
    assert!(dados.permissoes.contains_key("banir"));

    // Sons, música, movimento e o que está desligado num servidor de teste.
    assert!(ana.sons().unwrap().is_empty());
    assert_eq!(ana.movimento().unwrap(), None);
    assert_eq!(ana.pix().unwrap(), None);
    let voz = salas(&ana).rooms.into_iter().find(|s| s.de_voz()).unwrap();
    assert_eq!(ana.musica(voz.id).unwrap().musica, None);
    assert!(!ana.manda_email());

    // Moderação até o fim.
    ana.moderar(id_do_beto, &Acao::Castigo { minutos: 5 })
        .unwrap();
    assert!(beto.eu().unwrap().impedimento.is_some());
    ana.moderar(id_do_beto, &Acao::TirarCastigo).unwrap();
    ana.moderar(id_do_beto, &Acao::Banir).unwrap();
    assert!(beto.falar(aqui, "ainda estou aqui?").is_err());

    assert!(
        ana.trocar_senha(SENHA, "outra-senha-boa", "outra-senha-boa")
            .unwrap()
            >= 0
    );
    ana.sair().unwrap();
    assert!(ana.eu().unwrap_err().sessao_caiu());
}
