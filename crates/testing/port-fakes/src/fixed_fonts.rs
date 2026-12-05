use whiteboard_ports::{FontFace, FontSupply};

/// The faces a test hands over, answered as given.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FixedFonts {
    faces: Vec<FontFace>,
}

impl FixedFonts {
    /// The faces `faces` holds, in its order.
    #[must_use]
    pub const fn new(faces: Vec<FontFace>) -> Self {
        Self { faces }
    }

    /// A keeper holding no face, shared by every bundle that measures nothing.
    #[must_use]
    pub fn none() -> &'static Self {
        static NONE: FixedFonts = FixedFonts::new(Vec::new());
        &NONE
    }
}

impl FontSupply for FixedFonts {
    fn faces(&self) -> &[FontFace] {
        &self.faces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_answers_the_faces_it_was_given_in_order() {
        let face = |family: &str, bold| FontFace {
            family: family.to_owned(),
            bold,
            italic: false,
            bytes: vec![u8::from(bold)],
        };
        let fonts = FixedFonts::new(vec![face("A", true), face("B", false)]);
        assert_eq!(fonts.faces(), &[face("A", true), face("B", false)]);
        assert!(FixedFonts::none().faces().is_empty());
    }

    #[test]
    fn every_bundle_that_measures_nothing_shares_one_keeper() {
        assert!(std::ptr::eq(FixedFonts::none(), FixedFonts::none()));
    }
}
