//! Um `yt-dlp` de mentira, para o teste rodar um programa de verdade sem internet.

use std::{fs, thread::sleep, time::Duration};

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let onde = args.iter().position(|a| a == "--").expect("sempre com --");
    let alvos = &args[onde + 1..];
    let tem = |a: &str| args[..onde].iter().any(|x| x == a);
    let video = |id: &str, titulo: &str| {
        format!(r#"{{"id":"{id}","title":"{titulo}","uploader":"Ação - Topic","duration":61}}"#)
    };
    if tem("-J") {
        let entradas = [video("aaaaaaaaaaa", "Um"), video("bbbbbbbbbbb", "Dois")].join(",");
        println!(r#"{{"title":"Lista","playlist_count":2,"entries":[{entradas}]}}"#);
    } else if tem("-j") {
        for (i, alvo) in alvos.iter().enumerate() {
            println!("{}", video(&format!("busca{i:06}"), alvo));
        }
    } else if alvos[0].contains("quebra") {
        eprintln!("ERROR: quebrou");
        std::process::exit(1);
    } else if !alvos[0].contains("nada") {
        let id = alvos[0].rsplit('=').next().expect("sempre há um");
        let id = if id.len() == 11 { id } else { "ccccccccccc" };
        // "recusa-2-xx" é recusada duas vezes, e na terceira vem.
        let recusas: usize = id
            .strip_prefix("recusa-")
            .map_or(0, |r| r[..1].parse().expect("um número"));
        let ja = fs::read_to_string(format!("{id}.txt")).unwrap_or_default() + "x";
        fs::write(format!("{id}.txt"), &ja).expect("a pasta é do teste");
        println!("{}", video(id, "Coração"));
        sleep(Duration::from_millis(300));
        if ja.len() <= recusas {
            eprintln!("ERROR: unable to download video data: HTTP Error 403: Forbidden");
            std::process::exit(1);
        }
        let vezes = fs::read_to_string("vezes.txt").unwrap_or_default() + "x";
        fs::write("vezes.txt", vezes).expect("a pasta é do teste");
        fs::write(format!("{id}.webm"), "som").expect("a pasta é do teste");
    }
}
