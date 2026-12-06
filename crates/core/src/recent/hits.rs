#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub label: String,
    pub excerpt: String,
    pub app: String,
    pub title: String,
    pub remembered: bool,
    pub window: isize,
}
