#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    pub hot: f32,
    pub on: f32,
}

impl Phase {
    pub fn settled(hot: bool, on: bool) -> Self {
        Self {
            hot: f32::from(u8::from(hot)),
            on: f32::from(u8::from(on)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settled_snaps_to_the_ends() {
        assert_eq!(Phase::settled(false, false), Phase { hot: 0.0, on: 0.0 });
        assert_eq!(Phase::settled(true, false), Phase { hot: 1.0, on: 0.0 });
        assert_eq!(Phase::settled(false, true), Phase { hot: 0.0, on: 1.0 });
    }
}
