//! Comprime o programa para dentro do instalador. `SAGA_FORCE_EXE` diz onde ele está; sem ela, que é
//! como se compila no dia a dia, vai vazio, e o instalador avisa que não tem o que instalar.

use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-env-changed=SAGA_FORCE_EXE");
    println!("cargo:rerun-if-changed=recursos");
    let programa = match env::var_os("SAGA_FORCE_EXE") {
        Some(caminho) => {
            println!("cargo:rerun-if-changed={}", Path::new(&caminho).display());
            fs::read(&caminho).expect("o programa que vai dentro do instalador")
        }
        None => Vec::new(),
    };
    // O nível mais alto que ainda abre sem pedir muita memória a quem instala.
    let apertado = zstd::bulk::compress(&programa, 19).expect("comprimir na memória não falha");
    let saida = env::var_os("OUT_DIR").expect("o cargo diz onde escrever");
    fs::write(Path::new(&saida).join("programa.zst"), apertado)
        .expect("escrever na pasta do cargo");

    #[cfg(windows)]
    {
        let versao = env::var("CARGO_PKG_VERSION").expect("o cargo diz a versão");
        let numeros = versao.replace('.', ",");
        embed_resource::compile(
            "recursos/instalador.rc",
            [
                format!("VERSAO=\"{versao}\""),
                format!("NUMEROS={numeros},0"),
            ],
        )
        .manifest_required()
        .expect("os recursos do instalador");
    }
}
