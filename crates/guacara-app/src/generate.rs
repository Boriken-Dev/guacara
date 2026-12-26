//! Passwords from the system's randomness.

use alloc::string::String;
use alloc::vec::Vec;

use guatiao::Secret;
use zeroize::Zeroize;

use crate::model::Generating;

const LOWER: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
const UPPER: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &[u8] = b"0123456789";
const SYMBOLS: &[u8] = b"!@#$%^&*";

/// The fewest and the most characters a password has.
pub const LENGTHS: core::ops::RangeInclusive<u32> = 4..=128;

/// Why a password cannot be made as asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The length is outside [`LENGTHS`].
    Length,
    /// No class of characters is chosen.
    NoClass,
    /// The system gave no randomness.
    NoRandomness,
}

/// Random numbers below `bound`, each equally likely: a draw past the last whole multiple of `bound` is drawn again.
struct Draws {
    pool: [u8; 64],
    at: usize,
}

impl Draws {
    fn new() -> Self {
        Self {
            pool: [0; 64],
            at: 64,
        }
    }

    fn below(&mut self, bound: usize) -> Result<usize, Refusal> {
        let bound = u32::try_from(bound).map_err(|_| Refusal::Length)?;
        let limit = u32::MAX - u32::MAX % bound;
        loop {
            if self.at + 4 > self.pool.len() {
                getrandom::fill(&mut self.pool).map_err(|_| Refusal::NoRandomness)?;
                self.at = 0;
            }
            let mut word = [0; 4];
            word.copy_from_slice(&self.pool[self.at..self.at + 4]);
            self.at += 4;
            let draw = u32::from_le_bytes(word);
            if draw < limit {
                return Ok((draw % bound) as usize);
            }
        }
    }
}

impl Drop for Draws {
    fn drop(&mut self) {
        self.pool.zeroize();
    }
}

/// A password as `request` says: `length` characters, at least one of each class chosen, the rest from all of them,
/// in a random order.
///
/// # Errors
///
/// A [`Refusal`] for a length outside [`LENGTHS`], no class chosen, or no randomness from the system.
pub fn password(request: &Generating) -> Result<Secret<String>, Refusal> {
    if !LENGTHS.contains(&request.length) {
        return Err(Refusal::Length);
    }
    let classes: Vec<&[u8]> = [
        (request.lower, LOWER),
        (request.upper, UPPER),
        (request.digits, DIGITS),
        (request.symbols, SYMBOLS),
    ]
    .into_iter()
    .filter_map(|(chosen, class)| chosen.then_some(class))
    .collect();
    if classes.is_empty() {
        return Err(Refusal::NoClass);
    }
    let all: Vec<u8> = classes
        .iter()
        .flat_map(|class| class.iter().copied())
        .collect();
    let length = request.length as usize;
    let mut draws = Draws::new();
    let mut chars = Vec::with_capacity(length);
    for class in &classes {
        chars.push(class[draws.below(class.len())?]);
    }
    while chars.len() < length {
        chars.push(all[draws.below(all.len())?]);
    }
    // Fisher-Yates, so the characters that stand for each class are anywhere.
    for at in (1..chars.len()).rev() {
        let other = draws.below(at + 1)?;
        chars.swap(at, other);
    }
    let text = String::from_utf8(chars).map_err(|error| {
        let mut bytes = error.into_bytes();
        bytes.zeroize();
        Refusal::NoRandomness
    })?;
    Ok(Secret::new(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(length: u32, lower: bool, upper: bool, digits: bool, symbols: bool) -> Generating {
        Generating {
            length,
            lower,
            upper,
            digits,
            symbols,
        }
    }

    #[test]
    fn every_class_chosen_is_there_and_no_other() {
        for _ in 0..200 {
            let made = password(&asked(4, true, true, true, true)).expect("made");
            let text = made.expose();
            assert_eq!(text.len(), 4);
            assert!(text.bytes().any(|c| LOWER.contains(&c)));
            assert!(text.bytes().any(|c| UPPER.contains(&c)));
            assert!(text.bytes().any(|c| DIGITS.contains(&c)));
            assert!(text.bytes().any(|c| SYMBOLS.contains(&c)));
        }
        let digits = password(&asked(30, false, false, true, false)).expect("made");
        assert!(digits.expose().bytes().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn two_passwords_differ() {
        let one = password(&Generating::default()).expect("made");
        let two = password(&Generating::default()).expect("made");
        assert_eq!(one.expose().len(), 20);
        assert_ne!(one.expose(), two.expose());
    }

    #[test]
    fn a_length_out_of_range_or_no_class_is_refused() {
        assert_eq!(
            password(&asked(3, true, true, true, true)).unwrap_err(),
            Refusal::Length
        );
        assert_eq!(
            password(&asked(129, true, true, true, true)).unwrap_err(),
            Refusal::Length
        );
        assert_eq!(
            password(&asked(20, false, false, false, false)).unwrap_err(),
            Refusal::NoClass
        );
    }
}
