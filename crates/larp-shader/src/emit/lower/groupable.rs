{
    use super::shader::{CONSTANTS_REACH, RAW_ACCESS_LIMIT};
    const { assert!(CONSTANTS_REACH < RAW_ACCESS_LIMIT as u64) }
    let last = u64::from(max_offset) + 4 * u64::from(count - 1);
    last + 12 <= u64::from(RAW_ACCESS_LIMIT) && last + CONSTANTS_REACH <= u64::from(u32::MAX)
}
