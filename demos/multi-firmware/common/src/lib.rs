#![no_std]

pub fn value() -> u8 {
    42
}

#[cfg(test)]
mod tests {
    #[test]
    fn supplies_the_board_example_value() {
        assert_eq!(super::value(), 42);
    }
}
