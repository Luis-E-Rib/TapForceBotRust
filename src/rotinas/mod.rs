pub mod arena;
pub mod base;
pub mod campanha;
pub mod esgoto;
pub mod esgoto_faccao;
pub mod lojas;
pub mod mecha;
pub mod modo_hard;

pub use arena::ArenaRotina;
pub use base::RotinaBase;
pub use campanha::CampanhaRotina;
pub use esgoto::EsgotoRotina;
pub use esgoto_faccao::EsgotoFaccaoRotina;
pub use lojas::LojasRotina;
pub use mecha::MechaAgRotina;
pub use modo_hard::ModoHardRotina;

use crate::fsm::Percepcao;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultadoRotina {
    Concluida,
    Pulada,
    #[allow(dead_code)]
    Falha,
}

pub enum Rotina {
    Lojas(LojasRotina),
    Arena(ArenaRotina),
    Campanha(CampanhaRotina),
    Esgoto(EsgotoRotina),
    EsgotoFaccao(EsgotoFaccaoRotina),
    MechaAg(MechaAgRotina),
    ModoHard(ModoHardRotina),
}

impl Rotina {
    #[allow(dead_code)]
    pub fn nome(&self) -> &str {
        self.base().nome.as_str()
    }

    pub fn base(&self) -> &RotinaBase {
        match self {
            Rotina::Lojas(r) => &r.base,
            Rotina::Arena(r) => &r.base,
            Rotina::Campanha(r) => &r.base,
            Rotina::Esgoto(r) => &r.base,
            Rotina::EsgotoFaccao(r) => &r.base,
            Rotina::MechaAg(r) => &r.mecha.base,
            Rotina::ModoHard(r) => &r.base,
        }
    }

    pub fn executar(
        &mut self,
        percepcao: &mut Percepcao,
        max_ciclos: usize,
    ) -> Result<ResultadoRotina, String> {
        match self {
            Rotina::Lojas(r) => r.executar(percepcao, max_ciclos),
            Rotina::Arena(r) => r.executar(percepcao, max_ciclos),
            Rotina::Campanha(r) => r.executar(percepcao, max_ciclos),
            Rotina::Esgoto(r) => r.executar(percepcao, max_ciclos),
            Rotina::EsgotoFaccao(r) => r.executar(percepcao, max_ciclos),
            Rotina::MechaAg(r) => r.executar(percepcao, max_ciclos),
            Rotina::ModoHard(r) => r.executar(percepcao, max_ciclos),
        }
    }
}
