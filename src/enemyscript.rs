#![deny(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::disallowed_macros
)]

//! ECL interpreter `EnemyScripts::RunEnemy` 0x4184B0: contexts, variables, opcodes, natives (07 §5–§9, §11, §12).

mod vars;

use crate::spritedraw::SpriteEngine;
use crate::spriteengine;
use crate::enemy::{A_NO_PUSH, Enemy, EnemyManager, Thread, V_ARGI};
use crate::app::Sys;

use vars::{FltVar, IntVar, read_f, read_i};
pub(crate) use vars::{var_f, var_i};

// What an opcode does to the §5.2 EXEC loop.
pub(crate) enum Flow {
    Next,
    Jumped,
    Post,
    Interrupt,
    Delete,
    ThreadEnd,
}

// How a context's run ended: POST reached, op 1 delete, or a thread returned from its first sub.
#[derive(PartialEq)]
pub(crate) enum End {
    Post,
    Delete,
    Finished,
}

// EnemyScripts::RunEnemy: the enemy is taken out of the manager while it runs; returns −1 when op 1 executed.
pub fn ecl_run(m: &mut EnemyManager, anm: &mut SpriteEngine, idx: usize, sys: &mut Sys) -> i32 {
    m.with_taken(idx, |m, e| run_enemy(m, anm, e, idx, sys))
}

fn run_enemy(
    m: &mut EnemyManager,
    anm: &mut SpriteEngine,
    e: &mut Enemy,
    idx: usize,
    sys: &mut Sys,
) -> i32 {
    let mut main = std::mem::take(&mut e.main);
    let r = Exec {
        m,
        anm,
        e,
        idx,
        sys: sys.re(),
        loaded_ip: 0,
    }
    .run_thread(&mut main);
    e.main = main;
    if r == End::Delete {
        return -1;
    }
    // 0x2CEA is written back after each context, so it keeps the last one's depth (07 §5.4).
    e.work_depth = e.main.depth;
    // Threads in slot order after main; one created this frame by main runs this frame.
    for k in 0..4 {
        let Some(mut t) = e.threads[k].take() else {
            continue;
        };
        e.running_thread = Some(k);
        e.kill_running_thread = false;
        let r = Exec {
            m,
            anm,
            e,
            idx,
            sys: sys.re(),
            loaded_ip: 0,
        }
        .run_thread(&mut t);
        e.running_thread = None;
        if r == End::Delete {
            return -1;
        }
        e.work_depth = if r == End::Finished {
            e.main.depth
        } else {
            t.depth
        };
        if r != End::Finished && !e.kill_running_thread && e.threads[k].is_none() {
            e.threads[k] = Some(t);
        }
    }
    // After all contexts: ScriptUpdateMovement, then ScriptUpdateShooting.
    e.script_update_movement(anm.speed, anm.slowdown_restore);
    let mut main = std::mem::take(&mut e.main);
    Exec {
        m,
        anm,
        e,
        idx,
        sys: sys.re(),
        loaded_ip: 0,
    }
    .autofire_and_dir_anim(&mut main);
    e.main = main;
    0
}

pub(crate) fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

// Script-indexed table entry: a negative index is out of range, as the original's unsigned compare / pointer add.
pub(crate) fn at<T>(s: &[T], k: i32) -> Option<&T> {
    usize::try_from(k).ok().and_then(|k| s.get(k))
}

pub(crate) fn at_mut<T>(s: &mut [T], k: i32) -> Option<&mut T> {
    usize::try_from(k).ok().and_then(|k| s.get_mut(k))
}

// Low byte / low word of a script int, stored into a u8 / u16 field (two's complement truncation).
pub(crate) fn lo8(v: i32) -> u8 {
    v.cast_unsigned() as u8
}

pub(crate) fn lo16(v: i32) -> u16 {
    v.cast_unsigned() as u16
}

pub(crate) struct Exec<'a> {
    pub(crate) m: &'a mut EnemyManager,
    pub(crate) anm: &'a mut SpriteEngine,
    pub(crate) e: &'a mut Enemy,
    pub(crate) idx: usize,
    pub(crate) sys: Sys<'a>,
    // ctx.ip as stored while the context runs: the ip EnemyScripts::RunEnemy last loaded into its local copy (07 §5.4 op 88).
    pub(crate) loaded_ip: usize,
}

impl Exec<'_> {
    // One context of EnemyScripts::RunEnemy: LOOP / EXEC / POST.
    // Game speed is read live at each Decrement/Tick: a native 18 earlier in this run already applies.
    pub(crate) fn run_thread(&mut self, t: &mut Thread) -> End {
        self.loaded_ip = t.ctx.ip;
        'outer: loop {
            // The pending-interrupt test sits at the LOOP of every context, threads included (07 §5.5).
            if self.e.pending_interrupt >= 0 {
                self.interrupt(t);
                self.loaded_ip = t.ctx.ip;
                continue;
            }
            loop {
                self.e.final_pos = add3(self.e.pos, self.e.pos_offset);
                // Wait: the clock is decremented so POST's Tick nets zero.
                if t.ctx.wait.cur > 0 {
                    t.ctx.wait.dec(self.anm.speed, self.anm.slowdown_restore);
                    t.ctx.clock.dec(self.anm.speed, self.anm.slowdown_restore);
                    break 'outer;
                }
                let Some(ins) = self.m.ecl.ins(t.ctx.ip) else {
                    break 'outer;
                };
                // Exact time match: a past instruction is never reached, the sub stalls.
                if ins.op == -1 || t.ctx.clock.cur != ins.time {
                    break 'outer;
                }
                // Rank mask (07 §2.3): skipped in the same frame.
                let d = self.m.rank_mask(self.e.mode_bits);
                if ins.rank & d != d {
                    t.ctx.ip += ins.size;
                    continue;
                }
                match self.exec(t, &ins) {
                    Flow::Next => t.ctx.ip += ins.size,
                    Flow::Jumped => {}
                    Flow::Post => break 'outer,
                    Flow::Interrupt => continue 'outer,
                    Flow::Delete => return End::Delete,
                    Flow::ThreadEnd => return End::Finished,
                }
            }
        }
        // POST: native callback and interpolation slots only while life > 0.
        if self.e.life > 0 {
            if t.ctx.callback >= 0 {
                let (n, arg) = (t.ctx.callback, t.ctx.callback_arg);
                self.native(t, n, arg);
            }
            self.run_interp(t);
        }
        t.ctx.clock.tick(self.anm.speed);
        End::Post
    }

    // Interrupt handler 0x41C88A: the current context's pending (not yet executed) instruction is
    // skipped; the main context is pushed onto the current stack at the working depth and enters table[k].
    pub(crate) fn interrupt(&mut self, t: &mut Thread) {
        let k = self.e.pending_interrupt;
        self.e.pending_interrupt = -1;
        // k ≥ 32 would read the pending word / later enemy fields; unreachable, the data sends k = 1 only.
        let sub = at(&self.e.interrupts, k).copied().unwrap_or(0);
        let size = self.m.ecl.ins(t.ctx.ip).map_or(0, |i| i.size);
        t.ctx.ip += size;
        // Unless flag A bit 26 push; depth += 1 either way (≤ 15).
        let main = if self.e.running_thread.is_some() {
            self.e.main.ctx.clone()
        } else {
            t.ctx.clone()
        };
        if self.e.flags & A_NO_PUSH == 0 {
            t.depth = t.push_copy(t.depth, main);
        } else {
            t.depth = (t.depth + 1).min(15);
        }
        // EnemyScripts::StartSub with sub < 0 returns at once: the main context keeps its ip and clock.
        if self.e.running_thread.is_some() {
            self.e.main.ctx.enter(&self.m.ecl, sub);
        } else {
            t.ctx.enter(&self.m.ecl, sub);
        }
    }

    // ScriptCallSub 0x421BD0: push unless flag A bit 26, then copy the global args 10061–68 into
    // the callee's 10053–60.
    pub(crate) fn call(&mut self, t: &mut Thread, next_ip: usize, sub: i32) {
        t.ctx.ip = next_ip;
        if self.e.flags & A_NO_PUSH == 0 {
            t.push();
        }
        t.ctx.enter(&self.m.ecl, sub);
        for k in 0..8 {
            t.ctx.vars[V_ARGI + k] = self.m.g.args[k];
        }
    }

    // Argument as int / float: a variable id when its var-mask bit is set (07 §2.1).
    pub(crate) fn ai(&mut self, t: &Thread, a: Arg) -> i32 {
        self.vi(t, a.raw.cast_signed(), a.var)
    }

    pub(crate) fn af(&mut self, t: &Thread, a: Arg) -> f32 {
        self.vf(t, f32::from_bits(a.raw), a.var)
    }

    // Same with an explicit mask bit (bullet / laser blocks).
    pub(crate) fn vi(&mut self, t: &Thread, id: i32, var: bool) -> i32 {
        if var {
            var_i(
                self.m,
                crate::pl!(self.sys),
                self.sys.bullets.as_deref(),
                self.sys.rng,
                self.e,
                &t.ctx,
                id,
                self.sys.rank.rank,
            )
        } else {
            id
        }
    }

    pub(crate) fn vf(&mut self, t: &Thread, v: f32, var: bool) -> f32 {
        if var {
            var_f(self.m, self.sys.rng, self.e, &t.ctx, v, self.sys.rank.rank)
        } else {
            v
        }
    }

    pub(crate) fn write_i(&mut self, t: &mut Thread, r: IntVar, v: i32) {
        match r {
            IntVar::Ctx(k) => t.ctx.set_int(k, v),
            IntVar::EInt(k) => self.e.ivars[k] = v,
            IntVar::Difficulty => self.m.g.difficulty = v,
            IntVar::Rank => self.sys.rank.rank = v,
            IntVar::F2e1c => self.e.f2e1c = v,
            IntVar::Life => self.e.life = v,
            IntVar::GArg(k) => self.m.g.args[k] = v.cast_unsigned(),
            IntVar::Item => self.e.item = v,
            IntVar::Score => self.e.score = v,
        }
    }

    pub(crate) fn write_f(&mut self, t: &mut Thread, r: FltVar, v: f32) {
        let e = &mut *self.e;
        match r {
            FltVar::Ctx(k) => t.ctx.set_flt(k, v),
            FltVar::EFlt(k) => e.fvars[k] = v,
            FltVar::Pos(k) => e.pos[k] = v,
            FltVar::Player(k) => self.m.g.player[k] = v,
            FltVar::GArg(k) => self.m.g.args[k] = v.to_bits(),
            FltVar::Angle => e.angle = v,
            FltVar::AngVel => e.angvel = v,
            FltVar::Speed => e.speed = v,
            FltVar::Accel => e.accel = v,
            FltVar::Radius => e.radius = v,
            FltVar::Start(k) => e.interp_start[k] = v,
            FltVar::OrbitAngle => e.orbit_angle = v,
            FltVar::OrbitAv => e.orbit_av = v,
            FltVar::Delta(k) => e.interp_delta[k] = v,
        }
    }

    // Destination read of an in-place int op (`ResolveOperand` 0x41FE10): through the reference, never the
    // getter; anything but a writable int variable reads the instruction's own argument slot (e.g. 10042–10044).
    pub(crate) fn ai_dst(&self, t: &Thread, d: Dst) -> i32 {
        let raw = d.arg.raw.cast_signed();
        match IntVar::from_id(raw).filter(|_| d.arg.var) {
            Some(r) => read_i(self.m, self.e, &t.ctx, &r, self.sys.rank.rank),
            None => raw,
        }
    }

    // Destination read of an in-place float op (`ResolveFloatOperand` 0x420950): 10042–10044 are the pos, not the
    // final pos; anything but a writable float variable reads the argument slot.
    pub(crate) fn af_dst(&self, t: &Thread, d: Dst) -> f32 {
        let lit = f32::from_bits(d.arg.raw);
        match FltVar::from_id(lit as i32).filter(|_| d.arg.var) {
            Some(r) => read_f(self.m, self.e, &t.ctx, &r),
            None => lit,
        }
    }

    // Destination write; anything but a writable variable of the right type writes into the file.
    pub(crate) fn set_i(&mut self, t: &mut Thread, ins: &Ins, d: Dst, v: i32) {
        match IntVar::from_id(d.arg.raw.cast_signed()).filter(|_| d.arg.var) {
            Some(r) => self.write_i(t, r, v),
            None => {
                std::sync::Arc::make_mut(&mut self.m.ecl).set_arg(ins, d.k(), v.cast_unsigned());
            }
        }
    }

    pub(crate) fn set_f(&mut self, t: &mut Thread, ins: &Ins, d: Dst, v: f32) {
        if let Some(r) = FltVar::from_id(f32::from_bits(d.arg.raw) as i32).filter(|_| d.arg.var) {
            self.write_f(t, r, v);
        } else {
            std::sync::Arc::make_mut(&mut self.m.ecl).set_arg(ins, d.k(), v.to_bits());
        }
    }

    // Interpolation targets: float variables, else int variables (truncated).
    pub(crate) fn set_var_any(&mut self, t: &mut Thread, id: i32, v: f32) {
        if let Some(r) = FltVar::from_id(id) {
            self.write_f(t, r, v);
        } else if let Some(r) = IntVar::from_id(id) {
            self.write_i(t, r, v as i32);
        }
    }

    // Op 4 jump: clock = t; ip = this instruction + byte offset.
    pub(crate) fn jump(&mut self, t: &mut Thread, ins: &Ins, time: Arg, to: Arg) -> Flow {
        let time = self.ai(t, time);
        let off = self.ai(t, to);
        t.ctx.clock.set(time);
        t.ctx.ip = ins.off.rel(off);
        Flow::Jumped
    }

    // Opcode switch, one fn per op group; ops outside the table are ignored.
    pub(crate) fn exec(&mut self, t: &mut Thread, ins: &Ins) -> Flow {
        match self.m.ecl.op(ins) {
            Op::Flow(op) => return self.op_flow(t, ins, op),
            Op::Var(op) => self.op_var(t, ins, op),
            Op::Move(op) => self.op_move(t, op),
            Op::Enemy(op) => self.op_enemy(t, op),
            Op::Bullet(op) => self.op_bullet(t, ins, op),
            Op::Laser(op) => self.op_laser(t, ins, op),
            Op::Boss(op) => return self.op_boss(t, ins, op),
            Op::Unknown(_) => {}
        }
        Flow::Next
    }
}

// `ease` table of 05 (shared with ANM interpolation), mode from the script.
pub(crate) fn ease(mode: i32, t: f32) -> f32 {
    spriteengine::ease(lo8(mode), t)
}

// ECL file format: header, subs, timelines, instruction signatures (07 §2, §7).

#[derive(Debug, thiserror::Error)]
pub enum EclError {
    #[error("not an ECL file")]
    NotEcl,
    #[error("timeline {0}: bad offset {1:#x}")]
    BadTimeline(usize, usize),
    #[error("sub table truncated")]
    SubTableTruncated,
    #[error("sub {0}: bad offset {1:#x}")]
    BadSub(usize, u32),
}

pub type EclResult<T> = std::result::Result<T, EclError>;

// Header dword 0x00: checked, load fails otherwise.
pub const MAGIC: u32 = 0x800;
// Sub instruction header: time, opcode, size, unused byte, rank mask, var mask.
pub const SUB_HEADER: usize = 12;

#[derive(Clone)]
pub struct EnemyScripts {
    pub data: Vec<u8>,
    // Sub offsets from file start (table at 0x48).
    pub subs: Vec<usize>,
    // The `ntl` timelines that are run (the extra last entry is never run).
    pub timelines: Vec<usize>,
}

// Byte offset of an instruction from the file start (the loader's relocated pointers, kept file-relative).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EclOff(pub u32);

impl EclOff {
    pub const fn idx(self) -> usize {
        self.0 as usize
    }

    // Jump target `this instruction + signed byte offset` (op 4); a negative sum wraps like the original's
    // pointer add and is never a valid offset.
    pub fn rel(self, d: i32) -> usize {
        (i64::from(self.0) + i64::from(d)).cast_unsigned() as usize
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ins {
    pub off: EclOff,
    // +0: runs when the context clock == time exactly (07 §5.3).
    pub time: i32,
    // +4: −1 = end-of-sub marker.
    pub op: i16,
    pub size: usize,
    // +9 rank mask (07 §2.3).
    pub rank: u8,
    // +10: bit k = argument k is a variable id (07 §6); bullet/laser blocks use their own bits (07 §9).
    pub mask: u16,
}

// Timeline instruction: +0 time (< 0 end), +4 op, +6 u8 size, +7 u8 rank mask.
#[derive(Clone, Copy, Debug)]
pub struct TlIns {
    pub off: EclOff,
    pub time: i32,
    pub op: i16,
    pub size: usize,
    pub rank: u8,
}

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

fn i16_at(d: &[u8], o: usize) -> Option<i16> {
    Some(i16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?))
}

// i16 count clamped to `lo..=hi` (header counts).
fn count(v: i16, lo: i16, hi: i16) -> usize {
    usize::from(v.clamp(lo, hi).cast_unsigned())
}

// Loader 0x418330: offsets stay file-relative instead of being relocated to pointers.
pub fn parse(data: Vec<u8>) -> EclResult<EnemyScripts> {
    if data.len() < 0x48 || u32_at(&data, 0) != Some(MAGIC) {
        return Err(EclError::NotEcl);
    }
    let nsubs = count(i16_at(&data, 4).unwrap_or(0), 0, i16::MAX);
    let ntl = count(i16_at(&data, 6).unwrap_or(0), 0, 16);
    let mut timelines = Vec::new();
    for k in 0..ntl {
        let o = u32_at(&data, 8 + 4 * k).unwrap_or(0) as usize;
        if o == 0 || o >= data.len() {
            return Err(EclError::BadTimeline(k, o));
        }
        timelines.push(o);
    }
    let mut subs = Vec::new();
    for k in 0..nsubs {
        let Some(o) = u32_at(&data, 0x48 + 4 * k) else {
            return Err(EclError::SubTableTruncated);
        };
        if o as usize >= data.len() {
            return Err(EclError::BadSub(k, o));
        }
        subs.push(o as usize);
    }
    Ok(EnemyScripts {
        data,
        subs,
        timelines,
    })
}

impl EnemyScripts {
    pub fn ins(&self, off: usize) -> Option<Ins> {
        let d = &self.data;
        // A negative i16 size sign-extends (huge), as the original's pointer add would run off the file.
        let size = isize::from(i16_at(d, off + 6)?).cast_unsigned();
        Some(Ins {
            off: EclOff(u32::try_from(off).ok()?),
            time: u32_at(d, off)?.cast_signed(),
            op: i16_at(d, off + 4)?,
            size: size.max(SUB_HEADER),
            rank: *d.get(off + 9)?,
            mask: u16::from_le_bytes(d.get(off + 10..off + 12)?.try_into().ok()?),
        })
    }

    pub fn arg(&self, ins: &Ins, k: usize) -> u32 {
        u32_at(&self.data, ins.off.idx() + SUB_HEADER + 4 * k).unwrap_or(0)
    }

    // Literal destinations write into the loaded file (shared by every enemy running the instruction, 07 §6).
    pub fn set_arg(&mut self, ins: &Ins, k: usize, v: u32) {
        let o = ins.off.idx() + SUB_HEADER + 4 * k;
        if o + 4 <= ins.off.idx() + ins.size
            && let Some(b) = self.data.get_mut(o..o + 4)
        {
            b.copy_from_slice(&v.to_le_bytes());
        }
    }

    pub fn bytes(&self, ins: &Ins) -> &[u8] {
        let o = ins.off.idx();
        &self.data[o..(o + ins.size).min(self.data.len())]
    }

    // The instruction's opcode with its arguments, decoded from the current file bytes.
    pub fn op(&self, ins: &Ins) -> Op {
        Op::decode(ins, &self.data)
    }

    pub fn tl_ins(&self, off: usize) -> Option<TlIns> {
        let d = &self.data;
        Some(TlIns {
            off: EclOff(u32::try_from(off).ok()?),
            time: u32_at(d, off)?.cast_signed(),
            op: i16_at(d, off + 4)?,
            size: usize::from(*d.get(off + 6)?).max(8),
            rank: *d.get(off + 7)?,
        })
    }

    pub fn tl_arg(&self, ins: &TlIns, k: usize) -> u32 {
        u32_at(&self.data, ins.off.idx() + 8 + 4 * k).unwrap_or(0)
    }

    pub fn sub_start(&self, sub: i32) -> Option<usize> {
        usize::try_from(sub)
            .ok()
            .and_then(|s| self.subs.get(s).copied())
    }
}

// --- opcodes (names are the table's mnemonics) ---

// Argument dword k with its var-mask bit: a literal, or a variable id when `var` (07 §6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arg {
    pub raw: u32,
    pub var: bool,
}

// Destination argument (letters V/W): a writable variable, else the dword in the file at `slot` (07 §6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dst {
    pub slot: u8,
    pub arg: Arg,
}

impl Dst {
    pub fn k(self) -> usize {
        usize::from(self.slot)
    }
}

// Ops 10–29: the op number's last digit (10–14 / 20–24, 15–19 / 25–29).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

impl Arith {
    fn from_digit(d: i16) -> Self {
        match d {
            0 => Self::Add,
            1 => Self::Sub,
            2 => Self::Mul,
            3 => Self::Div,
            _ => Self::Mod,
        }
    }
}

// Ops 40–51: ije ijne ijl ijle ijg ijge, int / float pairs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

// Ops 90–94 (07 §10.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnKind {
    // 90 child: at (x, y, 0).
    Child,
    // 91 child_rel: final pos + (x, y).
    ChildRel,
    // 92 child_follow: at (x, y, 0), follows the parent.
    ChildFollow,
    // 93 spawn: at (x, y, z), not chained.
    Spawn,
    // 94 spawn_rel: pos + (x, y, z), not chained.
    SpawnRel,
}

impl SpawnKind {
    // Ops 90–92 chain the child to the spawner.
    pub fn chained(self) -> bool {
        matches!(self, Self::Child | Self::ChildRel | Self::ChildFollow)
    }
}

// Control flow, calls, threads, interrupts, natives (07 §5.2–§5.5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlowOp {
    // 0, 3, 84, 85.
    Nop,
    // 1.
    Delete,
    // 2.
    Wait(Arg),
    // 4.
    Jump {
        time: Arg,
        to: Arg,
    },
    // 5.
    Loop {
        time: Arg,
        to: Arg,
        counter: Dst,
    },
    // 40–51.
    JumpIf {
        cmp: Cmp,
        float: bool,
        a: Arg,
        b: Arg,
        time: Arg,
        to: Arg,
    },
    // 52.
    Call {
        sub: Arg,
    },
    // 53.
    Return,
    // 88.
    CallBoss {
        slot: Arg,
        sub: Arg,
    },
    // 89.
    InterruptBoss {
        slot: Arg,
        k: Arg,
    },
    // 125.
    InterruptNow(Arg),
    // 126.
    SetInterrupt {
        sub: Arg,
        k: Arg,
    },
    // 135.
    Thread {
        k: Arg,
        sub: Arg,
    },
    // 136.
    Native {
        n: Arg,
        arg: Arg,
    },
    // 137.
    NativeCb {
        n: Arg,
        arg: Arg,
    },
    // 146.
    TimeAdd(Arg),
}

// Variable ops (07 §5.6, §6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VarOp {
    // 6 / 7.
    ISet {
        dst: Dst,
        v: Arg,
    },
    FSet {
        dst: Dst,
        v: Arg,
    },
    // 8 / 9.
    IRandSign {
        dst: Dst,
        v: Arg,
    },
    FRandSign {
        dst: Dst,
        v: Arg,
    },
    // 10–14 / 15–19: dst op= rhs.
    IArith {
        kind: Arith,
        dst: Dst,
        rhs: Arg,
    },
    FArith {
        kind: Arith,
        dst: Dst,
        rhs: Arg,
    },
    // 20–24 / 25–29: dst = a op b.
    IArith3 {
        kind: Arith,
        dst: Dst,
        a: Arg,
        b: Arg,
    },
    FArith3 {
        kind: Arith,
        dst: Dst,
        a: Arg,
        b: Arg,
    },
    // 30 / 31.
    Inc(Dst),
    Dec(Dst),
    // 32 / 33.
    FSin {
        dst: Dst,
        a: Arg,
    },
    FCos {
        dst: Dst,
        a: Arg,
    },
    // 34 / 39.
    FAtan2 {
        dst: Dst,
        x1: Arg,
        y1: Arg,
        x2: Arg,
        y2: Arg,
    },
    FDist {
        dst: Dst,
        x1: Arg,
        y1: Arg,
        x2: Arg,
        y2: Arg,
    },
    // 35.
    FLerp {
        dst: Dst,
        b: Arg,
        c: Arg,
        d: Arg,
    },
    // 36: the target id is the raw f32 word 0 (07 §5.6).
    Interp {
        target_bits: u32,
        dur: Arg,
        func: Arg,
        mode: Arg,
        abcd: [Arg; 4],
    },
    // 37.
    NormAngle(Dst),
    // 38 / 166.
    Polar {
        x: Dst,
        y: Dst,
        ang: Arg,
        r: Arg,
    },
    PolarYs {
        x: Dst,
        y: Dst,
        ang: Arg,
        r: Arg,
    },
    // 86 / 87.
    IGetBoss {
        dst: Dst,
        var: Arg,
        slot: Arg,
    },
    FGetBoss {
        dst: Dst,
        var: Arg,
        slot: Arg,
    },
    // 169.
    RandAwayAngle(Dst),
}

// Movement (07 §8).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MoveOp {
    SetPos {
        x: Arg,
        y: Arg,
    },
    MoveTo {
        dur: Arg,
        ease: Arg,
        x: Arg,
        y: Arg,
    },
    SetDir {
        ang: Arg,
        spd: Arg,
    },
    MoveDir {
        dur: Arg,
        ease: Arg,
        ang: Arg,
        spd: Arg,
    },
    // 67 / 178.
    MoveRand {
        dur: Arg,
        ease: Arg,
        spd: Arg,
    },
    MoveRand2 {
        dur: Arg,
        ease: Arg,
        spd: Arg,
    },
    SetDirAim {
        off: Arg,
        spd: Arg,
    },
    MoveDirAim {
        dur: Arg,
        ease: Arg,
        off: Arg,
        spd: Arg,
    },
    SetAngVel(Arg),
    SetAccel(Arg),
    Orbit {
        dur: Arg,
        cx: Arg,
        cy: Arg,
        a: Arg,
        av: Arg,
        r: Arg,
        rv: Arg,
    },
    OrbitHere {
        dur: Arg,
        a: Arg,
        av: Arg,
        rv: Arg,
    },
    OrbitVel {
        dur: Arg,
        av: Arg,
        rv: Arg,
    },
    ClampRect([Arg; 4]),
    ClampOff,
    Hitbox {
        w: Arg,
        h: Arg,
    },
    Shotbox {
        w: Arg,
        h: Arg,
    },
    NofireRadius(Arg),
}

// Enemy state: ANM scripts, flags, children, items, effects, HUD requests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EnemyOp {
    // 54 / 58 (`stg`: stgNenm.anm, flags B bit 2).
    Anm {
        script: Arg,
        stg: bool,
    },
    // 55 / 59.
    AnmDir {
        base: Arg,
        stg: bool,
    },
    // 56 / 60.
    AnmDir6 {
        scripts: [Arg; 6],
        stg: bool,
    },
    // 57 / 61.
    SubAnm {
        vm: Arg,
        script: Arg,
        stg: bool,
    },
    // 62.
    AnmReplay,
    // 79 / 80 / 81.
    FlagsSet(Arg),
    FlagsOff(Arg),
    FlagsOn(Arg),
    // 83.
    FlagB1(Arg),
    // 90–94.
    Spawn {
        kind: SpawnKind,
        sub: Arg,
        x: Arg,
        y: Arg,
        z: Option<Arg>,
        life: Arg,
        item: Arg,
        score: Arg,
    },
    // 124.
    Sfx(Arg),
    // 128: words 1–4 raw (mask ignored, word 0 unused).
    Effect13 {
        axis: [f32; 3],
        radius: f32,
    },
    // 138: raw word.
    SetBytes(u32),
    // 139 / 140.
    Effect {
        id: Arg,
        n: Arg,
        colour: Arg,
    },
    EffectDir {
        id: Arg,
        n: Arg,
        colour: Arg,
        param: [Arg; 3],
    },
    // 141 / 142 / 168 / 143 / 144.
    Item(Arg),
    ItemBurst(Arg),
    ItemBurst1(Arg),
    SetItem(Arg),
    ExtraItems {
        point: Arg,
        power: Arg,
    },
    // 145 / 151 / 156: raw words, low byte tested.
    FlagA25(u32),
    NoStack(u32),
    FlagA7(u32),
    // 147 / 148 / 149.
    StdSection(Arg),
    Hud148(Arg),
    AnmInterrupt(Arg),
    // 150: raw words.
    SubAnmInterrupt {
        vm: u32,
        n: u32,
    },
    // 157: word 0 raw.
    Trail {
        flags: u32,
        n: Arg,
        a: Arg,
        b: Arg,
    },
    // 159 / 160 / 163 / 165.
    DrawLayer(Arg),
    DmgTimer(Arg),
    GF54cec(Arg),
    AnmRotZ(Arg),
    // 173 / 182 / 183.
    FlagA30(Arg),
    FlagB8(Arg),
    FlagA31(Arg),
    // 174 / 175 / 177.
    Aura(Arg),
    SpawnDisable(Arg),
    SetHudLife(Arg),
    // 179 / 180 / 181.
    NightClockShow,
    NightClockHide,
    Extend181,
}

// Bullets (07 §9.1–§9.3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BulletOp {
    // 96–104: the block is the instruction itself (`BulletBlock`).
    Bullets,
    // 105 / 106.
    Autofire {
        n: Arg,
        rand: bool,
    },
    // 107 / 108.
    AutofireStore(bool),
    // 109.
    FireStored,
    // 110.
    ShotOffset {
        x: Arg,
        y: Arg,
    },
    // 111.
    BulletEx {
        k: Arg,
        a: Arg,
        b: Arg,
        c: Arg,
        d: Arg,
        e: Arg,
        f: Arg,
    },
    // 112 / 162.
    CancelBullets,
    CancelAll,
    // 113.
    BulletSfx {
        id: Arg,
        x: Arg,
    },
    // 152.
    RankParams {
        speed: [Arg; 2],
        counts: [Arg; 4],
    },
    // 161.
    CancelRadius(Arg),
}

// Lasers (07 §9.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LaserOp {
    // 114 / 115: the block is the instruction itself (`LaserBlock`); 114 = fixed.
    Laser { fixed: bool },
    LaserSlot(Arg),
    // 117 / 118 / 167.
    LaserRotate { k: Arg, a: Arg },
    LaserAim { k: Arg, a: Arg },
    LaserSetAngle { k: Arg, a: Arg },
    LaserOffset { k: Arg, off: [Arg; 3] },
    LaserAlive(Arg),
    LaserCancel(Arg),
    // 154.
    LaserClear,
    // 170: word 1 is read as a float and its raw low byte stored.
    LaserHideEmitter { k: Arg, a: Arg },
    // 171 / 172.
    LaserMaxLen { k: Arg, a: Arg },
    LaserLen { k: Arg, tail: Arg, head: Arg },
}

// Boss, spell card, death and timeout (07 §10–§11).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BossOp {
    KillAll,
    // 122: the block is the instruction itself (`SpellBlock`).
    Spellcard,
    SpellcardEnd,
    Boss(Arg),
    // 129 / 130: raw words.
    DeathMode(u32),
    DeathSub(u32),
    SetLife(Arg),
    SetTimer(Arg),
    LifeThreshold { k: Arg, life: Arg, sub: Arg },
    Timeout { frames: Arg, sub: Arg },
    TimeoutSubFromDeath,
    // 155: raw word.
    FixedBonus(u32),
    HpMarker { k: Arg, a: Arg, b: Arg, c: Arg },
    SpellMode(Arg),
    LastSpell,
    SpellEx(Arg),
}

// One decoded sub instruction. `Unknown` = an op outside the table: ignored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Flow(FlowOp),
    Var(VarOp),
    Move(MoveOp),
    Enemy(EnemyOp),
    Bullet(BulletOp),
    Laser(LaserOp),
    Boss(BossOp),
    Unknown(i16),
}

// Argument reader over the whole file (`EnemyScripts::arg`: reads are not bounded by the instruction size).
struct Rd<'a> {
    d: &'a [u8],
    ins: &'a Ins,
}

impl Rd<'_> {
    fn raw(&self, k: usize) -> u32 {
        u32_at(self.d, self.ins.off.idx() + SUB_HEADER + 4 * k).unwrap_or(0)
    }

    fn a(&self, k: usize) -> Arg {
        Arg {
            raw: self.raw(k),
            var: self.ins.mask & (1 << k) != 0,
        }
    }

    fn dst(&self, k: u8) -> Dst {
        Dst {
            slot: k,
            arg: self.a(usize::from(k)),
        }
    }

    fn arr<const N: usize>(&self, from: usize) -> [Arg; N] {
        std::array::from_fn(|k| self.a(from + k))
    }
}

impl Op {
    // Decoded from the current bytes each time the instruction runs: the file stays writable (07 §6 literal
    // destinations).
    pub fn decode(ins: &Ins, data: &[u8]) -> Self {
        let r = Rd { d: data, ins };
        let op = ins.op;
        // One switch on the opcode picks the group, then the group's own switch.
        match op {
            0..=5 | 40..=53 | 84 | 85 | 88 | 89 | 125 | 126 | 135..=137 | 146 => {
                FlowOp::decode(op, &r).map(Op::Flow)
            }
            6..=39 | 86 | 87 | 166 | 169 => VarOp::decode(op, &r).map(Op::Var),
            63..=78 | 82 | 178 => MoveOp::decode(op, &r).map(Op::Move),
            96..=113 | 152 | 161 | 162 => BulletOp::decode(op, &r).map(Op::Bullet),
            114..=121 | 154 | 167 | 170..=172 => LaserOp::decode(op, &r).map(Op::Laser),
            95 | 122 | 123 | 127 | 129..=134 | 153 | 155 | 158 | 164 | 176 | 184 => {
                BossOp::decode(op, &r).map(Op::Boss)
            }
            _ => EnemyOp::decode(op, &r).map(Op::Enemy),
        }
        .unwrap_or(Op::Unknown(op))
    }
}

impl FlowOp {
    fn decode(op: i16, r: &Rd) -> Option<Self> {
        Some(match op {
            0 | 3 | 84 | 85 => Self::Nop,
            1 => Self::Delete,
            2 => Self::Wait(r.a(0)),
            4 => Self::Jump {
                time: r.a(0),
                to: r.a(1),
            },
            5 => Self::Loop {
                time: r.a(0),
                to: r.a(1),
                counter: r.dst(2),
            },
            40..=51 => Self::JumpIf {
                cmp: match (op - 40) / 2 {
                    0 => Cmp::Eq,
                    1 => Cmp::Ne,
                    2 => Cmp::Lt,
                    3 => Cmp::Le,
                    4 => Cmp::Gt,
                    _ => Cmp::Ge,
                },
                float: op % 2 != 0,
                a: r.a(0),
                b: r.a(1),
                time: r.a(2),
                to: r.a(3),
            },
            52 => Self::Call { sub: r.a(0) },
            53 => Self::Return,
            88 => Self::CallBoss {
                slot: r.a(0),
                sub: r.a(1),
            },
            89 => Self::InterruptBoss {
                slot: r.a(0),
                k: r.a(1),
            },
            125 => Self::InterruptNow(r.a(0)),
            126 => Self::SetInterrupt {
                sub: r.a(0),
                k: r.a(1),
            },
            135 => Self::Thread {
                k: r.a(0),
                sub: r.a(1),
            },
            136 => Self::Native {
                n: r.a(0),
                arg: r.a(1),
            },
            137 => Self::NativeCb {
                n: r.a(0),
                arg: r.a(1),
            },
            146 => Self::TimeAdd(r.a(0)),
            _ => return None,
        })
    }
}

impl VarOp {
    fn decode(op: i16, r: &Rd) -> Option<Self> {
        let d0 = r.dst(0);
        Some(match op {
            6 => Self::ISet { dst: d0, v: r.a(1) },
            7 => Self::FSet { dst: d0, v: r.a(1) },
            8 => Self::IRandSign { dst: d0, v: r.a(1) },
            9 => Self::FRandSign { dst: d0, v: r.a(1) },
            10..=14 => Self::IArith {
                kind: Arith::from_digit(op % 10),
                dst: d0,
                rhs: r.a(1),
            },
            15..=19 => Self::FArith {
                kind: Arith::from_digit((op - 15) % 10),
                dst: d0,
                rhs: r.a(1),
            },
            20..=24 => Self::IArith3 {
                kind: Arith::from_digit(op % 10),
                dst: d0,
                a: r.a(1),
                b: r.a(2),
            },
            25..=29 => Self::FArith3 {
                kind: Arith::from_digit((op - 15) % 10),
                dst: d0,
                a: r.a(1),
                b: r.a(2),
            },
            30 => Self::Inc(d0),
            31 => Self::Dec(d0),
            32 => Self::FSin { dst: d0, a: r.a(1) },
            33 => Self::FCos { dst: d0, a: r.a(1) },
            34 | 39 => {
                let [x1, y1, x2, y2] = r.arr(1);
                if op == 34 {
                    Self::FAtan2 {
                        dst: d0,
                        x1,
                        y1,
                        x2,
                        y2,
                    }
                } else {
                    Self::FDist {
                        dst: d0,
                        x1,
                        y1,
                        x2,
                        y2,
                    }
                }
            }
            35 => Self::FLerp {
                dst: d0,
                b: r.a(1),
                c: r.a(2),
                d: r.a(3),
            },
            36 => Self::Interp {
                target_bits: r.raw(0),
                dur: r.a(1),
                func: r.a(2),
                mode: r.a(3),
                abcd: r.arr(4),
            },
            37 => Self::NormAngle(d0),
            38 => Self::Polar {
                x: d0,
                y: r.dst(1),
                ang: r.a(2),
                r: r.a(3),
            },
            166 => Self::PolarYs {
                x: d0,
                y: r.dst(1),
                ang: r.a(2),
                r: r.a(3),
            },
            86 => Self::IGetBoss {
                dst: d0,
                var: r.a(1),
                slot: r.a(2),
            },
            87 => Self::FGetBoss {
                dst: d0,
                var: r.a(1),
                slot: r.a(2),
            },
            169 => Self::RandAwayAngle(d0),
            _ => return None,
        })
    }
}

impl MoveOp {
    fn decode(op: i16, r: &Rd) -> Option<Self> {
        Some(match op {
            63 => Self::SetPos {
                x: r.a(0),
                y: r.a(1),
            },
            64 => Self::MoveTo {
                dur: r.a(0),
                ease: r.a(1),
                x: r.a(2),
                y: r.a(3),
            },
            65 => Self::SetDir {
                ang: r.a(0),
                spd: r.a(1),
            },
            66 => Self::MoveDir {
                dur: r.a(0),
                ease: r.a(1),
                ang: r.a(2),
                spd: r.a(3),
            },
            67 => Self::MoveRand {
                dur: r.a(0),
                ease: r.a(1),
                spd: r.a(2),
            },
            178 => Self::MoveRand2 {
                dur: r.a(0),
                ease: r.a(1),
                spd: r.a(2),
            },
            68 => Self::SetDirAim {
                off: r.a(0),
                spd: r.a(1),
            },
            69 => Self::MoveDirAim {
                dur: r.a(0),
                ease: r.a(1),
                off: r.a(2),
                spd: r.a(3),
            },
            70 => Self::SetAngVel(r.a(0)),
            71 => Self::SetAccel(r.a(0)),
            72 => Self::Orbit {
                dur: r.a(0),
                cx: r.a(1),
                cy: r.a(2),
                a: r.a(3),
                av: r.a(4),
                r: r.a(5),
                rv: r.a(6),
            },
            73 => Self::OrbitHere {
                dur: r.a(0),
                a: r.a(1),
                av: r.a(2),
                rv: r.a(3),
            },
            74 => Self::OrbitVel {
                dur: r.a(0),
                av: r.a(1),
                rv: r.a(2),
            },
            75 => Self::ClampRect(r.arr(0)),
            76 => Self::ClampOff,
            77 => Self::Hitbox {
                w: r.a(0),
                h: r.a(1),
            },
            78 => Self::Shotbox {
                w: r.a(0),
                h: r.a(1),
            },
            82 => Self::NofireRadius(r.a(0)),
            _ => return None,
        })
    }
}

impl EnemyOp {
    fn decode(op: i16, r: &Rd) -> Option<Self> {
        let a0 = r.a(0);
        Some(match op {
            54 | 58 => Self::Anm {
                script: a0,
                stg: op == 58,
            },
            55 | 59 => Self::AnmDir {
                base: a0,
                stg: op == 59,
            },
            56 | 60 => Self::AnmDir6 {
                scripts: r.arr(0),
                stg: op == 60,
            },
            57 | 61 => Self::SubAnm {
                vm: a0,
                script: r.a(1),
                stg: op == 61,
            },
            62 => Self::AnmReplay,
            79 => Self::FlagsSet(a0),
            80 => Self::FlagsOff(a0),
            81 => Self::FlagsOn(a0),
            83 => Self::FlagB1(a0),
            90..=94 => {
                let (kind, z) = match op {
                    90 => (SpawnKind::Child, None),
                    91 => (SpawnKind::ChildRel, None),
                    92 => (SpawnKind::ChildFollow, None),
                    93 => (SpawnKind::Spawn, Some(r.a(3))),
                    _ => (SpawnKind::SpawnRel, Some(r.a(3))),
                };
                let base = if z.is_some() { 4 } else { 3 };
                Self::Spawn {
                    kind,
                    sub: a0,
                    x: r.a(1),
                    y: r.a(2),
                    z,
                    life: r.a(base),
                    item: r.a(base + 1),
                    score: r.a(base + 2),
                }
            }
            124 => Self::Sfx(a0),
            128 => Self::Effect13 {
                axis: [1, 2, 3].map(|k| f32::from_bits(r.raw(k))),
                radius: f32::from_bits(r.raw(4)),
            },
            138 => Self::SetBytes(a0.raw),
            139 => Self::Effect {
                id: a0,
                n: r.a(1),
                colour: r.a(2),
            },
            140 => Self::EffectDir {
                id: a0,
                n: r.a(1),
                colour: r.a(2),
                param: r.arr(3),
            },
            141 => Self::Item(a0),
            142 => Self::ItemBurst(a0),
            168 => Self::ItemBurst1(a0),
            143 => Self::SetItem(a0),
            144 => Self::ExtraItems {
                point: a0,
                power: r.a(1),
            },
            145 => Self::FlagA25(a0.raw),
            151 => Self::NoStack(a0.raw),
            156 => Self::FlagA7(a0.raw),
            147 => Self::StdSection(a0),
            148 => Self::Hud148(a0),
            149 => Self::AnmInterrupt(a0),
            150 => Self::SubAnmInterrupt {
                vm: a0.raw,
                n: r.raw(1),
            },
            157 => Self::Trail {
                flags: a0.raw,
                n: r.a(1),
                a: r.a(2),
                b: r.a(3),
            },
            159 => Self::DrawLayer(a0),
            160 => Self::DmgTimer(a0),
            163 => Self::GF54cec(a0),
            165 => Self::AnmRotZ(a0),
            173 => Self::FlagA30(a0),
            182 => Self::FlagB8(a0),
            183 => Self::FlagA31(a0),
            174 => Self::Aura(a0),
            175 => Self::SpawnDisable(a0),
            177 => Self::SetHudLife(a0),
            179 => Self::NightClockShow,
            180 => Self::NightClockHide,
            181 => Self::Extend181,
            _ => return None,
        })
    }
}

impl BulletOp {
    fn decode(op: i16, r: &Rd) -> Option<Self> {
        Some(match op {
            96..=104 => Self::Bullets,
            105 | 106 => Self::Autofire {
                n: r.a(0),
                rand: op == 106,
            },
            107 => Self::AutofireStore(true),
            108 => Self::AutofireStore(false),
            109 => Self::FireStored,
            110 => Self::ShotOffset {
                x: r.a(0),
                y: r.a(1),
            },
            111 => {
                let [k, a, b, c, d, e, f] = r.arr(0);
                Self::BulletEx {
                    k,
                    a,
                    b,
                    c,
                    d,
                    e,
                    f,
                }
            }
            112 => Self::CancelBullets,
            162 => Self::CancelAll,
            113 => Self::BulletSfx {
                id: r.a(0),
                x: r.a(1),
            },
            152 => Self::RankParams {
                speed: r.arr(0),
                counts: r.arr(2),
            },
            161 => Self::CancelRadius(r.a(0)),
            _ => return None,
        })
    }
}

impl LaserOp {
    fn decode(op: i16, r: &Rd) -> Option<Self> {
        let (k, a) = (r.a(0), r.a(1));
        Some(match op {
            114 | 115 => Self::Laser { fixed: op == 114 },
            116 => Self::LaserSlot(k),
            117 => Self::LaserRotate { k, a },
            118 => Self::LaserAim { k, a },
            167 => Self::LaserSetAngle { k, a },
            119 => Self::LaserOffset { k, off: r.arr(1) },
            120 => Self::LaserAlive(k),
            121 => Self::LaserCancel(k),
            154 => Self::LaserClear,
            170 => Self::LaserHideEmitter { k, a },
            171 => Self::LaserMaxLen { k, a },
            172 => Self::LaserLen {
                k,
                tail: a,
                head: r.a(2),
            },
            _ => return None,
        })
    }
}

impl BossOp {
    fn decode(op: i16, r: &Rd) -> Option<Self> {
        let a0 = r.a(0);
        Some(match op {
            95 => Self::KillAll,
            122 => Self::Spellcard,
            123 => Self::SpellcardEnd,
            127 => Self::Boss(a0),
            129 => Self::DeathMode(a0.raw),
            130 => Self::DeathSub(a0.raw),
            131 => Self::SetLife(a0),
            132 => Self::SetTimer(a0),
            133 => Self::LifeThreshold {
                k: a0,
                life: r.a(1),
                sub: r.a(2),
            },
            134 => Self::Timeout {
                frames: a0,
                sub: r.a(1),
            },
            153 => Self::TimeoutSubFromDeath,
            155 => Self::FixedBonus(a0.raw),
            158 => Self::HpMarker {
                k: a0,
                a: r.a(1),
                b: r.a(2),
                c: r.a(3),
            },
            164 => Self::SpellMode(a0),
            176 => Self::LastSpell,
            184 => Self::SpellEx(a0),
            _ => return None,
        })
    }
}

// --- instruction blocks (bounded by the instruction's own bytes, `EnemyScripts::bytes`) ---

fn blk_u32(b: &[u8], o: usize) -> u32 {
    u32_at(b, o).unwrap_or(0)
}

fn blk_i16(b: &[u8], o: usize) -> i16 {
    i16_at(b, o).unwrap_or(0)
}

fn blk_f32(b: &[u8], o: usize) -> f32 {
    f32::from_bits(blk_u32(b, o))
}

fn blk_mask(b: &[u8]) -> u16 {
    i16_at(b, 10).unwrap_or(0).cast_unsigned()
}

// Bullet block, ops 96–104 (07 §9.1, 44 bytes): raw fields; mask bit k = field k is a variable id.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BulletBlock {
    // +0x04 opcode (aim mode = op − 96).
    pub op: i16,
    pub mask: u16,
    // +0x0C / +0x0E (mask bits 0 / 1).
    pub kind: i16,
    pub colour: i16,
    // +0x10 / +0x14 (bits 2 / 3).
    pub count1: i32,
    pub count2: i32,
    // +0x18 / +0x1C (bits 4 / 5).
    pub speed1: f32,
    pub speed2: f32,
    // +0x20 / +0x24 (bits 6 / 7).
    pub angle1: f32,
    pub angle2: f32,
    // +0x28, never a variable.
    pub flags: u32,
}

impl BulletBlock {
    pub fn parse(b: &[u8]) -> Self {
        Self {
            op: blk_i16(b, 4),
            mask: blk_mask(b),
            kind: blk_i16(b, 0x0C),
            colour: blk_i16(b, 0x0E),
            count1: blk_u32(b, 0x10).cast_signed(),
            count2: blk_u32(b, 0x14).cast_signed(),
            speed1: blk_f32(b, 0x18),
            speed2: blk_f32(b, 0x1C),
            angle1: blk_f32(b, 0x20),
            angle2: blk_f32(b, 0x24),
            flags: blk_u32(b, 0x28),
        }
    }

    pub fn var(&self, k: u32) -> bool {
        self.mask & (1 << k) != 0
    }
}

// Laser block, ops 114/115 (07 §9.4, 64 bytes); mask bits 0–10 cover +0x0C…+0x30, +0x34…+0x3C are raw.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LaserBlock {
    pub mask: u16,
    pub kind: i16,
    pub colour: i16,
    pub angle: f32,
    pub speed: f32,
    pub tail: f32,
    pub head: f32,
    pub max_len: f32,
    pub width: f32,
    pub startup: i32,
    pub duration: i32,
    pub fade: i32,
    pub hit_start: i32,
    pub fade_hit: i32,
    pub flags: u32,
}

impl LaserBlock {
    pub fn parse(b: &[u8]) -> Self {
        Self {
            mask: blk_mask(b),
            kind: blk_i16(b, 0x0C),
            colour: blk_i16(b, 0x0E),
            angle: blk_f32(b, 0x10),
            speed: blk_f32(b, 0x14),
            tail: blk_f32(b, 0x18),
            head: blk_f32(b, 0x1C),
            max_len: blk_f32(b, 0x20),
            width: blk_f32(b, 0x24),
            startup: blk_u32(b, 0x28).cast_signed(),
            duration: blk_u32(b, 0x2C).cast_signed(),
            fade: blk_u32(b, 0x30).cast_signed(),
            hit_start: blk_u32(b, 0x34).cast_signed(),
            fade_hit: blk_u32(b, 0x38).cast_signed(),
            flags: blk_u32(b, 0x3C),
        }
    }

    pub fn var(&self, k: u32) -> bool {
        self.mask & (1 << k) != 0
    }
}

// Spell block, op 122 (07 §11, 244 bytes): strings XOR-decoded and cut at the first NUL.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpellBlock {
    pub face: i16,
    pub id: i16,
    pub bonus: u32,
    pub name: Vec<u8>,
    pub owner: Vec<u8>,
    pub comment: [Vec<u8>; 2],
}

impl SpellBlock {
    pub fn parse(b: &[u8]) -> Self {
        let dec = |o: usize, n: usize, key: u8| -> Vec<u8> {
            let s: Vec<u8> = b
                .get(o..o + n)
                .unwrap_or(&[])
                .iter()
                .map(|c| c ^ key)
                .collect();
            let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
            s[..end].to_vec()
        };
        Self {
            face: blk_i16(b, 0x0C),
            id: blk_i16(b, 0x0E),
            bonus: blk_u32(b, 0x10),
            name: dec(0x14, 48, 0xAA),
            owner: dec(0x44, 48, 0xBB),
            comment: [dec(0x74, 64, 0xDD), dec(0xB4, 64, 0xEE)],
        }
    }
}

// Argument letters: i int, f float, V/W int/float destination, T time, O offset, S sub, r raw;
// B bullet block (8 dwords, 07 §9.1), L laser block (13, §9.4), C spell block (58, §11).
pub fn signature(op: i16) -> Option<&'static str> {
    Some(match op {
        0 | 1 | 53 | 62 | 76 | 84 | 85 | 95 | 107 | 108 | 109 | 112 | 123 | 153 | 154 | 162
        | 179 | 180 | 181 => "",
        2
        | 3
        | 54
        | 55
        | 58
        | 59
        | 79..=81
        | 83
        | 105
        | 106
        | 116
        | 120
        | 121
        | 124
        | 125
        | 127
        | 131
        | 132
        | 141..=143
        | 146..=149
        | 159
        | 160
        | 163
        | 168
        | 173..=177
        | 182..=184 => "i",
        4 => "TO",
        5 => "TOV",
        6 | 8 | 10..=14 => "Vi",
        7 | 9 | 15..=19 | 32 | 33 => "Wf",
        20..=24 | 86 => "Vii",
        25..=29 => "Wff",
        30 | 31 => "V",
        34 | 39 => "Wffff",
        35 => "Wfff",
        36 => "riiiffff",
        37 | 169 => "W",
        38 | 166 => "WWff",
        40..=51 if op % 2 == 0 => "iiTO",
        40..=51 => "ffTO",
        52 => "S",
        56 | 60 => "iiiiii",
        57 | 61 | 89 | 113 | 136 | 137 | 144 | 170 => "ii",
        63 | 65 | 68 | 77 | 78 | 110 => "ff",
        64 | 66 | 69 => "iiff",
        67 | 178 => "iif",
        70 | 71 | 82 | 161 | 165 => "f",
        72 => "iffffff",
        73 | 119 | 164 => "ifff",
        74 | 172 => "iff",
        75 => "ffff",
        87 => "Wii",
        90..=92 => "Sffiii",
        93 | 94 => "Sfffiii",
        96..=104 => "B",
        111 => "iiiiiff",
        114 | 115 => "L",
        117 | 118 | 167 | 171 => "if",
        122 => "C",
        126 => "Si",
        128 => "rfffi",
        129 | 130 | 138 | 145 | 151 | 155 | 156 => "r",
        133 => "iiS",
        88 | 134 | 135 => "iS",
        139 => "iii",
        140 => "iiifff",
        150 => "rr",
        152 => "ffiiii",
        157 => "riii",
        158 => "iiii",
        _ => return None,
    })
}

pub fn ins_size(op: i16) -> Option<usize> {
    let n = match signature(op)? {
        "B" => 8,
        "L" => 13,
        "C" => 58,
        s => s.len(),
    };
    Some(SUB_HEADER + 4 * n)
}

// Timeline instruction sizes by op (07 §3).
pub fn tl_size(op: i16) -> Option<usize> {
    Some(
        8 + 4 * match op {
            0 | 1 | 15 => 6,
            2 | 4 | 11 | 12 => 7,
            3 | 5 => 5,
            6 | 10 | 13 | 14 | 9 => 1,
            8 => 2,
            7 | 16 => 0,
            _ => return None,
        },
    )
}

#[cfg(test)]
mod ecl_format_tests {
    use super::*;

    pub const FILES: [&str; 24] = [
        "ecldata1",
        "ecldata2",
        "ecldata3",
        "ecldata4a",
        "ecldata4b",
        "ecldata5",
        "ecldata6",
        "ecldata7",
        "ecldata8",
        "ecldata1sp",
        "ecldata2sp",
        "ecldata3sp",
        "ecldata4asp",
        "ecldata4bsp",
        "ecldata5sp",
        "ecldata6sp",
        "ecldata7sp",
        "ecldata8sp",
        "ecldata_al",
        "ecldata_rm",
        "ecldata_sk",
        "ecldata_yk",
        "ecldata_ym",
        "ecldata_yy",
    ];

    #[test]
    fn all_ecl_parse_and_ops_known() {
        let Some(ar) = crate::core::testdata::archive() else {
            return;
        };
        let mut used = std::collections::BTreeSet::new();
        for f in FILES {
            let ecl = parse(ar.read(&format!("{f}.ecl")).unwrap()).unwrap();
            for (s, &start) in ecl.subs.iter().enumerate() {
                let mut off = start;
                loop {
                    let ins = ecl
                        .ins(off)
                        .unwrap_or_else(|| panic!("{f} sub {s}: truncated at {off:#x}"));
                    if ins.op == -1 {
                        break;
                    }
                    assert_eq!(
                        ins_size(ins.op),
                        Some(ins.size),
                        "{f} sub {s} @{off:#x}: op {} size {}",
                        ins.op,
                        ins.size
                    );
                    used.insert(ins.op);
                    let op = ecl.op(&ins);
                    assert!(
                        !matches!(op, Op::Unknown(_)),
                        "{f} sub {s} @{off:#x}: op {} not decoded",
                        ins.op
                    );
                    if let Op::Flow(
                        FlowOp::Jump { to, .. }
                        | FlowOp::Loop { to, .. }
                        | FlowOp::JumpIf { to, .. },
                    ) = op
                    {
                        let target = ins.off.rel(to.raw.cast_signed());
                        assert!(ecl.ins(target).is_some(), "{f} sub {s}: bad jump");
                    }
                    if matches!(ins.op, 52 | 88 | 135) {
                        let k = usize::from(ins.op != 52);
                        let sub = ecl.arg(&ins, k).cast_signed();
                        assert!(
                            ins.mask != 0 || sub < 0 || ecl.sub_start(sub).is_some(),
                            "{f} sub {s}: bad sub id {sub}"
                        );
                    }
                    off += ins.size;
                }
            }
            for (t, &start) in ecl.timelines.iter().enumerate() {
                let mut off = start;
                while let Some(ins) = ecl.tl_ins(off) {
                    if ins.time < 0 {
                        break;
                    }
                    assert_eq!(
                        tl_size(ins.op),
                        Some(ins.size),
                        "{f} timeline {t}: op {} size {}",
                        ins.op,
                        ins.size
                    );
                    off += ins.size;
                }
            }
        }
        assert!(used.len() > 140, "only {} distinct ops", used.len());
    }

    // Every op of the table decodes to a known `Op`, each argument from its own dword and mask bit.
    #[test]
    fn decode_every_table_op() {
        for op in 0..=184i16 {
            let Some(size) = ins_size(op) else {
                continue;
            };
            let mut data = vec![0u8; size];
            data[4..6].copy_from_slice(&op.to_le_bytes());
            data[6..8].copy_from_slice(&i16::try_from(size).unwrap().to_le_bytes());
            data[10..12].copy_from_slice(&0b10u16.to_le_bytes());
            for k in 0..(size - SUB_HEADER) / 4 {
                let v = 100 + u32::try_from(k).unwrap();
                data[SUB_HEADER + 4 * k..SUB_HEADER + 4 * k + 4].copy_from_slice(&v.to_le_bytes());
            }
            let ecl = EnemyScripts {
                data,
                subs: vec![0],
                timelines: Vec::new(),
            };
            let ins = ecl.ins(0).unwrap();
            assert!(!matches!(ecl.op(&ins), Op::Unknown(_)), "op {op}");
        }
        let ins = Ins {
            off: EclOff(0),
            time: 0,
            op: 5,
            size: 24,
            rank: 0xFF,
            mask: 0b110,
        };
        let mut d = vec![0u8; 24];
        for (k, v) in [7u32, 0xFFFF_FFF4, 10_000].into_iter().enumerate() {
            d[12 + 4 * k..16 + 4 * k].copy_from_slice(&v.to_le_bytes());
        }
        let Op::Flow(FlowOp::Loop { time, to, counter }) = Op::decode(&ins, &d) else {
            panic!("op 5");
        };
        assert_eq!((time.raw, time.var), (7, false));
        assert_eq!((to.raw, to.var), (0xFFFF_FFF4, true));
        assert_eq!(
            (counter.k(), counter.arg.raw, counter.arg.var),
            (2, 10_000, true)
        );
        assert_eq!(EclOff(0x20).rel(-12), 0x14);
    }
}
#[cfg(test)]
mod tests {
    use crate::enemyscriptpattern::ops_spell::FIXED_BONUS_CAP;
    use crate::enemyscriptpattern::ops_var::hermite;
    use super::*;
    use crate::bullet::Warp;
    use crate::enemy::*;
    use crate::core::fmath;
    use crate::gamemanager::{F_LAST_CAPTURED, F_LAST_SPELL, F_SPELL_PRACTICE};
    use crate::core::types::EnemyIdx;
    use std::f32::consts::PI;

    #[test]
    fn hermite_eval_order() {
        let v = [12.3f32, -45.6, 7.89, 101.1];
        assert_eq!(hermite(0.0, v), v[0]);
        assert_eq!(hermite(1.0, v), v[1]);
        let mut differs = false;
        for k in 1..1000 {
            let t = k as f32 / 1000.0;
            let h0 = ((t - 1.0) * (t - 1.0)) * (2.0 * t + 1.0);
            let h1 = (t * t) * (3.0 - 2.0 * t);
            let h2 = ((1.0 - t) * (1.0 - t)) * t;
            let h3 = ((t - 1.0) * t) * t;
            let want = ((h0 * v[0] + h1 * v[1]) + h2 * v[2]) + h3 * v[3];
            assert_eq!(hermite(t, v).to_bits(), want.to_bits());
            let old = (2.0 * t + 1.0) * (t - 1.0) * (t - 1.0) * v[0]
                + (3.0 - 2.0 * t) * t * t * v[1]
                + t * (1.0 - t) * (1.0 - t) * v[2]
                + (t - 1.0) * t * t * v[3];
            differs |= old.to_bits() != want.to_bits();
        }
        assert!(differs);
    }

    // Sub instruction (07 §2.1): time, op, size, rank mask 0xFF, then i32 args.
    fn ins(time: i32, op: i16, args: &[i32]) -> Vec<u8> {
        let mut v = time.to_le_bytes().to_vec();
        v.extend(op.to_le_bytes());
        v.extend(i16::try_from(12 + 4 * args.len()).unwrap().to_le_bytes());
        v.extend([0, 0xFF, 0, 0]);
        for a in args {
            v.extend(a.to_le_bytes());
        }
        v
    }

    // Subs placed after a zeroed 0x48-byte header; each ends with an op −1 marker.
    fn manager(subs: &[&[Vec<u8>]]) -> (SpriteEngine, EnemyManager) {
        let mut data = vec![0u8; 0x48];
        let mut offs = Vec::new();
        for sub in subs {
            offs.push(data.len());
            for i in *sub {
                data.extend(i);
            }
            data.extend(ins(0, -1, &[]));
        }
        let ecl = crate::enemyscript::EnemyScripts {
            data,
            subs: offs,
            timelines: Vec::new(),
        };
        let anm = SpriteEngine::default();
        let mut player = crate::player::Player::default();
        (anm, EnemyManager::new(ecl, &mut player, 1))
    }

    // Test systems with the player of `manager`'s enemy manager.
    fn ts() -> crate::app::TestSys {
        crate::app::TestSys::with_player(1)
    }

    // A fresh player and bullet manager for each `manager` built inside a loop.
    fn fresh_player(sys: &mut crate::app::Sys) {
        let ts = crate::app::TestSys::with_player(1);
        *crate::pl!(sys) = *ts.player.unwrap();
        *crate::bm!(sys) = *ts.bullets.unwrap();
    }

    fn spawn(m: &mut EnemyManager, idx: usize, sub: i32, death_sub: i32, flags_b: u32) {
        let e = &mut m.enemies[idx];
        e.flags = A_ALIVE;
        e.flags_b = flags_b;
        e.life = 100;
        e.death_sub = death_sub;
        e.main.ctx.enter(&m.ecl, sub);
    }

    // Op 95: no self test. Another enemy gets `EnemyScripts::StartSub` to its death sub (threads, thresholds kept); the
    // caller's own main context keeps its local ip in the old sub (time-0 ops after op 95 still run), only the sub
    // id, clock and wait are taken, and its death sub is consumed without running.
    #[test]
    fn kill_all_includes_caller() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let k95 = ins(0, 95, &[]);
        let (mut anm, mut m) = manager(&[
            &[k95.clone(), ins(0, 81, &[1]), ins(1, 81, &[2])],
            &[],
            &[ins(5, 0, &[])],
        ]);
        spawn(&mut m, 0, 2, 1, B_CANNOT_DIE);
        spawn(&mut m, 1, 0, 1, 0);
        spawn(&mut m, 2, 2, 1, 0);
        m.enemies[2].threads[0] = Some(Box::default());
        m.enemies[2].thresholds = [50, -1, -1, -1];
        assert_eq!(ecl_run(&mut m, &mut anm, 1, sys), 0);
        let e = &m.enemies[2];
        assert_eq!(
            (e.life, e.death_sub, e.main.ctx.ip, e.main.ctx.clock.cur),
            (0, -1, m.ecl.subs[1], 0)
        );
        assert!(e.threads[0].is_some());
        assert_eq!(e.thresholds[0], 50);
        let e = &m.enemies[1];
        let after_95 = m.ecl.subs[0] + k95.len() + ins(0, 81, &[1]).len();
        assert_eq!(
            (e.life, e.death_sub, e.main.ctx.ip, e.main.ctx.sub),
            (0, -1, after_95, 1)
        );
        assert_eq!(e.main.ctx.clock.cur, 1);
        assert_eq!(e.flags & (A_SHOT_HIT | A_CONTACT), A_SHOT_HIT);
        // Flags B bit 6 spares an enemy.
        assert_eq!((m.enemies[0].life, m.enemies[0].death_sub), (100, 1));
    }

    fn with_mask(mut v: Vec<u8>, mask: u16) -> Vec<u8> {
        v[10..12].copy_from_slice(&mask.to_le_bytes());
        v
    }

    // A source read of 10042 is the final pos e+0x2D88; the fadd destination read and write use e+0x2D34.
    #[test]
    fn var_10042_source_vs_destination() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let f = |x: f32| x.to_bits().cast_signed();
        let (mut anm, mut m) = manager(&[&[
            with_mask(ins(0, 7, &[f(10016.0), f(10042.0)]), 3),
            with_mask(ins(0, 6, &[10000, 10042]), 3),
            with_mask(ins(0, 15, &[f(10042.0), f(1.0)]), 1),
        ]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].pos = [-5.5, 2.0, 0.0];
        m.enemies[0].pos_offset = [100.0, 20.0, 0.0];
        ecl_run(&mut m, &mut anm, 0, sys);
        let e = &m.enemies[0];
        assert_eq!(e.main.ctx.flt(V_FLT0), 94.5);
        assert_eq!(e.main.ctx.int(V_INT0), 94);
        assert_eq!(e.pos[0], -4.5);
    }

    // Var 10099: card active ? spell bit 2 : spell bit 9 (captured).
    #[test]
    fn var_10099_spell_state() {
        let (_, mut m) = manager(&[&[]]);
        spawn(&mut m, 0, 0, -1, 0);
        let mut rng = crate::rng::Rng::default();
        let mut read = |m: &mut EnemyManager| {
            let e = m.enemies[0].clone();
            var_i(
                m,
                &crate::player::Player::default(),
                None,
                &mut rng,
                &e,
                &e.main.ctx,
                10099,
                0,
            )
        };
        m.g.spell_captured = true;
        assert_eq!(read(&mut m), 1);
        m.g.spell = Some(SpellCard {
            capture: false,
            ..Default::default()
        });
        assert_eq!(read(&mut m), 0);
        m.g.spell.as_mut().unwrap().capture = true;
        m.g.spell_captured = false;
        assert_eq!(read(&mut m), 1);
    }

    // Op 155: the running card's cap +0x2638 := 99 999 990 whatever the byte; +0xFC untouched.
    #[test]
    fn op155_raises_card_cap() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 155, &[0])]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.g.spell = Some(SpellCard {
            bonus: 33_000_000,
            max: 33_000_000,
            ..Default::default()
        });
        ecl_run(&mut m, &mut anm, 0, sys);
        let s = m.g.spell.as_ref().unwrap();
        assert_eq!((s.bonus, s.max), (33_000_000, FIXED_BONUS_CAP));
    }

    // Op 158: word 1 → start, word 2 → end, stored as fractions of the op enemy's max life; op 127 0 → target 1.0.
    #[test]
    fn op158_marker_fractions() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) =
            manager(&[&[ins(0, 158, &[2, 500, 1500, 0xFF_8040]), ins(0, 127, &[0])]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].max_life = 2000;
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!(m.g.hud_markers[2], (0.75, 0.25, 0xFF_8040));
        assert_eq!(m.g.hud_bar_target, 1.0);
    }

    // Native 18 at time 0 slows this frame's clock tick (live game speed).
    #[test]
    fn native18_slows_same_frame_tick() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[18, 4])]]);
        spawn(&mut m, 0, 0, -1, 0);
        anm.speed = 1.0;
        ecl_run(&mut m, &mut anm, 0, sys);
        let c = &m.enemies[0].main.ctx.clock;
        assert_eq!((c.cur, c.frac), (0, 0.25));
    }

    // 07 §5.2: the §10.1 step-7 boss timer and the manager clock tick at the speed set by this frame's native 18.
    #[test]
    fn native18_slows_same_frame_boss_timer() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[18, 4])]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].pos = [192.0, 100.0, 0.0];
        m.enemies[0].boss_timer.set(10);
        anm.speed = 1.0;
        m.on_update(&mut anm, sys);
        let t = m.enemies[0].boss_timer;
        assert_eq!((t.cur, t.frac), (10, 0.25));
        assert_eq!((m.clock.cur, m.clock.frac), (0, 0.25));
    }

    // Ops 129/130/133/134 under the spell-practice guard (GameFlags bit 14 + bit 7 or 8).
    #[test]
    fn spell_practice_guard() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let sub = [
            ins(0, 129, &[2]),
            ins(0, 130, &[3]),
            ins(0, 133, &[0, 40, 4]),
            ins(0, 134, &[600, 5]),
        ];
        for (f, guarded) in [
            (F_SPELL_PRACTICE, false),
            (F_LAST_SPELL, false),
            (F_SPELL_PRACTICE | F_LAST_SPELL, true),
            (F_SPELL_PRACTICE | F_LAST_CAPTURED, true),
        ] {
            let (mut anm, mut m) = manager(&[&sub]);
            fresh_player(sys);
            spawn(&mut m, 0, 0, -1, 0);
            *sys.flags = f;
            ecl_run(&mut m, &mut anm, 0, sys);
            *sys.flags = 0;
            let e = &m.enemies[0];
            assert_eq!((e.thresholds[0], e.timeout), (40, 600));
            let got = (
                (e.flags >> A_DEATH_SHIFT) & 7,
                e.death_sub,
                e.threshold_subs[0],
                e.timeout_sub,
            );
            let want = if guarded {
                (0, -1, -1, -1)
            } else {
                (2, 3, 4, 5)
            };
            assert_eq!(got, want, "flags {f:#x}");
        }
    }

    // Op 88 on the caller (main context): the frame pushed holds the stored ip (first instruction this frame)
    // + its size; the sub never runs, the caller goes on with clock 0, sub id 1 and depth + 1.
    #[test]
    fn call_boss_self_main_skips_sub() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[
            &[
                ins(0, 0, &[]),
                ins(0, 88, &[0, 1]),
                ins(0, 0, &[]),
                ins(5, 0, &[]),
            ],
            &[ins(0, 83, &[1])],
        ]);
        spawn(&mut m, 0, 0, -1, 0);
        m.bosses[0] = Some(EnemyIdx(0));
        let s0 = m.ecl.sub_start(0).unwrap();
        ecl_run(&mut m, &mut anm, 0, sys);
        let e = &m.enemies[0];
        assert_eq!(e.flags_b & 2, 0);
        assert_eq!(
            (e.main.ctx.sub, e.main.ctx.ip, e.main.ctx.clock.cur),
            (1, s0 + 44, 1)
        );
        assert_eq!((e.main.depth, e.work_depth), (1, 1));
        assert_eq!((e.main.stack[0].sub, e.main.stack[0].ip), (0, s0 + 12));
    }

    // Op 88 on the caller from a thread: the thread's own context, stack and depth; main is untouched.
    #[test]
    fn call_boss_self_from_thread_uses_thread() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[
            &[ins(0, 135, &[0, 2]), ins(100, 0, &[])],
            &[ins(0, 83, &[1])],
            &[
                ins(0, 0, &[]),
                ins(0, 88, &[0, 1]),
                ins(0, 0, &[]),
                ins(5, 0, &[]),
            ],
        ]);
        spawn(&mut m, 0, 0, -1, 0);
        m.bosses[0] = Some(EnemyIdx(0));
        let s2 = m.ecl.sub_start(2).unwrap();
        ecl_run(&mut m, &mut anm, 0, sys);
        let e = &m.enemies[0];
        assert_eq!(e.flags_b & 2, 0);
        assert_eq!((e.main.ctx.sub, e.main.depth), (0, 0));
        let t = e.threads[0].as_ref().unwrap();
        assert_eq!(
            (t.ctx.sub, t.ctx.ip, t.depth, e.work_depth),
            (1, s2 + 44, 1, 1)
        );
        assert_eq!((t.stack[0].sub, t.stack[0].ip), (2, s2 + 12));
    }

    // Op 88: the target's stored ip is advanced past its next instruction before the push, at the
    // target's working depth; its main depth stays.
    #[test]
    fn call_boss_skips_target_next_ins() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[
            &[ins(0, 88, &[0, 2])],
            &[ins(5, 81, &[1]), ins(6, 81, &[2])],
            &[ins(100, 81, &[1])],
        ]);
        spawn(&mut m, 0, 0, -1, 0);
        spawn(&mut m, 1, 1, -1, 0);
        m.bosses[0] = Some(EnemyIdx(1));
        let ip = m.enemies[1].main.ctx.ip;
        m.enemies[1].work_depth = 3;
        ecl_run(&mut m, &mut anm, 0, sys);
        let o = &m.enemies[1];
        assert_eq!((o.main.ctx.sub, o.main.depth, o.work_depth), (2, 0, 4));
        assert_eq!(o.main.stack[3].ip, ip + m.ecl.ins(ip).unwrap().size);
    }

    // Op 128: a, b, c, d are raw words whatever the mask (d = f32 bits).
    #[test]
    fn op128_words_are_raw() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let mut i = ins(
            0,
            128,
            &[
                6,
                0.5f32.to_bits().cast_signed(),
                0,
                0,
                96.0f32.to_bits().cast_signed(),
            ],
        );
        i[10] = 0x1F;
        let (mut anm, mut m) = manager(&[&[i, ins(100, 81, &[1])]]);
        spawn(&mut m, 0, 0, -1, 0);
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!(m.enemies[0].orbit_target, 96.0);
    }

    // Op 95 in a thread: the main context takes the death sub, the threads are kept.
    #[test]
    fn kill_all_from_thread() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 135, &[0, 2])], &[], &[ins(0, 95, &[])]]);
        spawn(&mut m, 0, 0, 1, 0);
        ecl_run(&mut m, &mut anm, 0, sys);
        let e = &m.enemies[0];
        assert_eq!((e.life, e.death_sub, e.main.ctx.ip), (0, -1, m.ecl.subs[1]));
        assert!(e.threads[0].is_some());
    }

    // The caller is spared like any other enemy by flags B bit 6.
    #[test]
    fn kill_all_spares_caller_with_b6() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 95, &[])], &[]]);
        spawn(&mut m, 3, 0, 1, B_CANNOT_DIE);
        ecl_run(&mut m, &mut anm, 3, sys);
        let e = &m.enemies[3];
        assert_eq!((e.life, e.death_sub), (100, 1));
        assert_ne!(e.main.ctx.ip, m.ecl.subs[1]);
    }

    // Op 109: the stored descriptor fires from base pos + shot offset with no life test, no mode / no-fire
    // filters and no rank add.
    #[test]
    fn op109_fires_stored_descriptor_raw() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 109, &[])]]);
        spawn(&mut m, 0, 0, -1, 0);
        let e = &mut m.enemies[0];
        e.life = 0;
        e.pos = [100.0, 50.0, 0.0];
        e.final_pos = [300.0, 300.0, 0.0];
        e.shot_offset = [4.0, -2.0, 0.0];
        e.nofire_r2 = 1.0e9;
        e.rank_counts = [5, 5, 5, 5];
        e.desc.count1 = 3;
        e.desc.count2 = 1;
        e.desc.speed1 = 2.0;
        e.desc.aim_mode = 1;
        e.desc.flags = 0x8000;
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!(m.enemies[0].desc.origin, [104.0, 48.0, 0.0]);
        let b = crate::bm!(sys);
        let live: Vec<_> = b
            .bullets
            .iter()
            .filter(|x| x.state == 1)
            .map(|x| x.pos)
            .collect();
        assert_eq!(live, [[104.0, 48.0, 0.1]; 3]);
    }

    // Native 31: item type 3 while the player is bombing, else 5.
    #[test]
    fn native31_item_type() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        for (bombing, kind) in [(false, 5), (true, 3)] {
            let (mut anm, mut m) = manager(&[&[ins(0, 136, &[31, 0])]]);
            fresh_player(sys);
            crate::pl!(sys).bombing = bombing;
            spawn(&mut m, 0, 0, -1, 0);
            ecl_run(&mut m, &mut anm, 0, sys);
            let b = crate::bm!(sys);
            let kinds: Vec<u8> = b
                .items
                .items
                .iter()
                .filter(|i| i.alive)
                .map(|i| i.kind)
                .collect();
            assert_eq!(kinds, [kind], "bombing {bombing}");
        }
    }

    // Native 4: zone change between pos and pos − vel reverses the bullet and scales it across the ring
    // (inward on an outer crossing, outward on an inner one); cooldown 2 then skips the next two calls.
    #[test]
    fn native4_warp() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[4, 0])]]);
        let cases = [
            ([330.0, 208.0, 0.0], [3.0, 0.0, 0.0]),
            ([250.0, 208.0, 0.0], [-20.0, 0.0, 0.0]),
            ([400.0, 108.0, 0.0], [2.0, -1.0, 0.0]),
        ];
        {
            let b = crate::bm!(sys);
            for (k, (pos, vel)) in cases.into_iter().enumerate() {
                let x = &mut b.bullets[k];
                (x.state, x.pos, x.vel, x.angle) = (1, pos, vel, 0.0);
            }
        }
        spawn(&mut m, 0, 0, -1, 0);
        ecl_run(&mut m, &mut anm, 0, sys);
        let b = crate::bm!(sys);
        let [b0, b1, b2] = [&b.bullets[0], &b.bullets[1], &b.bullets[2]];
        assert!((b0.pos[0] - 261.0).abs() < 1e-3 && b0.pos[1] == 208.0);
        assert_eq!((b0.vel, b0.warp_cooldown), ([-3.0, -0.0, -0.0], 2));
        assert!((b0.angle - PI).abs() < 1e-6);
        assert!((b1.pos[0] - 308.0).abs() < 1e-3);
        assert_eq!((b1.vel[0], b1.warp_cooldown), (20.0, 2));
        assert_eq!(
            (b2.pos, b2.vel, b2.warp_cooldown),
            (cases[2].0, cases[2].1, 0)
        );
    }

    // Native 7: Q's outer x0 is −31.1, so pos −31.0 / prev −31.5 is a zone change (1 vs 2).
    #[test]
    fn native7_prev_bound_quirk() {
        let mut bm = crate::bullet::BulletManager::added_callback(
            &mut SpriteEngine::default(),
            &mut crate::rng::Rng::default(),
        );
        let x = &mut bm.bullets[0];
        (x.state, x.pos, x.vel) = (1, [-31.0, 224.0, 0.0], [0.5, 0.0, 0.0]);
        bm.warp(&Warp::native7());
        assert_eq!(bm.bullets[0].warp_cooldown, 2);
        assert_eq!(bm.bullets[0].vel[0], -0.5);
        bm.warp(&Warp::native7());
        assert_eq!(bm.bullets[0].warp_cooldown, 1);
    }

    // Native 9: box from o = final pos − (vars 10016, 10017), 590 along main VM rotation z, big box
    // height 160 hits on every call (no warning phase).
    #[test]
    fn native9_laser_box() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let cases = [
            (0.0, [150.0, 100.0], false),
            (0.0, [200.0, 179.0], true),
            (0.0, [200.0, 181.0], false),
            (0.0, [779.0, 100.0], true),
            (PI / 2.0, [190.0, 300.0], true),
            (PI / 2.0, [300.0, 110.0], false),
        ];
        for (rot, pp, hit) in cases {
            let (mut anm, mut m) = manager(&[&[ins(0, 136, &[9, 0])]]);
            fresh_player(sys);
            spawn(&mut m, 0, 0, -1, 0);
            let e = &mut m.enemies[0];
            e.pos = [200.0, 100.0, 0.0];
            e.vm.rotation[2] = rot;
            e.main.ctx.set_flt(V_FLT0, 10.0);
            crate::pl!(sys).pos = [pp[0], pp[1], 0.0];
            ecl_run(&mut m, &mut anm, 0, sys);
            assert_eq!(crate::pl!(sys).state == 2, hit, "rot {rot} at {pp:?}");
        }
    }

    // Native 11: small box (192 + 48 per side) grazes only when timer e+0x2E14 changed to a multiple
    // of 12; the big box (240) still misses there.
    #[test]
    fn native11_graze_every_12() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        for (cur, prev, grazed) in [(12, 11, 1), (12, 12, 0), (13, 12, 0)] {
            let (mut anm, mut m) = manager(&[&[ins(0, 136, &[11, 0])]]);
            fresh_player(sys);
            spawn(&mut m, 0, 0, -1, 0);
            let e = &mut m.enemies[0];
            e.pos = [100.0, 100.0, 0.0];
            e.boss_timer.cur = cur;
            e.boss_timer.prev = prev;
            crate::pl!(sys).pos = [300.0, 100.0 + 130.0, 0.0];
            ecl_run(&mut m, &mut anm, 0, sys);
            let p = crate::pl!(sys);
            assert_eq!((p.grazes, p.state), (grazed, 0), "timer {cur}/{prev}");
        }
    }

    // Native 8: parent 0 → 1 → 2 → 3; caller 3 and enemy 1 share var 10038, enemy 1 leads. Counters in
    // int vars 10005–10007; the caller turns 2 % toward leader + π + leader orbit velocity.
    #[test]
    fn native8_familiar_ring() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[8, 0])], &[]]);
        for (k, tag) in [(0, 0), (1, 5), (2, 6), (3, 5)] {
            spawn(&mut m, k, i32::from(k != 3), -1, 0);
            m.enemies[k].main.ctx.set_int(V_INT1 + 2, tag);
            m.enemies[k].main.ctx.set_int(V_INT1 + 1, -1);
            if k > 0 {
                m.enemies[k].root = Some(EnemyIdx(0));
                m.enemies[k - 1].chain_next = Some(EnemyIdx::from_slot(k));
            }
        }
        m.enemies[1].orbit_av = 0.1;
        ecl_run(&mut m, &mut anm, 3, sys);
        let v = |m: &EnemyManager, k: usize, id: usize| m.enemies[k].main.ctx.int(id);
        assert_eq!(
            (
                v(&m, 1, V_INT1 + 1),
                v(&m, 2, V_INT1 + 1),
                v(&m, 3, V_INT1 + 1)
            ),
            (0, -1, 1)
        );
        assert_eq!(
            (
                v(&m, 3, V_INT0 + 5),
                v(&m, 3, V_INT0 + 6),
                v(&m, 3, V_INT0 + 7)
            ),
            (0, 2, 1)
        );
        let t = spriteengine::wrap_add(spriteengine::wrap_add(0.0, 6.283_185_5 / 2.0), 0.1);
        assert!((m.enemies[3].orbit_angle - t * 0.02).abs() < 1e-6);
        // A changed count sets the flag 10005 when the old count was not 0.
        m.enemies[3].main.ctx.set_int(V_INT0 + 6, 3);
        m.enemies[3].main.ctx.enter(&m.ecl, 0);
        ecl_run(&mut m, &mut anm, 3, sys);
        assert_eq!(
            (
                v(&m, 3, V_INT0 + 5),
                v(&m, 3, V_INT0 + 6),
                v(&m, 3, V_INT0 + 7)
            ),
            (1, 2, 2)
        );
    }

    // Native 8 does nothing without a parent.
    #[test]
    fn native8_needs_parent() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[8, 0])]]);
        spawn(&mut m, 0, 0, -1, 0);
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!(m.enemies[0].main.ctx.int(V_INT0 + 7), 0);
    }

    // Native 13: stage tint request 0xFFC0_3030.
    #[test]
    fn native13_tint() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[13, 0])]]);
        spawn(&mut m, 0, 0, -1, 0);
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!(anm.stage_tint, Some(0xFFC0_3030));
    }

    // Native 16: chained children near a flag-0x100000 bullet with var 10038 == 0 get 60 and var 10019.
    #[test]
    fn native16_marks_children() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[16, 0])], &[]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].main.ctx.set_int(V_INT0 + 7, 5);
        m.enemies[0].chain_next = Some(EnemyIdx(1));
        // 4: 3D distance² = 40² + 50² = 4100 ≥ 4096; 5: exactly 64 px (strict test).
        for (k, x, z, tag) in [
            (1, 100.0, 0.0, 0),
            (2, 100.0, 0.0, 7),
            (3, 250.0, 0.0, 0),
            (4, 100.0, 50.0, 0),
            (5, 76.0, 0.0, 0),
        ] {
            spawn(&mut m, k, 1, -1, 0);
            m.enemies[k].pos = [x, 100.0, z];
            m.enemies[k].main.ctx.set_int(V_INT1 + 2, tag);
            m.enemies[k].chain_next = (k < 5).then_some(EnemyIdx::from_slot(k + 1));
        }
        {
            let b = crate::bm!(sys);
            (b.bullets[0].state, b.bullets[0].pos, b.bullets[0].flags) =
                (1, [140.0, 100.0, 0.0], 0x10_0000);
            (b.bullets[1].state, b.bullets[1].pos) = (1, [250.0, 100.0, 0.0]);
        }
        ecl_run(&mut m, &mut anm, 0, sys);
        let got: Vec<_> = (1..6)
            .map(|k| {
                let c = &m.enemies[k].main.ctx;
                (c.int(V_INT1 + 2), c.int(V_INT0 + 7))
            })
            .collect();
        assert_eq!(got, [(60, 5), (7, 0), (0, 0), (0, 0), (0, 0)]);
    }

    // Native 24: var 10000 := spell cards captured this game (stats +0x1C).
    #[test]
    fn native24_captured_cards() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[24, 0])]]);
        spawn(&mut m, 0, 0, -1, 0);
        crate::pl!(sys).stats.spells = 7;
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!(m.enemies[0].main.ctx.int(V_INT0), 7);
    }

    // An int read of 10033 draws one Rng::GetRandomU32 and truncates Rng::GetRandomF32ZeroToOne.
    #[test]
    fn int_read_10033_draws() {
        let (_, mut m) = manager(&[&[]]);
        spawn(&mut m, 0, 0, -1, 0);
        let mut rng = crate::rng::Rng::default();
        let mut r = rng.clone();
        r.get_random_u32();
        let e = m.enemies[0].clone();
        assert_eq!(
            var_i(
                &mut m,
                &crate::player::Player::default(),
                None,
                &mut rng,
                &e,
                &e.main.ctx,
                10033,
                0
            ),
            0
        );
        assert_eq!(rng.get_random_u16(), r.get_random_u16());
    }

    // 07 §4.2: an unregistered index enters sub 0 (table zero-filled); a negative entry still skips the
    // current instruction, pushes and increments the depth, but leaves the main context in its sub.
    #[test]
    fn interrupt_table_default_and_negative() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 0, &[])], &[ins(5, 0, &[]), ins(5, 0, &[])]]);
        spawn(&mut m, 0, 1, -1, 0);
        m.enemies[0].pending_interrupt = 3;
        ecl_run(&mut m, &mut anm, 0, sys);
        let e = &m.enemies[0];
        assert_eq!(
            (e.main.ctx.sub, e.main.depth, e.pending_interrupt),
            (0, 1, -1)
        );
        let s1 = m.ecl.sub_start(1).unwrap();
        assert_eq!(e.main.stack[0].ip, s1 + 12);

        let (mut anm, mut m) = manager(&[&[ins(5, 0, &[]), ins(5, 0, &[])]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].interrupts[2] = -1;
        m.enemies[0].pending_interrupt = 2;
        let s0 = m.ecl.sub_start(0).unwrap();
        ecl_run(&mut m, &mut anm, 0, sys);
        let e = &m.enemies[0];
        assert_eq!(
            (e.main.ctx.sub, e.main.ctx.ip, e.main.depth),
            (0, s0 + 12, 1)
        );
        assert_eq!((e.main.ctx.clock.cur, e.pending_interrupt), (1, -1));
    }

    // Thread contexts: taken in a thread, the thread's ip skips, main is pushed on the thread's stack at
    // the thread's depth, main enters the sub, the thread's depth += 1 and the main depth stays.
    #[test]
    fn interrupt_in_thread_context() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[
            &[ins(0, 135, &[0, 1]), ins(100, 0, &[])],
            &[ins(0, 125, &[1]), ins(0, 83, &[1]), ins(5, 0, &[])],
            &[ins(50, 0, &[])],
        ]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].interrupts[1] = 2;
        let (s0, s1) = (m.ecl.sub_start(0).unwrap(), m.ecl.sub_start(1).unwrap());
        ecl_run(&mut m, &mut anm, 0, sys);
        let e = &m.enemies[0];
        assert_eq!(
            (e.main.ctx.sub, e.main.depth, e.pending_interrupt),
            (2, 0, -1)
        );
        let t = e.threads[0].as_ref().unwrap();
        // Op 83 (the instruction after 125) still runs in the thread this frame.
        assert_eq!((t.ctx.sub, t.ctx.ip, t.depth), (1, s1 + 16 + 16, 1));
        assert_eq!((t.stack[0].sub, t.stack[0].ip), (0, s0 + 20));
        assert_eq!(e.flags_b & 2, 2);
    }

    // Op 181: below 12 sfx 0x2D and clock + 1; at 12 nothing, no sfx.
    #[test]
    fn op181_clock() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        for (clock, after, sfx) in [(11, 12, true), (12, 12, false)] {
            let (mut anm, mut m) = manager(&[&[ins(0, 181, &[])]]);
            fresh_player(sys);
            crate::pl!(sys).stats.clock = clock;
            spawn(&mut m, 0, 0, -1, 0);
            sys.sound.drain();
            ecl_run(&mut m, &mut anm, 0, sys);
            assert_eq!(crate::pl!(sys).stats.clock, after);
            let played = sys
                .sound
                .drain()
                .iter()
                .any(|&(id, _)| id == crate::sound::OK_CLOCK);
            assert_eq!(played, sfx, "clock {clock}");
            assert_eq!(m.g.hud_requests.contains(&181), sfx);
        }
    }

    // `ins` with a var mask (07 §2.1 +10).
    fn ins_v(time: i32, op: i16, mask: u16, args: &[i32]) -> Vec<u8> {
        let mut v = ins(time, op, args);
        v[10..12].copy_from_slice(&mask.to_le_bytes());
        v
    }

    // In-place ops: the destination is read and written through the reference; a non-int destination
    // (10042–10044) and an int variable under a float op use the instruction's own argument slot.
    #[test]
    fn in_place_ops_use_reference() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let iadd = ins_v(0, 10, 1, &[10042, 5]);
        let inc = ins_v(0, 30, 1, &[10043]);
        let fadd = ins_v(
            0,
            15,
            1,
            &[
                10000.0f32.to_bits().cast_signed(),
                2.0f32.to_bits().cast_signed(),
            ],
        );
        let iadd_ctx = ins_v(0, 10, 1, &[10000, 3]);
        let (mut anm, mut m) = manager(&[&[iadd, inc, fadd, iadd_ctx]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].main.ctx.set_int(V_INT0, 4);
        (m.enemies[0].pos, m.enemies[0].pos_offset) = ([7.0, 8.0, 0.0], [93.0, 92.0, 0.0]);
        ecl_run(&mut m, &mut anm, 0, sys);
        let i = |o: usize| m.ecl.ins(m.ecl.subs[0] + o).unwrap();
        assert_eq!(m.ecl.arg(&i(0), 0).cast_signed(), 10047);
        assert_eq!(m.ecl.arg(&i(20), 0).cast_signed(), 10044);
        assert_eq!(f32::from_bits(m.ecl.arg(&i(36), 0)), 10002.0);
        assert_eq!(m.enemies[0].pos, [7.0, 8.0, 0.0]);
        assert_eq!(m.enemies[0].main.ctx.int(V_INT0), 7);
    }

    // Ops 86 / 87: one getter call (one RNG draw for 10082 / 10032), on self or another boss.
    #[test]
    fn boss_var_single_getter() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let f = |x: f32| x.to_bits().cast_signed();
        let op87 = ins_v(0, 87, 3, &[f(10016.0), f(10082.0), 0]);
        let op86 = ins_v(0, 86, 3, &[10000, 10032, 1]);
        let (mut anm, mut m) = manager(&[&[op87, op86]]);
        spawn(&mut m, 0, 0, -1, 0);
        spawn(&mut m, 1, 0, -1, 0);
        m.bosses = [Some(EnemyIdx(0)), Some(EnemyIdx(1)), None, None];
        let mut rng = sys.rng.clone();
        let (f, i) = (
            rng.get_random_f32_zero_to_one() * 2.0 * PI - PI,
            (rng.get_random_u32() & 0x7FFF_FFFF).cast_signed(),
        );
        ecl_run(&mut m, &mut anm, 0, sys);
        let ctx = &m.enemies[0].main.ctx;
        assert_eq!((ctx.flt(V_FLT0), ctx.vars[V_INT0].cast_signed()), (f, i));
        assert_eq!(sys.rng.state, rng.state);
    }

    // 07 §10.5, ops 93/94: a spawner with life ≤ 0 reads no argument (no RNG draw from var 10032); ops 90–92 set
    // the manager flag, ops 93/94 leave it alone.
    #[test]
    fn spawn_ops_life_gate() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let rx = 10032.0f32.to_bits().cast_signed();
        for op in [90i16, 94] {
            let args: &[i32] = if op == 94 {
                &[1, rx, 0, 0, 10, 0, 100]
            } else {
                &[1, rx, 0, 10, 0, 100]
            };
            for life in [0, 100] {
                let (mut anm, mut m) = manager(&[&[ins_v(0, op, 2, args)], &[]]);
                fresh_player(sys);
                spawn(&mut m, 0, 0, -1, 0);
                m.enemies[0].life = life;
                let mut r = sys.rng.clone();
                ecl_run(&mut m, &mut anm, 0, sys);
                if life == 0 {
                    assert_eq!(sys.rng.get_random_u16(), r.get_random_u16());
                    assert!(!m.enemies[1].alive());
                    assert_eq!(m.full, op == 90);
                } else {
                    r.get_random_u32();
                    assert_eq!(sys.rng.get_random_u16(), r.get_random_u16());
                    assert!(m.enemies[1].alive());
                }
            }
        }
    }

    // Native 2: edge flips without direction tests; angle only when a branch ran (gravity included).
    #[test]
    fn native2_bounce_no_direction_test() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let mut run = |pos: [f32; 3], vel: [f32; 3], cap: f32| {
            let (mut anm, mut m) = manager(&[&[ins(0, 136, &[2, 0])]]);
            fresh_player(sys);
            spawn(&mut m, 0, 0, -1, 0);
            let e = &mut m.enemies[0];
            (e.pos, e.vel, e.angle) = (pos, vel, 9.0);
            e.main.ctx.vars[V_FLT0 + 6] = 0.5f32.to_bits();
            e.main.ctx.vars[V_FLT0 + 7] = cap.to_bits();
            ecl_run(&mut m, &mut anm, 0, sys);
            (m.enemies[0].vel, m.enemies[0].angle)
        };
        let (v, a) = run([-1.0, 100.0, 0.0], [2.0, 1.0, 0.0], 0.0);
        assert_eq!((v[0], v[1]), (-2.0, 1.0));
        assert_eq!(a, fmath::atan2_f(1.0, -2.0));
        let (v, a) = run([100.0, -65.0, 0.0], [0.0, 3.0, 0.0], 0.0);
        assert_eq!((v[1], a), (-3.0, fmath::atan2_f(-3.0, 0.0)));
        let (v, a) = run([100.0, 100.0, 0.0], [1.0, 1.0, 0.0], 2.0);
        assert_eq!((v[1], a), (1.5, fmath::atan2_f(1.5, 1.0)));
        let (_, a) = run([100.0, 100.0, 0.0], [1.0, 1.0, 0.0], 0.0);
        assert_eq!(a, 9.0);
    }

    // Var 10100: the remaining-time timer +0x108, also with no card active.
    #[test]
    fn var_10100_remaining_timer() {
        let (_, mut m) = manager(&[&[]]);
        let mut rng = crate::rng::Rng::default();
        spawn(&mut m, 0, 0, -1, 0);
        assert_eq!(m.g.spell_remaining.cur, 0);
        m.g.spell_remaining.set(764);
        m.g.spell_remaining.dec(1.0, false);
        let e = m.enemies[0].clone();
        assert!(m.g.spell.is_none());
        assert_eq!(
            var_i(
                &mut m,
                &crate::player::Player::default(),
                None,
                &mut rng,
                &e,
                &e.main.ctx,
                10100,
                0
            ),
            763
        );
        for _ in 0..4 {
            m.g.spell_remaining.dec(0.25, false);
        }
        assert_eq!(
            var_i(
                &mut m,
                &crate::player::Player::default(),
                None,
                &mut rng,
                &e,
                &e.main.ctx,
                10100,
                0
            ),
            762
        );
    }

    fn child_op(op: i16, sub: i32) -> Vec<u8> {
        ins(0, op, &[sub, 0, 0, 10, 0, 100])
    }

    // 07 §10.5: ops 90–92 leave the mode bits e+0x3330 at 0, so a youkai-only time-0 instruction runs in human
    // mode; op 92 writes the follow offset, final pos and bit 9 only after the spawn-time run.
    #[test]
    fn op92_follow_and_mode_bits_after_spawn_run() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let mut youkai_only = ins_v(0, 6, 1, &[10000, 7]);
        youkai_only[9] = 0x4F;
        let (x, y) = (
            5.0f32.to_bits().cast_signed(),
            6.0f32.to_bits().cast_signed(),
        );
        let op92 = ins(0, 92, &[1, x, y, 10, 0, 100]);
        let (mut anm, mut m) = manager(&[&[op92], &[youkai_only], &[]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].pos = [100.0, 50.0, 0.0];
        ecl_run(&mut m, &mut anm, 0, sys);
        let c = &m.enemies[1];
        assert_eq!(c.main.ctx.vars[V_INT0], 7);
        assert_eq!(c.mode_bits, 0);
        assert_eq!(c.pos_offset, [100.0, 50.0, 0.0]);
        assert_eq!(c.final_pos, [105.0, 56.0, 0.0]);
        assert_eq!(c.flags & (A_FOLLOW | A_CONTACT), A_FOLLOW);
    }

    // 07 §10.5: bit 8, bit 11, layer, contact off and aura override the child's time-0 ops; the link is written
    // after its spawn-time run, so var 10096 reads 0 there although the spawner is a root with a child.
    #[test]
    fn child_flags_after_spawn_run() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let child = [
            ins(0, 81, &[2]),
            ins(0, 159, &[5]),
            ins_v(0, 6, 3, &[10000, 10096]),
        ];
        let (mut anm, mut m) = manager(&[&[child_op(90, 1)], &child, &[]]);
        spawn(&mut m, 0, 2, -1, 0);
        spawn(&mut m, 1, 2, -1, 0);
        (m.enemies[0].chain_next, m.enemies[1].chain_prev) = (Some(EnemyIdx(1)), Some(EnemyIdx(0)));
        m.enemies[1].root = Some(EnemyIdx(0));
        m.enemies[0].main.ctx.enter(&m.ecl, 0);
        m.enemies[0].main.ctx.vars[V_INT0] = 7;
        ecl_run(&mut m, &mut anm, 0, sys);
        let c = &m.enemies[2];
        assert!(c.alive());
        assert_eq!(c.main.ctx.vars[V_INT0], 0);
        assert_eq!(
            c.flags & (A_CONTACT | A_MODE_REACT | A_YOUKAI),
            A_MODE_REACT
        );
        assert_eq!(c.layer, 2);
        assert_eq!(
            (c.root, c.chain_prev, c.chain_next),
            (Some(EnemyIdx(0)), Some(EnemyIdx(1)), None)
        );
        assert_eq!(m.enemies[1].chain_next, Some(EnemyIdx(2)));
        assert_eq!(m.enemies[0].children, 1);
        assert_ne!(c.fx_aura, crate::effect::NONE);
        sys.fx.get(c.fx_aura, |x| {
            assert_eq!(x.vm.pending_interrupt, 1);
            assert_eq!(x.vm.flags & spriteengine::F_COLOR2, 0);
        });
    }

    // 07 §10.5: a chained child links the new enemy right after itself and overwrites its own +8.
    #[test]
    fn chained_child_links_after_itself() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[child_op(90, 1)], &[]]);
        for k in 0..3 {
            spawn(&mut m, k, 1, -1, 0);
        }
        (m.enemies[0].chain_next, m.enemies[1].chain_next) = (Some(EnemyIdx(1)), Some(EnemyIdx(2)));
        (m.enemies[1].chain_prev, m.enemies[2].chain_prev) = (Some(EnemyIdx(0)), Some(EnemyIdx(1)));
        (m.enemies[1].root, m.enemies[2].root) = (Some(EnemyIdx(0)), Some(EnemyIdx(0)));
        m.enemies[1].main.ctx.enter(&m.ecl, 0);
        ecl_run(&mut m, &mut anm, 1, sys);
        assert_eq!(m.enemies[1].chain_next, Some(EnemyIdx(3)));
        let c = &m.enemies[3];
        assert_eq!(
            (c.root, c.chain_prev, c.chain_next),
            (Some(EnemyIdx(1)), Some(EnemyIdx(1)), None)
        );
        // The cut-off enemy keeps its +4.
        assert_eq!(m.enemies[2].chain_prev, Some(EnemyIdx(1)));
        assert_eq!((m.enemies[1].children, m.enemies[0].children), (1, 0));
    }

    // 07 §10.5: the aura VM +0x14 (z angular velocity) is negated for an odd slot.
    #[test]
    fn child_aura_odd_slot_negated() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[child_op(90, 1)], &[]]);
        spawn(&mut m, 0, 0, -1, 0);
        ecl_run(&mut m, &mut anm, 0, sys);
        let c = &m.enemies[1];
        assert_eq!(c.slot, 1);
        sys.fx.get(c.fx_aura, |x| {
            assert!(x.vm.angular_vel[2].is_sign_negative());
        });
    }

    // Op 174: interrupt (player mode ≠ 0) + 1, odd slot negates the spin, colour2 untouched; ops 80/81 bit 1
    // switch the aura's colour2 flag.
    #[test]
    fn aura_op174_and_contact_flag() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[
            &[ins(0, 174, &[0]), ins(1, 81, &[2]), ins(2, 80, &[2])],
            &[],
        ]);
        spawn(&mut m, 1, 0, -1, 0);
        m.enemies[1].slot = 1;
        m.g.player_mode = 1;
        ecl_run(&mut m, &mut anm, 1, sys);
        let fx = m.enemies[1].fx_aura;
        assert_ne!(fx, crate::effect::NONE);
        let spin = |m: &EnemyManager, fx: &mut crate::effect::EffectManager| {
            let mut r = (0, 0.0, 0);
            fx.get(m.enemies[1].fx_aura, |x| {
                r = (
                    x.vm.pending_interrupt,
                    x.vm.angular_vel[2],
                    x.vm.flags & spriteengine::F_COLOR2,
                );
            });
            r
        };
        let (int, w, c2) = spin(&m, sys.fx);
        assert_eq!((int, c2), (2, 0));
        assert!(w.is_sign_negative());
        ecl_run(&mut m, &mut anm, 1, sys);
        assert_eq!(spin(&m, sys.fx).2, spriteengine::F_COLOR2);
        ecl_run(&mut m, &mut anm, 1, sys);
        assert_eq!(spin(&m, sys.fx).2, 0);
    }

    // 07 §4.1 step 3: only pos is written; prev pos stays (0, 0, 0), final pos is recomputed by the run.
    #[test]
    fn spawn_keeps_template_prev_pos() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[]]);
        let at = crate::enemy::Spawn {
            sub: 0,
            pos: [100.0, 50.0, 0.0],
            life: 10,
            item: 0,
            score: 100,
            mirror: false,
        };
        let i = m.spawn(&mut anm, at, sys);
        let e = &m.enemies[i.unwrap()];
        assert_eq!(e.prev_pos, [0.0; 3]);
        assert_eq!(e.final_pos, [100.0, 50.0, 0.0]);
    }

    // 07 §9.1 step 1: the filters run on the raw instruction before any argument read, so a skipped bullet op
    // with a `$rand` angle draws nothing; the mode filter tests the enemy's flag A bit 11, not the player's mode.
    #[test]
    fn bullet_filters_before_decode() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let f = |x: f32| x.to_bits().cast_signed();
        let op = |flags: u32| {
            ins_v(
                0,
                96,
                1 << 6,
                &[0, 3, 1, f(2.0), f(1.0), f(10033.0), 0, flags.cast_signed()],
            )
        };
        for (flags, youkai, r2) in [
            (0x8000, false, 0.0),
            (0x10000, true, 0.0),
            (0, false, 1024.0),
        ] {
            let (mut anm, mut m) = manager(&[&[op(flags)]]);
            fresh_player(sys);
            spawn(&mut m, 0, 0, -1, 0);
            m.g.player_mode = 1 - i32::from(youkai);
            m.enemies[0].set_flag(A_YOUKAI, youkai);
            m.enemies[0].nofire_r2 = r2;
            m.enemies[0].pos = [10.0, 20.0, 0.0];
            m.enemies[0].final_pos = [10.0, 20.0, 0.0];
            m.g.player = [30.0, 20.0, 0.0];
            let before = sys.rng.counter;
            ecl_run(&mut m, &mut anm, 0, sys);
            assert_eq!(sys.rng.counter, before, "flags {flags:#x}");
        }
    }

    // 07 §7 op 87: a variable operand is evaluated on boss[slot] (its main context), not on the caller.
    #[test]
    fn op87_reads_var_on_boss() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let f = |x: f32| x.to_bits().cast_signed();
        let (mut anm, mut m) = manager(&[&[ins_v(0, 87, 3, &[f(10016.0), f(10017.0), 1])]]);
        spawn(&mut m, 0, 0, -1, 0);
        spawn(&mut m, 1, 0, -1, 0);
        m.bosses = [Some(EnemyIdx(0)), Some(EnemyIdx(1)), None, None];
        m.enemies[0].main.ctx.set_flt(V_FLT0 + 1, 3.0);
        m.enemies[1].main.ctx.set_flt(V_FLT0 + 1, 7.5);
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!(m.enemies[0].main.ctx.flt(V_FLT0), 7.5);
    }

    // 07 §7 op 87: a literal operand is copied as its raw f32 bits without reading the slot (empty here).
    #[test]
    fn op87_literal_skips_slot() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let f = |x: f32| x.to_bits().cast_signed();
        let (mut anm, mut m) = manager(&[&[
            ins_v(0, 87, 1, &[f(10016.0), f(3.125), 2]),
            ins_v(0, 87, 1, &[f(10017.0), 10082, 2]),
        ]]);
        spawn(&mut m, 0, 0, -1, 0);
        let rng = sys.rng.state;
        ecl_run(&mut m, &mut anm, 0, sys);
        let c = &m.enemies[0].main.ctx;
        assert_eq!(c.flt(V_FLT0), 3.125);
        assert_eq!(c.flt(V_FLT0 + 1).to_bits(), 10082);
        assert_eq!(sys.rng.state, rng);
    }

    // 07 §7 op 87: a variable operand with an empty boss entry leaves the destination alone.
    #[test]
    fn op87_empty_slot_no_write() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let f = |x: f32| x.to_bits().cast_signed();
        let (mut anm, mut m) = manager(&[&[ins_v(0, 87, 3, &[f(10016.0), f(10040.0), 3])]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].main.ctx.set_flt(V_FLT0, -4.0);
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!(m.enemies[0].main.ctx.flt(V_FLT0), -4.0);
    }

    // 07 §7 op 86: with an empty boss entry a global-only id is still read and written; an enemy id is not.
    #[test]
    fn op86_empty_slot_global_id() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[
            ins_v(0, 86, 3, &[10000, 10040, 3]),
            ins_v(0, 86, 3, &[10001, 10008, 3]),
        ]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].main.ctx.set_int(V_INT0 + 1, -9);
        ecl_run(&mut m, &mut anm, 0, sys);
        let c = &m.enemies[0].main.ctx;
        assert_eq!((c.int(V_INT0), c.int(V_INT0 + 1)), (m.g.difficulty, -9));
    }

    // 07 §7 op 121: laser k in startup / active → state 2 (fade) with its timer at 0; a fading, empty or
    // out-of-range slot is left alone.
    #[test]
    fn op121_laser_cancel() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[
            ins(0, 121, &[0]),
            ins(0, 121, &[1]),
            ins(0, 121, &[2]),
            ins(0, 121, &[3]),
            ins(0, 121, &[40]),
        ]]);
        spawn(&mut m, 0, 0, -1, 0);
        let b = crate::bm!(sys);
        for (k, state) in [(0usize, 0u8), (1, 1), (2, 2)] {
            let l = &mut b.lasers[k + 5];
            (l.alive, l.state) = (true, state);
            l.timer.set(17);
            m.enemies[0].lasers[k] = Some(k + 5);
        }
        b.lasers[9].state = 1;
        m.enemies[0].lasers[3] = Some(9);
        ecl_run(&mut m, &mut anm, 0, sys);
        let b = crate::bm!(sys);
        for (k, l) in b.lasers.iter().enumerate().skip(5).take(2) {
            assert_eq!((l.state, l.timer.cur), (2, 0), "slot {k}");
            assert_eq!(l.timer.frac, 0.0);
        }
        assert_eq!((b.lasers[7].state, b.lasers[7].timer.cur), (2, 17));
        assert_eq!(b.lasers[9].state, 1);
    }

    // 07 §12 native 18: game speed := 1 / arg.
    #[test]
    fn native18_sets_game_speed() {
        for arg in [1, 3, 4] {
            let mut ts = ts();
            let sys = &mut ts.sys();
            let (mut anm, mut m) = manager(&[&[ins(0, 136, &[18, arg])]]);
            spawn(&mut m, 0, 0, -1, 0);
            ecl_run(&mut m, &mut anm, 0, sys);
            assert_eq!(anm.speed, 1.0 / arg as f32, "arg {arg}");
        }
    }

    // 07 §12 native 25 (and 09 §6.1): boxes 590 long from the final pos, heights 288 (hit) / 224 (graze, only
    // when the e+0x2E14 timer changed to a multiple of 12).
    #[test]
    fn native25_laser_box() {
        let run = |player_y: f32, timer: (i32, i32)| {
            let mut ts = ts();
            let sys = &mut ts.sys();
            let (mut anm, mut m) = manager(&[&[ins(0, 136, &[25, 0])]]);
            spawn(&mut m, 0, 0, -1, 0);
            let e = &mut m.enemies[0];
            (e.pos, e.pos_offset) = ([100.0, 100.0, 0.0], [0.0, 50.0, 0.0]);
            (e.boss_timer.prev, e.boss_timer.cur) = timer;
            let pl = crate::pl!(sys);
            pl.pos = [300.0, player_y, 0.0];
            ecl_run(&mut m, &mut anm, 0, sys);
            let pl = crate::pl!(sys);
            (pl.hits, pl.grazes)
        };
        // Half height 144 around y 150 (final pos): a hit; from pos (y 100) it would miss.
        assert_eq!(run(150.0 + 130.0, (0, 0)), (1, 0));
        assert_eq!(run(150.0 - 143.0, (0, 0)), (1, 0));
        // Outside the big box, inside small half 112 + graze margin 48.
        assert_eq!(run(150.0 + 150.0, (11, 12)), (0, 1));
        assert_eq!(run(150.0 + 150.0, (12, 12)), (0, 0));
        assert_eq!(run(150.0 + 150.0, (12, 13)), (0, 0));
        assert_eq!(run(150.0 + 165.0, (11, 12)), (0, 0));
    }

    fn spell_bg_stage(ts: &mut crate::app::TestSys) {
        let std = crate::stage::Std {
            quad_count: 0,
            bgm: Default::default(),
            objects: Vec::new(),
            instances: Vec::new(),
            script: Vec::new(),
        };
        let mut st = crate::stage::Stage::new(0, std);
        *st.spell_vms_mut() = vec![crate::spriteengine::Sprite::default(); 2];
        ts.stage = Some(Box::new(st));
    }

    fn spell_bg_interrupts(sys: &mut crate::app::Sys) -> Vec<u16> {
        let st = sys.stage.as_deref_mut().unwrap();
        st.spell_vms_mut()
            .iter()
            .map(|v| v.pending_interrupt)
            .collect()
    }

    // 07 §12 native 26: freeze byte 0x160F534 := low byte of arg; spell-background VMs interrupt 2 when it is
    // non-zero, else 1.
    #[test]
    fn native26_freeze_byte() {
        for (arg, byte, k) in [
            (1, 1, 2),
            (0x101, 1, 2),
            (0x100, 0, 1),
            (0, 0, 1),
            (-1, 0xFF, 2),
        ] {
            let mut ts = ts();
            spell_bg_stage(&mut ts);
            let sys = &mut ts.sys();
            *sys.timer_pause = 7;
            let (mut anm, mut m) = manager(&[&[ins(0, 136, &[26, arg])]]);
            spawn(&mut m, 0, 0, -1, 0);
            ecl_run(&mut m, &mut anm, 0, sys);
            assert_eq!(*sys.timer_pause, byte, "arg {arg:#x}");
            assert_eq!(spell_bg_interrupts(sys), [k, k], "arg {arg:#x}");
        }
    }

    // 07 §12 native 27: each live bullet with flag 0x100000 spawns enemy sub = var 10038 at its position, life
    // 800, item −2, score 10, its var 10016 = the bullet angle; the flag is cleared.
    // SPEC-GAP: native 27 state test (free bullets), spawn z and spawn order vs flag clear are not specified.
    #[test]
    fn native27_spawn_from_marked() {
        let mut ts = ts();
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[27, 0])], &[]]);
        spawn(&mut m, 0, 0, -1, 0);
        m.enemies[0].main.ctx.set_int(V_INT1 + 2, 1);
        let b = crate::bm!(sys);
        for (k, (x, a, flags)) in [
            (10.0, 0.5, 0x10_0001),
            (20.0, 1.0, 1),
            (30.0, -2.0, 0x10_0000),
        ]
        .into_iter()
        .enumerate()
        {
            let bl = &mut b.bullets[k * 3];
            (bl.state, bl.flags, bl.pos, bl.angle) = (1, flags, [x, x + 1.0, 0.0], a);
        }
        ecl_run(&mut m, &mut anm, 0, sys);
        let b = crate::bm!(sys);
        assert_eq!(
            [b.bullets[0].flags, b.bullets[3].flags, b.bullets[6].flags],
            [1, 1, 0]
        );
        let spawned: Vec<_> = m.enemies[1..4]
            .iter()
            .filter(|e| e.alive())
            .map(|e| {
                (
                    e.main.ctx.sub,
                    [e.pos[0], e.pos[1]],
                    e.life,
                    e.item,
                    e.score,
                    e.main.ctx.flt(V_FLT0),
                )
            })
            .collect();
        assert_eq!(
            spawned,
            [
                (1, [10.0, 11.0], 800, -2, 10, 0.5),
                (1, [30.0, 31.0], 800, -2, 10, -2.0)
            ]
        );
    }

    // Bullet VM0s of slot 0 get a file with 0x70 sprites so `AnmLoaded::SetSprite` succeeds.
    fn sprite_file(anm: &mut SpriteEngine) {
        let sprites = (0..0x70)
            .map(|id| crate::spritedraw::AnmSprite {
                id,
                x: 0.0,
                y: 0.0,
                w: 16.0,
                h: 16.0,
            })
            .collect();
        let chunk = crate::spritedraw::Chunk {
            name: "t".into(),
            width: 256,
            height: 256,
            sprites,
            scripts: Vec::new(),
            has_texture: false,
        };
        anm.insert(0, "t", vec![chunk], |_| crate::out::drawlist::TexId(0));
    }

    // 07 §12 natives 28 / 29: 28 sets speed 1/arg first, interrupt 2, live velocities × the new speed, +0x218 :=
    // sprite and sprites 0x60–0x6F → 0x6F; 29 scales by 1/speed, restores only sprites in 0x60–0x6F from +0x218
    // (a bullet spawned while slowed gets its template sprite), sets App flag 0x20 when 1/arg < 1, speed 1,
    // interrupt 1.
    #[test]
    fn native28_29_slow_down_and_undo() {
        let mut ts = ts();
        spell_bg_stage(&mut ts);
        let sys = &mut ts.sys();
        let (mut anm, mut m) = manager(&[&[ins(0, 136, &[28, 4])]]);
        sprite_file(&mut anm);
        spawn(&mut m, 0, 0, -1, 0);
        let b = crate::bm!(sys);
        for (k, (state, sprite)) in [(1, 0x64), (1, 0x20), (0, 0x64)].into_iter().enumerate() {
            let bl = &mut b.bullets[k];
            (bl.state, bl.vel) = (state, [2.0, 4.0, 0.5]);
            bl.vms[0].sprite_index = sprite;
        }
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!(anm.speed, 0.25);
        assert_eq!(spell_bg_interrupts(sys), [2, 2]);
        let b = crate::bm!(sys);
        let got = |b: &crate::bullet::BulletManager, k: usize| {
            let x = &b.bullets[k];
            (x.vel, x.vms[0].sprite_index, x.saved_sprite)
        };
        assert_eq!(got(b, 0), ([0.5, 1.0, 0.125], 0x6F, 0x64));
        assert_eq!(got(b, 1), ([0.5, 1.0, 0.125], 0x20, 0x20));
        assert_eq!(got(b, 2), ([2.0, 4.0, 0.5], 0x64, 0));
        // Spawned while slowed: its +0x218 is the template sprite.
        let bl = &mut b.bullets[3];
        (bl.state, bl.vel, bl.saved_sprite) = (1, [1.0, 0.0, 0.0], 0x22);
        bl.vms[0].sprite_index = 0x65;

        let (_, mut m) = manager(&[&[ins(0, 136, &[29, 2])]]);
        spawn(&mut m, 0, 0, -1, 0);
        ecl_run(&mut m, &mut anm, 0, sys);
        assert_eq!((anm.speed, anm.slowdown_restore), (1.0, true));
        assert_eq!(spell_bg_interrupts(sys), [1, 1]);
        let b = crate::bm!(sys);
        assert_eq!(got(b, 0), ([2.0, 4.0, 0.5], 0x64, 0x64));
        assert_eq!(got(b, 1), ([2.0, 4.0, 0.5], 0x20, 0x20));
        assert_eq!(got(b, 3), ([4.0, 0.0, 0.0], 0x22, 0x22));

        // 1/arg = 1 is not < 1: the App flag stays as it was.
        for arg in [1, 0x7FFF] {
            let mut anm = SpriteEngine::default();
            anm.speed = 0.5;
            let (_, mut m) = manager(&[&[ins(0, 136, &[29, arg])]]);
            spawn(&mut m, 0, 0, -1, 0);
            ecl_run(&mut m, &mut anm, 0, sys);
            assert_eq!(anm.slowdown_restore, arg != 1, "arg {arg}");
        }
    }
}
