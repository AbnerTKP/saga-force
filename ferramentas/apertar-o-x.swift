// Aperta o botão vermelho da janela do app: ela tem de sumir com o app ainda aberto, e voltar quando se clica
// nele no Dock. Só para um Mac do GitHub: mexe no mouse de verdade.
//
//   swift ferramentas/apertar-o-x.swift <pid do app>
import AppKit

let app = pid_t(CommandLine.arguments[1])!

func janela() -> CGRect? {
    let todas = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
    for j in todas as? [[String: Any]] ?? [] {
        guard j[kCGWindowOwnerPID as String] as? Int == Int(app), j[kCGWindowLayer as String] as? Int == 0 else { continue }
        return CGRect(dictionaryRepresentation: j[kCGWindowBounds as String] as! CFDictionary)!
    }
    return nil
}

func esperar(_ certo: () -> Bool) -> Bool {
    for _ in 0..<100 {
        if certo() { return true }
        usleep(50_000)
    }
    return false
}

func conferir(_ certo: Bool, _ oQue: String) {
    print("\(certo ? "" : "ERRO: ")\(oQue)")
    if !certo { exit(1) }
}

guard let antes = janela() else {
    print("ERRO: a janela não está na tela")
    exit(1)
}
// O lugar dos três botões está no `main.rs`.
let botao = CGPoint(x: antes.minX + 19, y: antes.minY + 17)
for tipo: CGEventType in [.mouseMoved, .leftMouseDown, .leftMouseUp] {
    let evento = CGEvent(mouseEventSource: nil, mouseType: tipo, mouseCursorPosition: botao, mouseButton: .left)!
    evento.setIntegerValueField(.mouseEventClickState, value: 1)
    evento.post(tap: .cghidEventTap)
    usleep(80_000)
}
conferir(esperar { janela() == nil }, "o X tirou a janela da tela")
sleep(2)
conferir(kill(app, 0) == 0 && janela() == nil, "o app continua aberto, sem a janela")

// O que o Dock faz com o clique.
let noDock = NSRunningApplication(processIdentifier: app)
conferir(noDock != nil, "o Dock o conhece")
noDock!.unhide()
noDock!.activate(options: [])
conferir(esperar { janela() == antes }, "o Dock trouxe a janela para o mesmo lugar")
