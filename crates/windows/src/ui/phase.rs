#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phase {
    pub hot: f32,
    pub on: f32,
}

#[cfg(test)]
impl Phase {
    pub fn settled(hot: bool, on: bool) -> Self {
        Self {
            hot: f32::from(u8::from(hot)),
            on: f32::from(u8::from(on)),
        }
    }
}
