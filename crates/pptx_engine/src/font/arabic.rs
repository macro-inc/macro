//! Arabic joining types (Unicode `Joining_Type`). Shaping itself (joining
//! forms, lam-alef, marks) runs the face's OpenType tables
//! ([`super::shaping`]); layout uses the joining type to tell Arabic letters
//! from the spaces and marks around them.

/// How a character joins its neighbours (Unicode `Joining_Type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joining {
    /// Joins on both sides (beh, seen, lam...).
    Dual,
    /// Joins only the preceding letter (alef, dal, reh, waw...).
    Right,
    /// Joins on both sides without changing shape (tatweel, ZWJ).
    Causing,
    /// Does not take part: joining continues across it (vowel marks).
    Transparent,
    /// Breaks joining.
    None,
}

/// The joining type of a character.
pub fn joining(c: char) -> Joining {
    let u = c as u32;
    match u {
        0x064B..=0x065F
        | 0x0670
        | 0x0610..=0x061A
        | 0x06D6..=0x06DC
        | 0x06DF..=0x06E4
        | 0x06E7
        | 0x06E8
        | 0x06EA..=0x06ED
        | 0x08D3..=0x08E1
        | 0x08E3..=0x08FF => Joining::Transparent,
        0x0640 | 0x200D => Joining::Causing,
        0x0622..=0x0625
        | 0x0627
        | 0x0629
        | 0x062F..=0x0632
        | 0x0648
        | 0x0671..=0x0673
        | 0x0675..=0x0677
        | 0x0688..=0x0699
        | 0x06C0
        | 0x06C3..=0x06CB
        | 0x06CD
        | 0x06CF
        | 0x06D2
        | 0x06D3
        | 0x06D5
        | 0x06EE
        | 0x06EF
        | 0x0759..=0x075B
        | 0x076B
        | 0x076C
        | 0x0771
        | 0x0773
        | 0x0774
        | 0x0778
        | 0x0779 => Joining::Right,
        0x0626
        | 0x0628
        | 0x062A..=0x062E
        | 0x0633..=0x063F
        | 0x0641..=0x0647
        | 0x0649
        | 0x064A
        | 0x066E
        | 0x066F
        | 0x0678..=0x0687
        | 0x069A..=0x06BF
        | 0x06C1
        | 0x06C2
        | 0x06CC
        | 0x06CE
        | 0x06D0
        | 0x06D1
        | 0x06FA..=0x06FC
        | 0x06FF
        | 0x0750..=0x0758
        | 0x075C..=0x076A
        | 0x076D..=0x0770
        | 0x0772
        | 0x0775..=0x0777
        | 0x077A..=0x077F => Joining::Dual,
        _ => Joining::None,
    }
}

#[cfg(test)]
mod test;
