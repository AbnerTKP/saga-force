//! Que jogo está aberto neste computador: o que conta como jogo, o que a pessoa decidiu e o que vai
//! para os outros. Quem pergunta ao sistema é o app.

use crate::protocolo::Atividade;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Quantos jogos a lista lembra: é para achar o que esconder, não um histórico.
const VISTOS: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Jogo {
    /// Como ele é lembrado e escondido: `steam:892970`, `exe:cod.exe`.
    pub chave: String,
    pub nome: String,
    pub steam: Option<i64>,
    /// O nome do ícone no Steam, que é o mesmo no endereço público dele.
    pub icone: Option<String>,
    pub origem: Origem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origem {
    Steam,
    Conhecido,
    Seu,
}

impl Origem {
    pub fn diz(self) -> &'static str {
        match self {
            Self::Steam => "pelo Steam",
            Self::Conhecido => "pelo nome do programa",
            Self::Seu => "você apontou",
        }
    }
}

/// O que a pessoa decidiu na página Atividade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AjustesDoJogo {
    pub mostrar: bool,
    pub escondidos: BTreeSet<String>,
    pub meus: Vec<Meu>,
}

impl Default for AjustesDoJogo {
    fn default() -> Self {
        Self {
            mostrar: true,
            escondidos: BTreeSet::new(),
            meus: Vec::new(),
        }
    }
}

/// Um programa que a pessoa apontou como jogo, com o nome que os outros veem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meu {
    pub exe: String,
    pub nome: String,
}

impl AjustesDoJogo {
    pub fn apontar(&mut self, exe: &str, nome: &str) {
        self.meus.retain(|m| m.exe != exe);
        self.meus.push(Meu {
            exe: exe.into(),
            nome: nome.trim().into(),
        });
        self.escondidos.remove(&format!("exe:{exe}"));
    }

    pub fn esconder_ou_mostrar(&mut self, chave: &str) {
        if !self.escondidos.remove(chave) {
            self.escondidos.insert(chave.into());
        }
    }
}

/// Uma janela à vista, com o nome do programa dela em minúsculas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Janela {
    pub id: isize,
    pub exe: String,
    pub titulo: String,
}

struct Conhecido {
    nome: &'static str,
    exe: &'static [&'static str],
    /// Só é o jogo com uma janela assim à vista.
    janela: Option<fn(&str) -> bool>,
}

const fn jogo(nome: &'static str, exe: &'static [&'static str]) -> Conhecido {
    Conhecido {
        nome,
        exe,
        janela: None,
    }
}

/// "Minecraft 1.21.4", "Minecraft* 1.21.4 - Multiplayer".
fn do_minecraft(titulo: &str) -> bool {
    let resto = titulo.strip_prefix("Minecraft");
    resto.is_some_and(|r| r.trim_start_matches('*').starts_with(' '))
}

fn do_roblox(titulo: &str) -> bool {
    titulo == "Roblox"
}

/// Jogos que não passam pelo Steam. Só o programa do jogo, nunca o do lançador: o cliente da Riot
/// aberto o dia inteiro não é partida.
const CONHECIDOS: &[Conhecido] = &[
    jogo("VALORANT", &["valorant-win64-shipping.exe"]),
    jogo(
        "League of Legends",
        &[
            "league of legends.exe",
            "league of legends",
            "leagueoflegends",
        ],
    ),
    jogo("Fortnite", &["fortniteclient-win64-shipping.exe"]),
    // Ele se põe para abrir com o Windows e fica o dia inteiro ao lado do relógio, sem janela.
    Conhecido {
        janela: Some(do_roblox),
        ..jogo("Roblox", &["robloxplayerbeta.exe"])
    },
    jogo("Roblox", &["robloxplayer"]),
    jogo("Minecraft", &["minecraft.windows.exe"]),
    // O `javaw.exe` é o Java de qualquer programa.
    Conhecido {
        janela: Some(do_minecraft),
        ..jogo("Minecraft", &["javaw.exe"])
    },
    jogo("Grand Theft Auto V", &["gta5.exe", "gta5_enhanced.exe"]),
    jogo("Red Dead Redemption 2", &["rdr2.exe"]),
    jogo("Overwatch 2", &["overwatch.exe"]),
    jogo("Call of Duty", &["cod.exe"]),
    jogo("World of Warcraft", &["wow.exe", "world of warcraft"]),
    jogo("Diablo IV", &["diablo iv.exe"]),
    jogo("Hearthstone", &["hearthstone.exe", "hearthstone"]),
    jogo("Rocket League", &["rocketleague.exe"]),
    jogo("Apex Legends", &["r5apex.exe", "r5apex_dx12.exe"]),
    jogo("EA SPORTS FC 25", &["fc25.exe"]),
    jogo("EA SPORTS FC 26", &["fc26.exe"]),
    jogo("The Sims 4", &["ts4_x64.exe", "the sims 4"]),
    jogo(
        "Rainbow Six Siege",
        &["rainbowsix.exe", "rainbowsix_vulkan.exe"],
    ),
    jogo("Genshin Impact", &["genshinimpact.exe"]),
    jogo("Honkai: Star Rail", &["starrail.exe"]),
    jogo("Zenless Zone Zero", &["zenlesszonezero.exe"]),
    jogo("Counter-Strike 2", &["cs2.exe"]),
    jogo("Dota 2", &["dota2.exe"]),
    jogo("PUBG: BATTLEGROUNDS", &["tslgame.exe"]),
    jogo("Marvel Rivals", &["marvel-win64-shipping.exe"]),
    jogo("Dead by Daylight", &["deadbydaylight-win64-shipping.exe"]),
    jogo("Among Us", &["among us.exe"]),
    jogo("Fall Guys", &["fallguys_client_game.exe"]),
    jogo("osu!", &["osu!.exe"]),
    jogo(
        "Path of Exile",
        &[
            "pathofexile.exe",
            "pathofexile_x64.exe",
            "pathofexilesteam.exe",
            "pathofexile_x64steam.exe",
        ],
    ),
    jogo("Destiny 2", &["destiny2.exe"]),
    jogo("Warframe", &["warframe.x64.exe"]),
    jogo("Sea of Thieves", &["sotgame.exe"]),
    jogo("Forza Horizon 5", &["forzahorizon5.exe"]),
    jogo("Palworld", &["palworld-win64-shipping.exe"]),
    jogo("Rust", &["rustclient.exe"]),
    jogo("Terraria", &["terraria.exe"]),
    jogo("Stardew Valley", &["stardew valley.exe"]),
    jogo("ELDEN RING", &["eldenring.exe"]),
    jogo("Cyberpunk 2077", &["cyberpunk2077.exe"]),
    jogo("Valheim", &["valheim.exe", "valheim"]),
    jogo("Euro Truck Simulator 2", &["eurotrucks2.exe"]),
    jogo("Brawlhalla", &["brawlhalla.exe"]),
    jogo("HELLDIVERS 2", &["helldivers2.exe"]),
    jogo("Lethal Company", &["lethal company.exe"]),
];

/// O que o Steam lista como jogo e não é: papel de parede animado, mesa de som, gravador. O resto a
/// pessoa esconde.
const FERRAMENTAS_DO_STEAM: [i64; 10] = [
    431_960, 629_520, 993_090, 228_980, 1_905_180, 250_820, 365_670, 1_070_560, 1_391_110,
    1_628_350,
];

/// Janelas do próprio sistema, que nunca são o jogo de ninguém, e as duas Sagas.
const DO_SISTEMA: [&str; 16] = [
    "saga.exe",
    "saga-force.exe",
    "explorer.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
    "systemsettings.exe",
    "shellexperiencehost.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "lockapp.exe",
    "widgets.exe",
    "steamwebhelper.exe",
    "nvidia overlay.exe",
    "finder",
    "dock",
    "windowserver",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppDoSteam {
    pub id: i64,
    pub nome: Option<String>,
    pub rodando: bool,
}

/// O jogo do Steam que está aberto, fora as ferramentas e o que a pessoa escondeu.
pub fn jogo_do_steam<'a>(
    apps: &'a [AppDoSteam],
    ajustes: &AjustesDoJogo,
) -> Option<&'a AppDoSteam> {
    apps.iter().find(|a| {
        let escondido = ajustes.escondidos.contains(&format!("steam:{}", a.id));
        a.rodando && !FERRAMENTAS_DO_STEAM.contains(&a.id) && !escondido
    })
}

/// O jogo entre os programas abertos: primeiro os que a pessoa apontou, que sabe mais que a lista.
pub fn jogo_dos_programas(
    programas: &BTreeSet<String>,
    janelas: &[Janela],
    ajustes: &AjustesDoJogo,
) -> Option<Jogo> {
    let aberto = |exe: &str| {
        let chave = format!("exe:{exe}");
        (programas.contains(exe) && !ajustes.escondidos.contains(&chave)).then_some(chave)
    };
    let novo = |chave, nome: &str, origem| Jogo {
        chave,
        nome: nome.into(),
        steam: None,
        icone: None,
        origem,
    };
    let mut meus = ajustes.meus.iter();
    let meu = meus.find_map(|m| Some(novo(aberto(&m.exe)?, &m.nome, Origem::Seu)));
    meu.or_else(|| {
        CONHECIDOS.iter().find_map(|j| {
            let exe = j.exe.iter().find(|e| programas.contains(**e))?;
            let a_vista = |serve: fn(&str) -> bool| {
                let mut janelas = janelas.iter();
                janelas.any(|w| w.exe == *exe && serve(&w.titulo))
            };
            if !j.janela.is_none_or(a_vista) {
                return None;
            }
            Some(novo(aberto(exe)?, j.nome, Origem::Conhecido))
        })
    })
}

/// Os programas com janela, para a pessoa apontar o jogo que não se achou. Um por programa.
pub fn para_apontar(janelas: &[Janela]) -> Vec<Janela> {
    let mut vistos = BTreeSet::new();
    let mut lista: Vec<_> = janelas
        .iter()
        .filter(|j| !j.titulo.trim().is_empty() && !DO_SISTEMA.contains(&j.exe.as_str()))
        .filter(|j| vistos.insert(&j.exe))
        .cloned()
        .collect();
    lista.sort_by_key(|j| j.titulo.to_lowercase());
    lista
}

/// O que vai no sinal de vida: só o que os outros veem.
pub fn para_os_outros(
    jogo: &Jogo,
    desde: i64,
    ajustes: &AjustesDoJogo,
    imagem: Option<&String>,
) -> Option<Atividade> {
    let mostra = ajustes.mostrar && !ajustes.escondidos.contains(&jogo.chave);
    mostra.then(|| Atividade {
        nome: jogo.nome.clone(),
        desde,
        steam: jogo.steam,
        icone: jogo.icone.clone(),
        imagem: imagem.filter(|_| jogo.steam.is_none()).cloned(),
    })
}

/// Um jogo que já se viu aberto aqui, para a lista da página Atividade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Visto {
    #[serde(flatten)]
    pub jogo: Jogo,
    pub visto_em: i64,
}

/// O jogo vai para o topo da lista, sem repetir.
pub fn anotar_visto(vistos: &mut Vec<Visto>, jogo: &Jogo, agora: i64) {
    vistos.retain(|v| v.jogo.chave != jogo.chave);
    vistos.insert(
        0,
        Visto {
            jogo: jogo.clone(),
            visto_em: agora,
        },
    );
    vistos.truncate(VISTOS);
}

// ---- os arquivos do Steam ----

/// O formato de texto do Steam: chaves e valores entre aspas, blocos entre chaves.
#[derive(Debug, PartialEq)]
pub enum Vdf {
    Texto(String),
    Bloco(Vec<(String, Vdf)>),
}

impl Vdf {
    pub fn ler(texto: &str) -> Self {
        let mut letras = texto.chars();
        Self::Bloco(bloco(&mut letras))
    }

    /// Sem ligar para maiúsculas: o Steam escreve "apps" num arquivo e "Apps" noutro.
    pub fn dentro(&self, caminho: &[&str]) -> Option<&Self> {
        let Some((primeiro, resto)) = caminho.split_first() else {
            return Some(self);
        };
        let Self::Bloco(itens) = self else {
            return None;
        };
        let mut itens = itens.iter();
        let (_, achado) = itens.find(|(nome, _)| nome.eq_ignore_ascii_case(primeiro))?;
        achado.dentro(resto)
    }

    fn texto(&self, caminho: &[&str]) -> Option<&str> {
        match self.dentro(caminho)? {
            Self::Texto(texto) if !texto.is_empty() => Some(texto),
            _ => None,
        }
    }

    fn itens(&self) -> &[(String, Self)] {
        match self {
            Self::Bloco(itens) => itens,
            Self::Texto(_) => &[],
        }
    }
}

fn bloco(letras: &mut std::str::Chars) -> Vec<(String, Vdf)> {
    let mut itens = Vec::new();
    let mut pendente: Option<String> = None;
    while let Some(letra) = letras.next() {
        match letra {
            '"' => {
                let texto = entre_aspas(letras);
                match pendente.take() {
                    Some(nome) => itens.push((nome, Vdf::Texto(texto))),
                    None => pendente = Some(texto),
                }
            }
            '{' => {
                let filho = Vdf::Bloco(bloco(letras));
                if let Some(nome) = pendente.take() {
                    itens.push((nome, filho));
                }
            }
            '}' => break,
            _ => {}
        }
    }
    itens
}

fn entre_aspas(letras: &mut std::str::Chars) -> String {
    let mut texto = String::new();
    while let Some(letra) = letras.next() {
        match letra {
            '"' => break,
            '\\' => texto.extend(letras.next()),
            _ => texto.push(letra),
        }
    }
    texto
}

/// O nome do jogo no `appmanifest_<id>.acf`.
pub fn nome_no_manifesto(texto: &str) -> Option<String> {
    let vdf = Vdf::ler(texto);
    vdf.texto(&["AppState", "name"]).map(str::to_owned)
}

/// As pastas de biblioteca (`libraryfolders.vdf`): cada uma tem um `steamapps`.
pub fn bibliotecas_do_steam(texto: &str) -> Vec<String> {
    let vdf = Vdf::ler(texto);
    let pastas = vdf.dentro(&["libraryfolders"]).map_or(&[][..], Vdf::itens);
    let caminho = |(_, v): &(String, Vdf)| v.texto(&["path"]).map(str::to_owned);
    pastas.iter().filter_map(caminho).collect()
}

/// O `registry.vdf` do Mac: o mesmo que o registro do Windows, num arquivo.
pub fn apps_do_vdf(texto: &str) -> Vec<AppDoSteam> {
    let vdf = Vdf::ler(texto);
    let onde = ["Registry", "HKCU", "Software", "Valve", "Steam", "apps"];
    let apps = vdf.dentro(&onde).map_or(&[][..], Vdf::itens);
    let app = |(id, v): &(String, Vdf)| {
        Some(AppDoSteam {
            id: id.parse().ok()?,
            nome: v.texto(&["name"]).map(str::to_owned),
            rodando: v.texto(&["running"]) == Some("1"),
        })
    };
    apps.iter().filter_map(app).collect()
}

/// O ícone entre os arquivos de `appcache/librarycache/<id>/`: o único `.jpg` cujo nome são 40
/// letras hexadecimais.
pub fn icone_na_pasta<'a>(arquivos: impl IntoIterator<Item = &'a str>) -> Option<String> {
    arquivos.into_iter().find_map(|a| {
        let nome = a.strip_suffix(".jpg")?;
        let hexa = nome.len() == 40 && nome.bytes().all(|b| b.is_ascii_hexdigit());
        hexa.then(|| nome.to_ascii_lowercase())
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn programas(quais: &[&str]) -> BTreeSet<String> {
        quais.iter().map(|q| (*q).to_owned()).collect()
    }

    fn janela(exe: &str, titulo: &str) -> Janela {
        Janela {
            id: 1,
            exe: exe.into(),
            titulo: titulo.into(),
        }
    }

    fn nome(abertos: &[&str], janelas: &[Janela], ajustes: &AjustesDoJogo) -> Option<String> {
        jogo_dos_programas(&programas(abertos), janelas, ajustes).map(|j| j.nome)
    }

    #[test]
    fn o_programa_do_jogo_conta_e_o_do_lancador_nao() {
        let padrao = AjustesDoJogo::default();
        let acha = |abertos| nome(abertos, &[], &padrao);
        assert_eq!(
            acha(&["explorer.exe", "cs2.exe"]).as_deref(),
            Some("Counter-Strike 2")
        );
        assert_eq!(acha(&["riotclientux.exe", "explorer.exe"]), None);
    }

    #[test]
    fn o_java_e_o_roblox_so_com_a_janela_deles() {
        let padrao = AjustesDoJogo::default();
        let com = |exe: &str, titulo: &str| nome(&[exe], &[janela(exe, titulo)], &padrao);
        assert_eq!(
            com("javaw.exe", "Minecraft* 1.21.4 - Multiplayer").as_deref(),
            Some("Minecraft")
        );
        assert_eq!(com("javaw.exe", "Minecraft"), None);
        assert_eq!(
            com("javaw.exe", "Minecraft Launcher"),
            Some("Minecraft".into())
        );
        assert_eq!(com("javaw.exe", "Declaração do imposto"), None);
        assert_eq!(nome(&["robloxplayerbeta.exe"], &[], &padrao), None);
        // Um vídeo sobre o jogo não é o jogo: a janela tem de ser do programa dele.
        let video = janela("chrome.exe", "Roblox");
        assert_eq!(nome(&["robloxplayerbeta.exe"], &[video], &padrao), None);
        assert_eq!(
            com("robloxplayerbeta.exe", "Roblox").as_deref(),
            Some("Roblox")
        );
    }

    #[test]
    fn o_que_a_pessoa_apontou_vem_antes_e_o_que_escondeu_nao_vem() {
        let mut ajustes = AjustesDoJogo::default();
        ajustes.apontar("jogo-dela.exe", " O jogo dela ");
        let abertos = ["cs2.exe", "jogo-dela.exe"];
        assert_eq!(
            nome(&abertos, &[], &ajustes).as_deref(),
            Some("O jogo dela")
        );
        ajustes.esconder_ou_mostrar("exe:jogo-dela.exe");
        assert_eq!(
            nome(&abertos, &[], &ajustes).as_deref(),
            Some("Counter-Strike 2")
        );
        ajustes.esconder_ou_mostrar("exe:cs2.exe");
        assert_eq!(nome(&abertos, &[], &ajustes), None);
        // Apontar de novo é querer mostrar.
        ajustes.apontar("jogo-dela.exe", "Outro nome");
        assert_eq!(ajustes.meus.len(), 1);
        assert_eq!(nome(&abertos, &[], &ajustes).as_deref(), Some("Outro nome"));
    }

    #[test]
    fn no_steam_vale_o_que_roda_e_nao_e_ferramenta() {
        let app = |id, rodando| AppDoSteam {
            id,
            nome: None,
            rodando,
        };
        let apps = [app(431_960, true), app(10, false), app(892_970, true)];
        let mut ajustes = AjustesDoJogo::default();
        let achado = jogo_do_steam(&apps, &ajustes).map(|a| a.id);
        assert_eq!(achado, Some(892_970));
        ajustes.esconder_ou_mostrar("steam:892970");
        assert_eq!(jogo_do_steam(&apps, &ajustes), None);
    }

    #[test]
    fn para_os_outros_vai_so_o_que_eles_veem() {
        let jogo = Jogo {
            chave: "exe:cod.exe".into(),
            nome: "Call of Duty".into(),
            steam: None,
            icone: None,
            origem: Origem::Conhecido,
        };
        let mut ajustes = AjustesDoJogo::default();
        let imagem = "a.png".to_owned();
        let vai = para_os_outros(&jogo, 5, &ajustes, Some(&imagem)).unwrap();
        assert_eq!((vai.nome.as_str(), vai.desde), ("Call of Duty", 5));
        assert_eq!(vai.imagem.as_deref(), Some("a.png"));
        ajustes.mostrar = false;
        assert_eq!(para_os_outros(&jogo, 5, &ajustes, None), None);
    }

    #[test]
    fn os_vistos_nao_repetem_e_tem_limite() {
        let mut vistos = Vec::new();
        let jogo = |n: usize| Jogo {
            chave: format!("steam:{n}"),
            nome: n.to_string(),
            steam: Some(n as i64),
            icone: None,
            origem: Origem::Steam,
        };
        for n in 0..20 {
            anotar_visto(&mut vistos, &jogo(n), n as i64);
        }
        anotar_visto(&mut vistos, &jogo(15), 99);
        let nomes: Vec<_> = vistos.iter().map(|v| v.jogo.nome.as_str()).collect();
        assert_eq!(nomes.len(), VISTOS);
        assert_eq!(nomes[..3], ["15", "19", "18"]);
        let texto = serde_json::to_string(&vistos).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Visto>>(&texto).unwrap(), vistos);
    }

    #[test]
    fn para_apontar_sai_o_sistema_e_cada_programa_vem_uma_vez() {
        let janelas = [
            janela("explorer.exe", "Documentos"),
            janela("jogo.exe", "Zebra"),
            janela("jogo.exe", "Outra janela dele"),
            janela("bloco.exe", "anotações"),
            janela("sem-titulo.exe", " "),
        ];
        let lista = para_apontar(&janelas);
        let titulos: Vec<_> = lista.iter().map(|j| j.titulo.as_str()).collect();
        assert_eq!(titulos, ["anotações", "Zebra"]);
    }

    #[test]
    fn os_arquivos_do_steam_se_leem() {
        let manifesto = r#""AppState" { "appid" "892970" "name" "Valheim" "UserConfig" { } }"#;
        assert_eq!(nome_no_manifesto(manifesto).as_deref(), Some("Valheim"));
        let pastas = r#""libraryfolders" { "0" { "path" "C:\\Steam" "apps" { "1" "2" } } "1" { "path" "D:\\Jogos \"x\"" } }"#;
        assert_eq!(
            bibliotecas_do_steam(pastas),
            [r"C:\Steam", "D:\\Jogos \"x\""]
        );
        let registro = r#""Registry" { "HKCU" { "Software" { "Valve" { "Steam" { "Apps" {
            "10" { "Running" "0" "name" "Um" } "20" { "running" "1" } } } } } } }"#;
        let apps = apps_do_vdf(registro);
        assert_eq!(apps.len(), 2);
        assert_eq!((apps[1].id, apps[1].rodando), (20, true));
        assert!(apps_do_vdf("lixo { } }").is_empty());
        let icone = "0123456789abcdef0123456789ABCDEF01234567.jpg";
        assert_eq!(
            icone_na_pasta(["header.jpg", icone]).as_deref(),
            Some("0123456789abcdef0123456789abcdef01234567")
        );
        assert_eq!(icone_na_pasta(["library_600x900.jpg"]), None);
    }
}
