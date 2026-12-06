use super::days_from_civil;

const QUARTER_HOUR: i64 = 15 * 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offset(pub i64);

pub fn local_offset(utc_epoch: i64, local: [i64; 6]) -> Offset {
    let [year, month, day, hour, minute, second] = local;
    let naive = days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second;
    let raw = naive - utc_epoch;
    Offset((raw + QUARTER_HOUR / 2).div_euclid(QUARTER_HOUR) * QUARTER_HOUR)
}
