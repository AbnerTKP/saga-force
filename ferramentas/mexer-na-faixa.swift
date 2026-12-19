// Arrasta a janela do app pela faixa do alto e depois dá dois cliques nela, como uma pessoa faria.
// Só para um Mac do GitHub: mexe no mouse de verdade.
//
//   swift ferramentas/mexer-na-faixa.swift <pid do app>
import CoreGraphics
import Foundation

let app = Int(CommandLine.arguments[1])!

func janela() -> CGRect {
    let todas = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
    for j in todas as? [[String: Any]] ?? [] {
        guard j[kCGWindowOwnerPID as String] as? Int == app, j[kCGWindowLayer as String] as? Int == 0 else { continue }
        return CGRect(dictionaryRepresentation: j[kCGWindowBounds as String] as! CFDictionary)!
    }
    print("ERRO: a janela não está na tela")
    exit(1)
}

func mouse(_ tipo: CGEventType, _ onde: CGPoint, clique: Int64 = 1) {
    let evento = CGEvent(mouseEventSource: nil, mouseType: tipo, mouseCursorPosition: onde, mouseButton: .left)!
    evento.setIntegerValueField(.mouseEventClickState, value: clique)
    evento.post(tap: .cghidEventTap)
    usleep(30_000)
}

func mudou(de antes: CGRect, _ oQue: String) -> Bool {
    for _ in 0..<60 {
        if janela() != antes { break }
        usleep(50_000)
    }
    usleep(700_000)
    let depois = janela()
    print("\(depois == antes ? "ERRO: não mudou com " : "")\(oQue): \(antes) -> \(depois)")
    return depois != antes
}

var certo = true
let antes = janela()
var ponto = CGPoint(x: antes.midX, y: antes.minY + 17)
mouse(.mouseMoved, ponto)
mouse(.leftMouseDown, ponto)
for _ in 0..<12 {
    ponto.y += 5
    mouse(.leftMouseDragged, ponto)
}
mouse(.leftMouseUp, ponto)
certo = mudou(de: antes, "o arrasto") && certo

sleep(1)
let arrastada = janela()
ponto = CGPoint(x: arrastada.midX, y: arrastada.minY + 17)
for vez: Int64 in 1...2 {
    mouse(.leftMouseDown, ponto, clique: vez)
    mouse(.leftMouseUp, ponto, clique: vez)
}
certo = mudou(de: arrastada, "os dois cliques") && certo
exit(certo ? 0 : 1)
