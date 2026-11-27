use std::io::{self, Read};

pub fn read_value(mut input: impl Read) -> io::Result<u8> {
    let mut byte = [0];
    input.read_exact(&mut byte)?;
    Ok(byte[0])
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_first_byte_from_a_simulated_input() {
        assert_eq!(super::read_value([42, 17].as_slice()).unwrap(), 42);
    }
}
