//! A foto, a capa e o ícone animados. Parados quase sempre, mexem-se com o mouse na linha deles: na
//! Saga foi medido que um GIF de canto, animando sem parar, redesenhava a janela inteira e custava mais
//! que o jogo aberto na frente.

use gpui::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId,
    Pixels, Window, prelude::*,
};
use std::cell::Cell;

thread_local! {
    /// Vale enquanto o GPUI monta o que está dentro de uma linha apontada.
    static MEXE: Cell<bool> = const { Cell::new(false) };
}

/// Se a imagem que se está montando agora deve se mexer.
pub fn mexe() -> bool {
    MEXE.get()
}

pub struct Viva {
    id: ElementId,
    filho: AnyElement,
    sempre: bool,
}

/// Uma linha cujas imagens se mexem com o mouse nela. A linha precisa ter um `hover`, que é o que faz a
/// tela se refazer quando o mouse entra e sai.
pub fn viva(id: impl Into<ElementId>, linha: impl IntoElement) -> Viva {
    Viva {
        id: id.into(),
        filho: linha.into_any_element(),
        sempre: false,
    }
}

/// Um lugar em que se veio justamente para olhar a imagem, como o perfil aberto.
pub fn sempre_viva(id: impl Into<ElementId>, lugar: impl IntoElement) -> Viva {
    Viva {
        sempre: true,
        ..viva(id, lugar)
    }
}

impl Element for Viva {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        // Onde a linha estava no desenho anterior, que é o que a pessoa está vendo.
        let area = window.with_optional_element_state(id, |area, _| {
            let area: Option<Bounds<Pixels>> = area.flatten().flatten();
            (area, id.map(|_| area))
        });
        let apontada = window.is_window_hovered()
            && area.is_some_and(|a| a.contains(&window.mouse_position()));
        let antes = MEXE.replace(self.sempre || apontada || mexe());
        let medida = self.filho.request_layout(window, cx);
        MEXE.set(antes);
        (medida, ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        area: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_optional_element_state(id, |_: Option<Option<Option<Bounds<Pixels>>>>, _| {
            ((), id.map(|_| Some(area)))
        });
        self.filho.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.filho.paint(window, cx);
    }
}
