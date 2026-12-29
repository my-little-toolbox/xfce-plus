//! Decompresses the "implode" format of the PKWARE Data Compression Library.

/// Code lengths of the symbols, packed as `(count - 1) << 4 | length`.
const LENGTHS: [u8; 6] = [2, 35, 36, 53, 38, 23];
const DISTANCES: [u8; 7] = [2, 20, 53, 230, 247, 151, 248];

const LENGTH_BASE: [usize; 16] = [3, 2, 4, 5, 6, 7, 8, 9, 10, 12, 16, 24, 40, 72, 136, 264];
const LENGTH_EXTRA: [u32; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
const END: usize = 519;
const MAX_BITS: usize = 15;

struct Huffman {
    counts: [usize; MAX_BITS + 1],
    symbols: Vec<usize>,
}

impl Huffman {
    fn new(packed: &[u8]) -> Self {
        let lengths: Vec<usize> = packed
            .iter()
            .flat_map(|byte| {
                std::iter::repeat_n(usize::from(byte & 15), usize::from(byte >> 4) + 1)
            })
            .collect();
        let mut counts = [0; MAX_BITS + 1];
        for &length in &lengths {
            counts[length] += 1;
        }
        let mut symbols: Vec<usize> = (0..lengths.len()).collect();
        symbols.sort_by_key(|&symbol| lengths[symbol]);
        Self { counts, symbols }
    }
}

struct Bits<'a> {
    data: &'a [u8],
    position: usize,
}

impl Bits<'_> {
    fn bit(&mut self) -> Option<usize> {
        let byte = self.data.get(self.position / 8)?;
        let bit = byte >> (self.position % 8) & 1;
        self.position += 1;
        Some(usize::from(bit))
    }

    fn bits(&mut self, count: u32) -> Option<usize> {
        (0..count).try_fold(0, |value, shift| Some(value | self.bit()? << shift))
    }

    /// Codes are stored inverted, from their most significant bit.
    fn symbol(&mut self, huffman: &Huffman) -> Option<usize> {
        let (mut code, mut first, mut index) = (0, 0, 0);
        for &count in &huffman.counts[1..] {
            code |= self.bit()? ^ 1;
            if code < first + count {
                return huffman.symbols.get(index + code - first).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

/// Decompresses `data`, up to `limit` bytes. Only uncoded literals are handled,
/// the coded ones being for text.
pub fn explode(data: &[u8], limit: usize) -> Option<Vec<u8>> {
    let (&[literals, dictionary], data) = data.split_first_chunk()?;
    if literals != 0 || !(4..=6).contains(&dictionary) {
        return None;
    }
    let lengths = Huffman::new(&LENGTHS);
    let distances = Huffman::new(&DISTANCES);
    let mut bits = Bits { data, position: 0 };
    let mut output = Vec::new();
    while output.len() <= limit {
        if bits.bit()? == 0 {
            output.push(bits.bits(8)? as u8);
            continue;
        }
        let symbol = bits.symbol(&lengths)?;
        let length = LENGTH_BASE[symbol] + bits.bits(LENGTH_EXTRA[symbol])?;
        if length == END {
            return Some(output);
        }
        let low = if length == 2 {
            2
        } else {
            u32::from(dictionary)
        };
        let distance = (bits.symbol(&distances)? << low) + bits.bits(low)? + 1;
        let start = output.len().checked_sub(distance)?;
        for index in start..start + length {
            output.push(output[index]);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_and_ends() {
        let data = [0x00, 0x04, 0x82, 0x24, 0x25, 0x8f, 0x80, 0x7f];
        assert_eq!(explode(&data, 100).unwrap(), b"AIAIAIAIAIAIA");
        assert_eq!(explode(&data, 5), None);
        assert_eq!(explode(&data[..5], 100), None);
    }
}
