//! The faces text is measured in are a port: core reads no font file.

/// One face of a family: its weight and slope, and the font file's bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFace {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub bytes: Vec<u8>,
}

/// The faces a keeper measures text in (the daemon's vendored Roboto, then a
/// family a user installed), as bytes only: an operation builds its measurer
/// from them, so every measurement stays in the core and none happens behind
/// the port. Synchronous: a keeper reads its faces once and holds them.
pub trait FontSupply {
    /// Every face held, the family a text naming none of them is measured in
    /// first. None held: text is measured by the constant-ratio estimate, as
    /// the TypeScript measures it when its faces are missing.
    fn faces(&self) -> &[FontFace];
}
