//! The engine computes with integers what a processor computes with floats. Every bit must match.

use engine::number::Number;

struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// An amount such as 1234.56, or a rate such as 0.4.
    fn amount(&mut self, limit: u64) -> f64 {
        let decimals = [1.0, 10.0, 100.0, 1e4, 1e7][(self.next() % 5) as usize];
        let sign = if self.next() % 4 == 0 { -1.0 } else { 1.0 };
        sign * (self.next() % limit) as f64 / decimals
    }

    fn pair(&mut self, turn: u64) -> (f64, f64) {
        let any = |bits| f64::from_bits(bits);
        match turn % 7 {
            // Any two patterns of bits, then two numbers that almost cancel out.
            0 => (any(self.next()), any(self.next())),
            1 => {
                let first = self.next();
                (any(first), any(first ^ (self.next() % 8) ^ (self.next() & 1) << 63))
            }
            _ => (self.amount(2_000_000_000_000), self.amount(2_000_000)),
        }
    }
}

pub fn compare(count: u64) -> bool {
    let mut dice = Dice(88_172_645_463_325_252);
    let mut checks = [("add", 0u64), ("subtract", 0), ("multiply", 0), ("divide", 0), ("less than", 0), ("read", 0), ("15 digits", 0)];
    let mut done = 0;
    for turn in 0..count {
        let (a, b) = dice.pair(turn);
        if !a.is_finite() || !b.is_finite() {
            continue;
        }
        done += 1;
        let (x, y) = (Number::from_bits(a.to_bits()), Number::from_bits(b.to_bits()));
        let mut check = |i: usize, good: bool| {
            if !good {
                checks[i].1 += 1;
                if checks[i].1 <= 3 {
                    println!("{} is wrong for {a:e} and {b:e}", checks[i].0);
                }
            }
        };
        check(0, same(x.add(y), a + b));
        check(1, same(x.sub(y), a - b));
        check(2, same(x.mul(y), a * b));
        check(3, b == 0.0 || same(x.div(y), a / b));
        check(4, x.less_than(y) == (a < b));
        if a != 0.0 && a.abs() > 1e-9 && a.abs() < 1e15 {
            let read = |text: String| Number::parse(text.as_bytes());
            check(5, read(format!("{a}")) == Some(x) && read(format!("{a:e}")) == Some(x));
            // Exactly between two: spreadsheets go up, Rust goes to the even one.
            let exact = format!("{:.60e}", a.abs());
            let tie = exact[16..].split('e').next().unwrap().trim_end_matches('0') == "5";
            check(6, tie || same(x.fifteen_digits(), format!("{a:.14e}").parse().unwrap()));
        }
    }
    println!("{done} draws");
    for (name, errors) in checks {
        println!("{name:>10}: {errors} differences");
    }
    checks.iter().all(|check| check.1 == 0)
}

/// Bit for bit, except that the engine has one zero.
fn same(number: Number, expected: f64) -> bool {
    number.to_bits() == expected.to_bits() || expected == 0.0 && number.is_zero()
}
