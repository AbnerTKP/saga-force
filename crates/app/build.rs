//! Põe dentro do .exe o ícone, que o GPUI procura pelo número 1, e o nome e a versão, que o
//! Windows mostra no Gerenciador de Tarefas.

fn main() {
    println!("cargo:rerun-if-changed=recursos/app.rc");
    println!("cargo:rerun-if-changed=recursos/icone.ico");
    #[cfg(windows)]
    {
        let versao = std::env::var("CARGO_PKG_VERSION").expect("o cargo diz a versão");
        let numeros = versao.replace('.', ",");
        embed_resource::compile(
            "recursos/app.rc",
            [
                format!("VERSAO=\"{versao}\""),
                format!("NUMEROS={numeros},0"),
            ],
        )
        .manifest_optional()
        .expect("o ícone do app não entrou no .exe");
    }
}
