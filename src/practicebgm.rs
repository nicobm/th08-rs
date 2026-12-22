#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! Spell-practice BGM table and lookups (02 §4, table 0x4C7670).

// Spell-practice BGM (02 §4, table 0x4C7670): the first record whose max spell id >= the card id; the field after
// the name is the music-room track (record +4), then the retry-restart flag (+0x10, 1 only for the two th08_13b
// records, read by the retry music rule, 12 §3 state 10) and record +0xC, the song-title sprite − 3 in stgNtxt.anm.
const SPELL_BGM: [(i16, &str, bool, i32, usize); 18] = [
    (1, "bgm/th08_00.mid", false, 0, 1),
    (12, "bgm/th08_03.mid", false, 1, 2),
    (16, "bgm/th08_04.mid", false, 0, 3),
    (31, "bgm/th08_05.mid", false, 1, 4),
    (35, "bgm/th08_06.mid", false, 0, 5),
    (53, "bgm/th08_07.mid", false, 1, 6),
    (76, "bgm/th08_09.mid", false, 1, 8),
    (99, "bgm/th08_10.mid", false, 1, 9),
    (118, "bgm/th08_12.mid", false, 1, 11),
    (122, "bgm/th08_13.mid", false, 0, 12),
    (142, "bgm/th08_14.mid", false, 1, 13),
    (146, "bgm/th08_13b.mid", true, 2, 15),
    (150, "bgm/th08_13.mid", false, 0, 12),
    (170, "bgm/th08_15.mid", false, 1, 14),
    (190, "bgm/th08_13b.mid", true, 2, 15),
    (193, "bgm/th08_18.mid", false, 0, 16),
    (204, "bgm/th08_19.mid", false, 1, 17),
    (222, "bgm/th08_20.mid", false, 2, 20),
];

pub(crate) fn spell_bgm(card: i16) -> Option<&'static str> {
    SPELL_BGM.iter().find(|r| r.0 >= card).map(|r| r.1)
}

pub(crate) fn spell_track(card: i16) -> Option<usize> {
    SPELL_BGM.iter().find(|r| r.0 >= card).map(|r| r.4)
}

// `FUN_00439916`: the card's 0x4C7670 record +0x10 retry-restart flag (02 §4).
pub fn get_practice_bgm_restarts(card: i16) -> bool {
    SPELL_BGM.iter().find(|r| r.0 >= card).is_some_and(|r| r.2)
}

// The card's 0x4C7670 record +0xC song-title sprite (12 §5.1a); 0 past the table.
pub fn get_practice_bgm_title_index(card: i16) -> i32 {
    SPELL_BGM.iter().find(|r| r.0 >= card).map_or(0, |r| r.3)
}

