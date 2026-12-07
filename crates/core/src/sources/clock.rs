#[derive(Clone, Copy)]
pub struct Zone<'a>(&'a dyn Fn(i64) -> i64);

fn no_offset(_: i64) -> i64 {
    0
}

impl Zone<'static> {
    pub const UTC: Self = Self(&no_offset);
}

impl<'a> Zone<'a> {
    pub fn new(offset_at: &'a dyn Fn(i64) -> i64) -> Self {
        Self(offset_at)
    }

    pub fn offset_at(self, utc: i64) -> i64 {
        (self.0)(utc)
    }

    pub fn to_local(self, utc: i64) -> i64 {
        utc + self.offset_at(utc)
    }

    pub fn to_utc(self, local: i64) -> i64 {
        let near = local - self.offset_at(local);
        local - self.offset_at(near)
    }
}
