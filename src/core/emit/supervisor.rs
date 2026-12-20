//! Supervisor and scene emits: loading screen and loading VMs; scene draw nodes forwarded per scene.

use crate::core::drawlist::Recorder;
use crate::core::game::View;
use crate::core::supervisor::{Scene, Supervisor};

pub fn node(ctx: &View, rec: &mut Recorder, tag: u8) {
    if let Some(s) = ctx.w.supervisor.as_deref() {
        supervisor(s, ctx, rec, tag);
    }
}

pub fn scene_node(ctx: &View, rec: &mut Recorder, tag: u8) {
    match &ctx.w.scene {
        Scene::Menu(x) => crate::core::emit::menu::menu(x, ctx, rec, tag),
        Scene::Result(x) => crate::core::emit::result::result(x, ctx, rec, tag),
        Scene::Ending(x) => crate::core::emit::ending::ending(x, ctx, rec, tag),
        Scene::MusicRoom(x) => crate::core::emit::musicroom::music_room(x, ctx, rec, tag),
        Scene::None => (),
    }
}

// Tag 0 the loading surface and prompt, tag 2 the loading VMs.
fn supervisor(s: &Supervisor, ctx: &View, rec: &mut Recorder, tag: u8) {
    match tag {
        0 => {
            if let Some(t) = s.logo {
                rec.set_viewport(crate::core::drawlist::FULLSCREEN);
                rec.image(t, 0.0, 0.0);
            }
            // Then the "Press Shot Button" prompt with the whole queue (12 §1).
            crate::core::emit::ascii::emit_texts(&ctx.w.anm, rec, &s.prompt);
        }
        2 => {
            // The scripts' own positions (slide-in, z) are relative to the loading position.
            // 0x445D3E: pos += pos_offset, Draw2DRot, pos −= pos_offset (12 §1): a shifted copy, no net write.
            for vm in &s.boot_vms {
                let (p, o) = (vm.pos, vm.pos_offset);
                let mut v = vm.clone();
                v.pos = [
                    p[0] + o[0] + s.load_pos[0],
                    p[1] + o[1] + s.load_pos[1],
                    p[2] + o[2],
                ];
                crate::core::emit::anm::emit_mode(&ctx.w.anm, rec, &v, 2);
            }
        }
        _ => {}
    }
}
