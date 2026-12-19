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
