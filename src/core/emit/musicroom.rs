//! Music room emit (16 §5.2).

use crate::spriteengine;
use crate::out::drawlist::{FULLSCREEN, Recorder};
use crate::app::View;
use crate::musicscreen::MusicScreen;

// MusicScreen::OnDraw 0x449487: surface, background, rows, comments, then the title at its forced pos / colour.
pub fn music_room(m: &MusicScreen, ctx: &View, rec: &mut Recorder, _: u8) {
    if m.removed {
        return;
    }
    rec.set_viewport(FULLSCREEN);
    if let Some(t) = m.surface {
        rec.image(t, 0.0, 0.0);
    }
    crate::core::emit::anm::emit(&ctx.w.anm, rec, &m.bg);
    for i in m.top..m.row_end() {
        crate::core::emit::anm::emit(&ctx.w.anm, rec, &m.rows[spriteengine::table_index(i)]);
    }
    for vm in &m.comments {
        crate::core::emit::anm::emit(&ctx.w.anm, rec, vm);
    }
    crate::core::emit::anm::emit(&ctx.w.anm, rec, &m.shown_title());
}
