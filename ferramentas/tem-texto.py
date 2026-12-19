#!/usr/bin/env python3
"""Diz se as fotos da casa e da conversa saíram com texto: ferramentas/tem-texto.py casa.png conversa.png

Uma versão para Mac já abriu sem letra nenhuma, com todos os testes passando e o programa inteiro no lugar.
Só quem olhou a foto viu. Aqui se contam os pontos claros: nessas duas telas, com texto são uns 5 mil para
cima, e sem texto não passam de 1400.
"""
import struct
import sys
import zlib

MINIMO = 3000


def claros(caminho):
    dados = open(caminho, "rb").read()
    assert dados[:8] == b"\x89PNG\r\n\x1a\n", "não é um PNG"
    onde, imagem = 8, b""
    while onde < len(dados):
        (tamanho,), tipo = struct.unpack(">I", dados[onde : onde + 4]), dados[onde + 4 : onde + 8]
        pedaco = dados[onde + 8 : onde + 8 + tamanho]
        if tipo == b"IHDR":
            largura, altura, fundo, cor, _, _, entrelacado = struct.unpack(">IIBBBBB", pedaco)
            assert fundo == 8 and cor in (2, 6) and not entrelacado, f"um PNG diferente: {fundo} {cor}"
        elif tipo == b"IDAT":
            imagem += pedaco
        onde += tamanho + 12
    canais = 3 if cor == 2 else 4
    imagem, passo = zlib.decompress(imagem), largura * canais
    antes, contados = bytearray(passo), 0
    for y in range(altura):
        comeco = y * (passo + 1)
        filtro, linha = imagem[comeco], bytearray(imagem[comeco + 1 : comeco + 1 + passo])
        for i in range(passo if filtro else 0):
            a = linha[i - canais] if i >= canais else 0
            b = antes[i]
            c = antes[i - canais] if i >= canais else 0
            if filtro == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                soma = a if pa <= pb and pa <= pc else b if pb <= pc else c
            else:
                soma = (0, a, b, (a + b) // 2)[filtro]
            linha[i] = (linha[i] + soma) & 255
        contados += sum(min(linha[i : i + 3]) > 150 for i in range(0, passo, canais))
        antes = linha
    return contados


if __name__ == "__main__":
    sem = 0
    for foto in sys.argv[1:]:
        n = claros(foto)
        print(f"{foto}: {n} pontos claros")
        sem += n < MINIMO
    sys.exit(bool(sem))
