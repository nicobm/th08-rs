//! RNG `g_Rng` 0x164D520 (11 §1.1–§1.3).

// 16-bit state, rotate-left-2 of (s ^ 0x9630) − 0x6553; a draw counter that never affects values.
#[derive(Clone, Default)]
pub struct Rng {
    // +0 state `s`; Rng::GetSeed/SetSeed 0x453C20/0x453BE0.
    pub state: u16,
    // +4 GetRandomU16 call counter; reset every frame by the replay hook (11 §1.4).
    pub counter: u32,
    // Port-only: every GetRandomU16 since seeding, never reset; the traces' `rng_ctr` column (11 §1.4).
    pub total: u32,
    // Debug only (TH08_SESSION_RNG, demosync): a backtrace per GetRandomU16 while `Some`; not game state, not in Debug.
    pub trace: Option<Vec<String>>,
}

impl std::fmt::Debug for Rng {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rng")
            .field("state", &self.state)
            .field("counter", &self.counter)
            .field("total", &self.total)
            .finish()
    }
}

impl Rng {
    pub fn seeded(state: u16) -> Self {
        Self {
            state,
            ..Self::default()
        }
    }

    // Boot seed (0x4464C8): (u16) timeGetTime() = the host's `boot_clock_ms`; `TH08_SEED` fixes it for
    // reproducible runs.
    pub fn boot(seed: Option<u16>, clock_ms: u32) -> Self {
        Self::seeded(seed.unwrap_or(clock_ms as u16))
    }

    // Rng::GetRandomU16 0x43ECC0.
    pub fn get_random_u16(&mut self) -> u16 {
        if let Some(t) = &mut self.trace {
            t.push(std::backtrace::Backtrace::force_capture().to_string());
        }
        let t = (self.state ^ 0x9630).wrapping_sub(0x6553);
        self.state = t.rotate_left(2);
        self.counter = self.counter.wrapping_add(1);
        self.total = self.total.wrapping_add(1);
        self.state
    }

    // Rng::GetRandomU32 0x43ED20: the first GetRandomU16 is the high half.
    pub fn get_random_u32(&mut self) -> u32 {
        let hi = u32::from(self.get_random_u16());
        let lo = u32::from(self.get_random_u16());
        hi << 16 | lo
    }

    // Rng::GetRandomF32ZeroToOne 0x43ED50; single-precision division (x87 CW 0x007F): values ≥ 0xFFFFFF80 round to 1.0.
    pub fn get_random_f32_zero_to_one(&mut self) -> f32 {
        self.get_random_u32() as f32 / 4_294_967_296.0
    }

    // Rng::GetRandomU32InRange 0x406EF0: unsigned modulus; n == 0 returns 0 without drawing.
    pub fn get_random_u32_in_range(&mut self, n: i32) -> i32 {
        if n == 0 {
            0
        } else {
            (self.get_random_u32() % n.cast_unsigned()).cast_signed()
        }
    }

    // Rng::GetRandomU16InRange 0x410C00: n == 0 returns 0 without drawing.
    pub fn get_random_u16_in_range(&mut self, n: u16) -> u16 {
        if n == 0 { 0 } else { self.get_random_u16() % n }
    }

    // Rng::GetRandomF32MinusOneToOne 0x43ED80: GetRandomU32 / 2^31 − 1, in [−1, 1].
    pub fn get_random_f32_minus_one_to_one(&mut self) -> f32 {
        self.get_random_u32() as f32 / 2_147_483_648.0 - 1.0
    }
}

// The savers' random bytes are Rng::GetRandomU16InRange(256) draws (15 §2.1, §3.6).
impl crate::formats::ByteSource for Rng {
    fn next_byte(&mut self) -> u8 {
        self.get_random_u16_in_range(256) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence() {
        let mut r = Rng::seeded(0);
        let t = 0x9630u16.wrapping_sub(0x6553);
        assert_eq!(r.get_random_u16(), t.rotate_left(2));
        let mut a = Rng::seeded(1234);
        let mut b = Rng::seeded(1234);
        let hi = u32::from(b.get_random_u16());
        let lo = u32::from(b.get_random_u16());

        assert_eq!(a.get_random_u32(), hi << 16 | lo);
        assert_eq!(a.counter, 2);
        assert_eq!(Rng::seeded(5).get_random_u32_in_range(0), 0);
        assert!((0..1000).all(|_| a.get_random_f32_zero_to_one() <= 1.0 && a.get_random_f32_minus_one_to_one() >= -1.0));
    }
}
