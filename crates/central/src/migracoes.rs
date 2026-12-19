//! A lista de migrações da Saga, letra por letra, inclusive as dos jogos que o FORCE não tem: cada
//! uma é conhecida no banco pela posição, e o SQLite guarda o texto do `CREATE`. Nunca se edita,
//! tira ou põe no meio; só se acrescenta no fim.

pub const MIGRACOES: &[&str] = &[
    // 0
    r#"CREATE TABLE usuarios (
     id            INTEGER PRIMARY KEY,
     apelido       TEXT    NOT NULL,
     apelido_chave TEXT    NOT NULL UNIQUE,   -- minúsculas: impede "Ana" e "ana" coexistirem
     senha_hash    TEXT    NOT NULL,
     email         TEXT,                      -- reservado: ainda não é pedido nem usado
     foto          TEXT,                      -- caminho do arquivo, quando houver
     banner        TEXT,
     criado_em     INTEGER NOT NULL
   )"#,
    // 1
    r"CREATE UNIQUE INDEX usuarios_email ON usuarios(email) WHERE email IS NOT NULL",
    // 2
    r"CREATE TABLE sessoes (
     token_hash TEXT PRIMARY KEY,             -- guarda-se o hash, nunca o token
     usuario_id INTEGER NOT NULL REFERENCES usuarios(id) ON DELETE CASCADE,
     criada_em  INTEGER NOT NULL,
     vista_em   INTEGER NOT NULL
   )",
    // 3
    r"CREATE INDEX sessoes_usuario ON sessoes(usuario_id)",
    // 4
    r"CREATE TABLE servidores (
     id        INTEGER PRIMARY KEY,
     nome      TEXT    NOT NULL,
     foto      TEXT,
     banner    TEXT,
     criado_em INTEGER NOT NULL
   )",
    // 5
    r"CREATE TABLE membros (
     servidor_id    INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     usuario_id     INTEGER NOT NULL REFERENCES usuarios(id)   ON DELETE CASCADE,
     nome_exibido   TEXT,
     cargo          INTEGER NOT NULL DEFAULT 10,
     entrou_em      INTEGER NOT NULL,
     banido_em      INTEGER,
     banido_por     TEXT,
     silenciado_ate INTEGER,
     PRIMARY KEY (servidor_id, usuario_id)
   )",
    // 6
    r"CREATE TABLE salas (
     id          INTEGER PRIMARY KEY,
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     nome        TEXT    NOT NULL,
     ordem       INTEGER NOT NULL DEFAULT 0,
     UNIQUE (servidor_id, nome)
   )",
    // 7
    r"CREATE TABLE sons (
     id          INTEGER PRIMARY KEY,
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     nome        TEXT    NOT NULL,
     arquivo     TEXT    NOT NULL,
     enviado_por INTEGER REFERENCES usuarios(id) ON DELETE SET NULL,
     criado_em   INTEGER NOT NULL
   )",
    // 8
    r"CREATE INDEX sons_servidor ON sons(servidor_id)",
    // 9
    r"ALTER TABLE membros ADD COLUMN turbo INTEGER NOT NULL DEFAULT 0",
    // 10
    r"ALTER TABLE membros ADD COLUMN id_exibido TEXT",
    // 11
    r"ALTER TABLE salas ADD COLUMN tipo TEXT NOT NULL DEFAULT 'voz'",
    // 12
    r"CREATE TABLE mensagens (
     id         INTEGER PRIMARY KEY,
     sala_id    INTEGER NOT NULL REFERENCES salas(id) ON DELETE CASCADE,
     usuario_id INTEGER REFERENCES usuarios(id) ON DELETE SET NULL,
     texto      TEXT    NOT NULL,
     criado_em  INTEGER NOT NULL
   )",
    // 13
    r"CREATE INDEX mensagens_sala ON mensagens(sala_id, id)",
    // 14
    r"CREATE TABLE cargos (
     id          INTEGER PRIMARY KEY,
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     nome        TEXT    NOT NULL,
     cor         TEXT,
     nivel       INTEGER NOT NULL,
     dono        INTEGER NOT NULL DEFAULT 0,
     permissoes  TEXT    NOT NULL DEFAULT '[]',
     criado_em   INTEGER NOT NULL
   )",
    // 15
    r"CREATE INDEX cargos_servidor ON cargos(servidor_id, nivel DESC)",
    // 16
    r"ALTER TABLE membros ADD COLUMN cargo_id INTEGER REFERENCES cargos(id)",
    // 17
    r"CREATE TABLE convites (
     codigo      TEXT    PRIMARY KEY,
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     criado_por  INTEGER REFERENCES usuarios(id) ON DELETE SET NULL,
     criado_em   INTEGER NOT NULL,
     expira_em   INTEGER,
     usos        INTEGER NOT NULL DEFAULT 0,
     max_usos    INTEGER
   )",
    // 18
    r"CREATE INDEX convites_servidor ON convites(servidor_id)",
    // 19
    r"ALTER TABLE servidores ADD COLUMN criado_por INTEGER REFERENCES usuarios(id) ON DELETE SET NULL",
    // 20
    r"ALTER TABLE mensagens ADD COLUMN imagem TEXT",
    // 21
    r"ALTER TABLE usuarios ADD COLUMN enquadramento TEXT",
    // 22
    r"ALTER TABLE usuarios ADD COLUMN turbo INTEGER NOT NULL DEFAULT 0",
    // 23
    r"UPDATE usuarios SET turbo = 1 WHERE id IN (SELECT usuario_id FROM membros WHERE turbo = 1)",
    // 24
    r"CREATE TABLE categorias (
     id          INTEGER PRIMARY KEY,
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     nome        TEXT    NOT NULL,
     ordem       INTEGER NOT NULL DEFAULT 0,
     criado_em   INTEGER NOT NULL
   )",
    // 25
    r"CREATE INDEX categorias_servidor ON categorias(servidor_id)",
    // 26
    r"ALTER TABLE salas ADD COLUMN categoria_id INTEGER REFERENCES categorias(id) ON DELETE SET NULL",
    // 27
    r"ALTER TABLE usuarios ADD COLUMN dono INTEGER NOT NULL DEFAULT 0",
    // 28
    r"ALTER TABLE usuarios ADD COLUMN status TEXT NOT NULL DEFAULT 'online'",
    // 29
    r"ALTER TABLE usuarios ADD COLUMN visto_em INTEGER",
    // 30
    r"UPDATE servidores SET criado_por = (SELECT m.usuario_id FROM membros m JOIN cargos c ON c.id = m.cargo_id WHERE m.servidor_id = servidores.id AND c.dono = 1 LIMIT 1) WHERE criado_por IS NULL",
    // 31
    r"UPDATE membros SET cargo_id = (SELECT c2.id FROM cargos c2 WHERE c2.servidor_id = membros.servidor_id AND c2.dono = 0 ORDER BY c2.nivel DESC, c2.id LIMIT 1), cargo = (SELECT c2.nivel FROM cargos c2 WHERE c2.servidor_id = membros.servidor_id AND c2.dono = 0 ORDER BY c2.nivel DESC, c2.id LIMIT 1) WHERE cargo_id IN (SELECT id FROM cargos WHERE dono = 1)",
    // 32
    r"DELETE FROM cargos WHERE dono = 1",
    // 33
    r"ALTER TABLE salas ADD COLUMN papel TEXT",
    // 34
    r"ALTER TABLE mensagens ADD COLUMN arquivo TEXT",
    // 35
    r"ALTER TABLE mensagens ADD COLUMN arquivo_nome TEXT",
    // 36
    r"ALTER TABLE mensagens ADD COLUMN arquivo_bytes INTEGER",
    // 37
    r"ALTER TABLE salas ADD COLUMN privada INTEGER NOT NULL DEFAULT 0",
    // 38
    r"CREATE TABLE sala_cargos (
     sala_id INTEGER NOT NULL REFERENCES salas(id) ON DELETE CASCADE,
     cargo_id INTEGER NOT NULL REFERENCES cargos(id) ON DELETE CASCADE,
     PRIMARY KEY (sala_id, cargo_id)
   )",
    // 39
    r"CREATE INDEX sala_cargos_sala ON sala_cargos(sala_id)",
    // 40
    r"ALTER TABLE mensagens ADD COLUMN apagada_em INTEGER",
    // 41
    r"ALTER TABLE mensagens ADD COLUMN apagada_por INTEGER REFERENCES usuarios(id) ON DELETE SET NULL",
    // 42
    r"CREATE INDEX mensagens_apagadas ON mensagens(sala_id, apagada_em) WHERE apagada_em IS NOT NULL",
    // 43
    r#"UPDATE cargos
      SET permissoes = json_insert(CASE WHEN json_valid(permissoes) THEN permissoes ELSE '[]' END,
                                   '$[#]', 'convidar')
    WHERE permissoes NOT LIKE '%"convidar"%'"#,
    // 44
    r"CREATE TABLE amizades (
     a          INTEGER NOT NULL REFERENCES usuarios(id) ON DELETE CASCADE,
     b          INTEGER NOT NULL REFERENCES usuarios(id) ON DELETE CASCADE,
     pedido_de  INTEGER NOT NULL REFERENCES usuarios(id) ON DELETE CASCADE,
     estado     TEXT    NOT NULL DEFAULT 'pedido',
     criada_em  INTEGER NOT NULL,
     aceita_em  INTEGER,
     PRIMARY KEY (a, b)
   )",
    // 45
    r"CREATE INDEX amizades_b ON amizades(b)",
    // 46
    r"CREATE TABLE conversas (id INTEGER PRIMARY KEY, criada_em INTEGER NOT NULL)",
    // 47
    r"CREATE TABLE conversa_pessoas (
     conversa_id INTEGER NOT NULL REFERENCES conversas(id) ON DELETE CASCADE,
     usuario_id  INTEGER NOT NULL REFERENCES usuarios(id)  ON DELETE CASCADE,
     PRIMARY KEY (conversa_id, usuario_id)
   )",
    // 48
    r"CREATE INDEX conversa_pessoas_usuario ON conversa_pessoas(usuario_id)",
    // 49
    r"CREATE TABLE mensagens_nova (
     id            INTEGER PRIMARY KEY,
     sala_id       INTEGER REFERENCES salas(id)     ON DELETE CASCADE,
     conversa_id   INTEGER REFERENCES conversas(id) ON DELETE CASCADE,
     usuario_id    INTEGER REFERENCES usuarios(id)  ON DELETE SET NULL,
     texto         TEXT    NOT NULL,
     criado_em     INTEGER NOT NULL,
     imagem        TEXT,
     arquivo       TEXT,
     arquivo_nome  TEXT,
     arquivo_bytes INTEGER,
     apagada_em    INTEGER,
     apagada_por   INTEGER REFERENCES usuarios(id) ON DELETE SET NULL,
     CHECK ((sala_id IS NULL) <> (conversa_id IS NULL))
   );
   INSERT INTO mensagens_nova (id, sala_id, conversa_id, usuario_id, texto, criado_em,
                               imagem, arquivo, arquivo_nome, arquivo_bytes, apagada_em, apagada_por)
        SELECT id, sala_id, NULL, usuario_id, texto, criado_em,
               imagem, arquivo, arquivo_nome, arquivo_bytes, apagada_em, apagada_por
          FROM mensagens;
   DROP TABLE mensagens;
   ALTER TABLE mensagens_nova RENAME TO mensagens;
   CREATE INDEX mensagens_sala ON mensagens(sala_id, id);
   CREATE INDEX mensagens_conversa ON mensagens(conversa_id, id);
   CREATE INDEX mensagens_apagadas ON mensagens(sala_id, apagada_em) WHERE apagada_em IS NOT NULL;
   CREATE INDEX mensagens_apagadas_conversa ON mensagens(conversa_id, apagada_em) WHERE apagada_em IS NOT NULL",
    // 50
    r"CREATE TABLE relatos (
     id            INTEGER PRIMARY KEY,
     usuario_id    INTEGER REFERENCES usuarios(id) ON DELETE SET NULL,
     tipo          TEXT    NOT NULL CHECK (tipo IN ('erro', 'melhoria')),
     texto         TEXT    NOT NULL,
     contexto      TEXT    NOT NULL,
     registro      TEXT,
     estado        TEXT    NOT NULL DEFAULT 'novo' CHECK (estado IN ('novo', 'aceito', 'recusado', 'feito')),
     decidido_por  INTEGER REFERENCES usuarios(id) ON DELETE SET NULL,
     decidido_em   INTEGER,
     criado_em     INTEGER NOT NULL
   )",
    // 51
    r"CREATE INDEX relatos_estado ON relatos(estado, criado_em)",
    // 52
    r"CREATE TABLE recuperacoes (
     usuario_id  INTEGER PRIMARY KEY REFERENCES usuarios(id) ON DELETE CASCADE,
     codigo_hash TEXT    NOT NULL,
     criado_por  INTEGER REFERENCES usuarios(id) ON DELETE SET NULL,
     criado_em   INTEGER NOT NULL,
     expira_em   INTEGER NOT NULL,
     erros       INTEGER NOT NULL DEFAULT 0
   )",
    // 53
    r"CREATE TABLE emails_pendentes (
     usuario_id  INTEGER PRIMARY KEY REFERENCES usuarios(id) ON DELETE CASCADE,
     email       TEXT    NOT NULL,
     codigo_hash TEXT    NOT NULL,
     criado_em   INTEGER NOT NULL,
     expira_em   INTEGER NOT NULL,
     erros       INTEGER NOT NULL DEFAULT 0
   )",
    // 54
    r"CREATE TABLE urna_votos (
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     escolha     TEXT    NOT NULL,
     votos       INTEGER NOT NULL DEFAULT 0,
     PRIMARY KEY (servidor_id, escolha)
   )",
    // 55
    r"CREATE TABLE urna_eleitores (
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     usuario_id  INTEGER NOT NULL REFERENCES usuarios(id) ON DELETE CASCADE,
     votos       INTEGER NOT NULL DEFAULT 0,
     ultimo_em   INTEGER NOT NULL,
     PRIMARY KEY (servidor_id, usuario_id)
   )",
    // 56
    r"ALTER TABLE servidores ADD COLUMN enquadramento TEXT",
    // 57
    r"ALTER TABLE mensagens ADD COLUMN bot TEXT",
    // 58
    r"CREATE TABLE urna_votos_nova (
     turno       INTEGER NOT NULL,
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     escolha     TEXT    NOT NULL,
     votos       INTEGER NOT NULL DEFAULT 0,
     PRIMARY KEY (turno, servidor_id, escolha)
   );
   INSERT INTO urna_votos_nova (turno, servidor_id, escolha, votos)
        SELECT 1, servidor_id, escolha, votos FROM urna_votos;
   DROP TABLE urna_votos;
   ALTER TABLE urna_votos_nova RENAME TO urna_votos;
   CREATE TABLE urna_eleitores_nova (
     turno       INTEGER NOT NULL,
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     usuario_id  INTEGER NOT NULL REFERENCES usuarios(id) ON DELETE CASCADE,
     votos       INTEGER NOT NULL DEFAULT 0,
     ultimo_em   INTEGER NOT NULL,
     PRIMARY KEY (turno, servidor_id, usuario_id)
   );
   INSERT INTO urna_eleitores_nova (turno, servidor_id, usuario_id, votos, ultimo_em)
        SELECT 1, servidor_id, usuario_id, votos, ultimo_em FROM urna_eleitores;
   DROP TABLE urna_eleitores;
   ALTER TABLE urna_eleitores_nova RENAME TO urna_eleitores",
    // 59
    r"CREATE TABLE garagem_festas (
     servidor_id     INTEGER PRIMARY KEY REFERENCES servidores(id) ON DELETE CASCADE,
     aniversariantes TEXT    NOT NULL,
     atualizado_em   INTEGER NOT NULL
   );
   CREATE TABLE garagem_recordes (
     id          INTEGER PRIMARY KEY,
     servidor_id INTEGER NOT NULL REFERENCES servidores(id) ON DELETE CASCADE,
     usuario_id  INTEGER REFERENCES usuarios(id) ON DELETE SET NULL,
     pontos      INTEGER NOT NULL,
     criado_em   INTEGER NOT NULL
   );
   CREATE INDEX garagem_recordes_placar ON garagem_recordes(servidor_id, pontos DESC)",
    // 60
    r"UPDATE usuarios SET turbo = 1",
];
