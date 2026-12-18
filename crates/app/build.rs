//! Põe o ícone dentro do .exe. O GPUI procura pelo recurso de número 1.

fn main() {
    println!("cargo:rerun-if-changed=recursos/app.rc");
    println!("cargo:rerun-if-changed=recursos/icone.ico");
    #[cfg(windows)]
    embed_resource::compile("recursos/app.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("o ícone do app não entrou no .exe");
}
