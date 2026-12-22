#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! funcChain payload of the game (00 §3): one `Node` value per task object, dispatched to its stateless forwarder.

use crate::core::game::Ctx;
use crate::core::task::{Chain, Ret, Task};
use anyhow::Result;

// One task object on the chain (node +0x10 object pointer); a forwarder with several nodes tells them apart by
// the chain node's tag. The state is the matching `Ctx` field.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Node {
    Supervisor,
    Scene,
    Ascii,
    GameManager,
    Replay,
    Player,
    Bullets,
    Enemies,
    Stage,
    Hud,
    Gui,
    Effects,
    // ScreenEffect in pool slot `ctx.w.effects.screen_fx[slot]` (13 §3).
    Screen { slot: usize },
}

impl Node {
    // The single dispatch: the forwarder of this node.
    fn with<R>(self, f: impl FnOnce(&mut dyn Task<Ctx>) -> R) -> R {
        match self {
            Node::Supervisor => f(&mut crate::core::supervisor::SupervisorTask),
            Node::Scene => f(&mut crate::core::supervisor::SceneTask),
            Node::Ascii => f(&mut crate::core::ascii::AsciiTask),
            Node::GameManager => f(&mut crate::core::gamemgr::GameManagerTask),
            Node::Replay => f(&mut crate::core::replay::ReplayTask),
            Node::Player => f(&mut crate::core::player::PlayerTask),
            Node::Bullets => f(&mut crate::core::bullet::BulletTask),
            Node::Enemies => f(&mut crate::core::enemy::EnemyTask),
            Node::Stage => f(&mut crate::core::stage::StageTask),
            Node::Hud => f(&mut crate::core::hud::HudTask),
            Node::Gui => f(&mut crate::core::gui::GuiTask),
            Node::Effects => f(&mut crate::core::effect::EffectTask),
            Node::Screen { slot } => f(&mut crate::core::effect::ScreenTask { slot }),
        }
    }
}

impl Task<Ctx> for Node {
    fn calc(&mut self, ctx: &mut Ctx, tag: u8) -> Ret {
        self.with(|t| t.calc(ctx, tag))
    }
    fn draw_step(&mut self, ctx: &mut Ctx, tag: u8) -> Ret {
        self.with(|t| t.draw_step(ctx, tag))
    }
    fn on_register(&mut self, ctx: &mut Ctx, chain: Chain, tag: u8) -> Result<()> {
        self.with(|t| t.on_register(ctx, chain, tag))
    }
    fn on_remove(&mut self, ctx: &mut Ctx, chain: Chain, tag: u8) {
        self.with(|t| t.on_remove(ctx, chain, tag));
    }
}

pub use crate::core::task;
