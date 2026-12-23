//! Rust translation of nlohmann/json 3.11.3 detail/conversions/to_chars.hpp.
//! SPDX-License-Identifier: MIT
//! Copyright 2009 Florian Loitsch and 2013–2023 Niels Lohmann.
//! See licenses/GRISU-MIT.txt. This spelling matters because validation prints
//! the JSON value in its error, and shortest-decimal routines can disagree.
use crate::grisu_powers::POWERS;
#[derive(Clone, Copy)]
struct Diy {
    f: u64,
    e: i32,
}
impl Diy {
    fn norm(self) -> Self {
        let n = self.f.leading_zeros();
        Self {
            f: self.f << n,
            e: self.e - n as i32,
        }
    }
    fn times(self, other: Self) -> Self {
        let product = u128::from(self.f) * u128::from(other.f);
        Self {
            f: ((product + (1u128 << 63)) >> 64) as u64,
            e: self.e + other.e + 64,
        }
    }
}
fn round(out: &mut [u8], dist: u64, delta: u64, mut rest: u64, ten: u64) {
    while rest < dist
        && delta - rest >= ten
        && (rest + ten < dist || dist - rest > rest + ten - dist)
    {
        *out.last_mut().unwrap() -= 1;
        rest += ten;
    }
}
pub(super) fn digits(x: f64) -> (String, i32) {
    debug_assert!(x > 0.0 && x.is_finite());
    let bits = x.to_bits();
    let frac = bits & ((1u64 << 52) - 1);
    let exp = (bits >> 52) as i32;
    let value = if exp == 0 {
        Diy { f: frac, e: -1074 }
    } else {
        Diy {
            f: frac + (1u64 << 52),
            e: exp - 1075,
        }
    };
    let lo = if frac == 0 && exp > 1 {
        Diy {
            f: 4 * value.f - 1,
            e: value.e - 2,
        }
    } else {
        Diy {
            f: 2 * value.f - 1,
            e: value.e - 1,
        }
    };
    let hi = Diy {
        f: 2 * value.f + 1,
        e: value.e - 1,
    }
    .norm();
    let lo = Diy {
        f: lo.f << (lo.e - hi.e),
        e: hi.e,
    };
    let f = -60 - hi.e - 1;
    let k = (f * 78913) / (1 << 18) + i32::from(f > 0);
    let (sig, ce, dec) = POWERS[((300 + k + 7) / 8) as usize];
    let pow = Diy { f: sig, e: ce };
    let mid = value.norm().times(pow);
    let upper = hi.times(pow);
    let lower = lo.times(pow);
    let rshift = -upper.e;
    let one = 1u64 << rshift;
    let upper = upper.f - 1;
    let lower = lower.f + 1;
    let mut delta = upper - lower;
    let mut dist = upper - mid.f;
    let mut int = (upper >> rshift) as u32;
    let mut fract = upper & (one - 1);
    let mut places = int.ilog10() as i32 + 1;
    let mut factor = 10u32.pow((places - 1) as u32);
    let mut buf = Vec::with_capacity(18);
    let mut decimal = -dec;
    while places > 0 {
        buf.push(b'0' + (int / factor) as u8);
        int %= factor;
        places -= 1;
        let rest = (u64::from(int) << rshift) + fract;
        if rest <= delta {
            decimal += places;
            round(&mut buf, dist, delta, rest, u64::from(factor) << rshift);
            return (String::from_utf8(buf).unwrap(), decimal);
        }
        factor /= 10;
    }
    loop {
        fract *= 10;
        buf.push(b'0' + (fract >> rshift) as u8);
        fract &= one - 1;
        decimal -= 1;
        delta *= 10;
        dist *= 10;
        if fract <= delta {
            break;
        }
    }
    round(&mut buf, dist, delta, fract, one);
    (String::from_utf8(buf).unwrap(), decimal)
}
