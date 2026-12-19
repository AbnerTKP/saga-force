//! Fora do Windows ainda não se sabe deixar o clique passar pela janela: o botão nem aparece.

use gpui::Window;
use nucleo::sobreposta::Lugar;

pub const DA: bool = false;

#[derive(Clone, Copy)]
pub enum Nativa {}

impl Nativa {
    pub fn de(_: &Window) -> Option<Self> {
        None
    }

    pub fn travar(self, _: bool) {}

    pub fn ir_para(self, _: Lugar, _: f32) {}
}

pub fn ponteiro() -> Option<(f32, f32)> {
    None
}
