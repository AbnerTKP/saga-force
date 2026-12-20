//! O caminho inteiro com um `yt-dlp` de mentira: o programa roda de verdade, a internet não entra.

use super::*;

fn buscador(nome: &str) -> (Buscador, PathBuf) {
    let falso = format!("yt_dlp_falso{}", std::env::consts::EXE_SUFFIX);
    let este = std::env::current_exe().unwrap();
    let falso = este
        .ancestors()
        .map(|p| p.join("examples").join(&falso))
        .find(|p| p.is_file())
        .expect("o `cargo test` compila os exemplos");
    let pasta = std::env::temp_dir().join(format!("saga-musica-{nome}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&pasta);
    (Buscador::com_programa(&pasta, falso), pasta)
}

#[test]
fn acha_antes_de_baixar_e_baixa_uma_vez_so() {
    let (b, pasta) = buscador("uma");
    let comeco = Instant::now();
    let Achada::Uma(m) = b.achar("coração").unwrap() else {
        panic!("era uma música só");
    };
    let (achou, id) = (comeco.elapsed(), m.id.clone());
    assert_eq!((m.titulo.as_str(), m.autor.as_str()), ("Coração", "Ação"));
    let pronta = pasta.join("audios").join(format!("{id}.webm"));
    assert!(!pronta.exists(), "achar esperou o download");
    let (um, outro) = (b.clone(), b.clone());
    let (a, c) = (id.clone(), id);
    let um = std::thread::spawn(move || um.preparar(&a));
    let outro = std::thread::spawn(move || outro.preparar(&c));
    assert_eq!(um.join().unwrap().unwrap(), pronta);
    assert_eq!(outro.join().unwrap().unwrap(), pronta);
    assert!(achou < comeco.elapsed());
    assert_eq!(fs::read_to_string(&pronta).unwrap(), "som");
    // A que ninguém achou ainda é baixada por quem a prepara.
    b.preparar("ddddddddddd").unwrap();
    let vezes = fs::read_to_string(pasta.join("audios").join("vezes.txt")).unwrap();
    assert_eq!(vezes, "xx");
    assert!(b.preparar("../fora").is_err());
    let _ = fs::remove_dir_all(pasta);
}

fn link(id: &str) -> String {
    format!("https://youtu.be/{id}")
}

#[test]
fn o_download_recusado_e_refeito_em_vez_de_pular_a_musica() {
    let (b, pasta) = buscador("recusa");
    let vezes = |id: &str| fs::read_to_string(pasta.join(format!("audios/{id}.txt"))).unwrap();
    // Recusada em todas menos na última.
    b.achar(&link("recusa-3-xx")).unwrap();
    assert!(b.preparar("recusa-3-xx").is_ok());
    assert_eq!(vezes("recusa-3-xx"), "xxxx");
    // Recusada sempre: desiste, e quem esperava fica sabendo por quê.
    b.achar(&link("recusa-9-xx")).unwrap();
    let Err(Erro::Outro(erro)) = b.preparar("recusa-9-xx") else {
        panic!("baixou o que foi recusado sempre");
    };
    assert!(erro.contains("403"), "{erro}");
    assert_eq!(vezes("recusa-9-xx"), "x".repeat(1 + REFAZER as usize));
    let _ = fs::remove_dir_all(pasta);
}

#[test]
fn o_app_fechando_encerra_o_download_e_ele_nao_recomeca() {
    let (b, pasta) = buscador("fechou");
    b.achar(&link("recusa-9-yy")).unwrap();
    let outro = b.clone();
    let espera = std::thread::spawn(move || outro.preparar("recusa-9-yy"));
    b.encerrar();
    assert!(espera.join().unwrap().is_err());
    let vezes = fs::read_to_string(pasta.join("audios/recusa-9-yy.txt")).unwrap();
    assert_eq!(vezes, "x");
    assert!(b.achar("outra").is_err(), "começou outro depois de fechar");
    let _ = fs::remove_dir_all(pasta);
}

#[test]
fn o_erro_do_pedido_e_o_do_programa() {
    let (b, pasta) = buscador("erros");
    assert!(matches!(b.achar("nada"), Err(Erro::Diga(_))));
    let Err(erro) = b.achar("quebra") else {
        panic!("quebrou e não disse");
    };
    assert_eq!(erro, Erro::Outro("ERROR: quebrou".into()));
    assert_eq!(
        b.explicar(&erro),
        "Não consegui buscar a música agora (ERROR: quebrou)."
    );
    let _ = fs::remove_dir_all(pasta);
}

#[test]
fn uma_lista_a_partir_do_video() {
    let (b, pasta) = buscador("lista");
    let link = "https://www.youtube.com/watch?v=bbbbbbbbbbb&list=PLabcdefghijk";
    let Achada::Lista(lista, None) = b.achar(link).unwrap() else {
        panic!("era uma lista inteira");
    };
    let titulos: Vec<_> = lista.musicas.iter().map(|m| m.titulo.as_str()).collect();
    assert_eq!(titulos, ["Dois"]);
    // O vídeo que não está na lista toca sozinho.
    let link = "https://www.youtube.com/watch?v=zzzzzzzzzzz&list=PLabcdefghijk";
    assert!(matches!(b.achar(link).unwrap(), Achada::Uma(m) if m.id == "zzzzzzzzzzz"));
    let _ = fs::remove_dir_all(pasta);
}

/// O que se busca por trás chega em levas, e o fim é dito uma vez só.
#[test]
fn o_resto_da_lista_chega_em_levas() {
    let (b, pasta) = buscador("resto");
    let mut resto = b
        .buscar_por_tras(&["a", "b", "c", "d", "e", "f", "g"])
        .unwrap();
    assert_eq!(resto.mais().unwrap().len(), 5);
    assert_eq!(resto.mais().unwrap().len(), 2);
    assert_eq!((resto.achadas, resto.de), (7, 7));
    assert!(resto.mais().is_none());
    let _ = fs::remove_dir_all(pasta);
}

/// Para quando o YouTube mudar: diz se ainda se acha, se baixa e se a recusa se contorna.
///
///     SAGA_YT_DLP=<o yt-dlp> cargo test -p musica -- --ignored --nocapture
#[test]
#[ignore = "fala com o YouTube"]
fn o_youtube_de_verdade() {
    let programa = std::env::var_os("SAGA_YT_DLP").expect("falta SAGA_YT_DLP");
    let pasta = std::env::temp_dir().join(format!("saga-musica-youtube-{}", std::process::id()));
    let b = Buscador::com_programa(&pasta, programa.into());
    for pedido in [
        "https://youtu.be/dQw4w9WgXcQ",
        "https://youtu.be/fJ9rUzIMcZQ",
        "https://youtu.be/kJQP7kiw5Fk",
        "https://youtu.be/hT_nvWreIhg",
        "https://youtu.be/JGwWNGJdvx8",
        "https://youtu.be/uelHwf8o7_U",
        "Toto Africa",
        "Queen Don't Stop Me Now",
    ] {
        let comeco = Instant::now();
        let Ok(Achada::Uma(musica)) = b.achar(pedido) else {
            panic!("não achou {pedido}");
        };
        let achou = comeco.elapsed();
        let arquivo = b.preparar(&musica.id).unwrap();
        let mb = fs::metadata(arquivo).unwrap().len() as f32 / 1e6;
        let baixou = comeco.elapsed();
        println!("{pedido}: achou em {achou:.1?}, pronta em {baixou:.1?}, {mb:.1} MB");
        assert!(mb > 0.5);
    }
    let _ = fs::remove_dir_all(pasta);
}

/// O que acontece na primeira música de um computador: baixar o programa, abri-lo e só então procurar.
#[test]
#[ignore = "baixa o yt-dlp e fala com o YouTube"]
fn a_primeira_musica_de_um_computador() {
    let pasta = std::env::temp_dir().join(format!("saga-musica-primeira-{}", std::process::id()));
    let b = Buscador::em(&pasta);
    let (olha, (acabou, espera)) = (b.clone(), std::sync::mpsc::channel::<()>());
    let quanto = std::thread::spawn(move || {
        let mut visto = Vec::new();
        let pausa = Duration::from_millis(5);
        while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = espera.recv_timeout(pausa) {
            visto.extend(olha.preparando());
            visto.dedup();
        }
        visto
    });
    b.deixar_pronto();
    drop(acabou);
    println!("veio: {:?}", quanto.join().unwrap());
    assert_eq!(b.preparando(), None);
    for pedido in ["Toto Africa", "Queen Don't Stop Me Now"] {
        let comeco = Instant::now();
        let achada = b.achar(pedido).map_err(|e| b.explicar(&e));
        let Achada::Uma(musica) = achada.unwrap() else {
            panic!("veio uma lista");
        };
        let achou = comeco.elapsed();
        b.preparar(&musica.id).unwrap();
        println!(
            "{pedido}: achou em {achou:.1?}, pronta em {:.1?}",
            comeco.elapsed()
        );
    }
    let _ = fs::remove_dir_all(pasta);
}
