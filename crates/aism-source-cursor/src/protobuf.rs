//! A minimal protobuf reader for the CLI root blob (ADR-0015). It reads
//! varints and length-delimited fields only; nothing else is interpreted.

/// The ids (lowercase hex) of the 32-byte length-delimited values in field 1,
/// in the order they appear. `None` when the bytes are not valid protobuf.
pub(crate) fn field1_refs(blob: &[u8]) -> Option<Vec<String>> {
    let mut refs = Vec::new();
    let mut i = 0;
    while i < blob.len() {
        let tag = varint(blob, &mut i)?;
        let (field, wire) = (tag >> 3, tag & 7);
        match wire {
            0 => {
                varint(blob, &mut i)?;
            }
            1 => i = i.checked_add(8).filter(|&e| e <= blob.len())?,
            5 => i = i.checked_add(4).filter(|&e| e <= blob.len())?,
            2 => {
                let len = usize::try_from(varint(blob, &mut i)?).ok()?;
                let end = i.checked_add(len).filter(|&e| e <= blob.len())?;
                if field == 1 && len == 32 {
                    refs.push(hex(&blob[i..end]));
                }
                i = end;
            }
            _ => return None,
        }
    }
    Some(refs)
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*i)?;
        *i += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Decodes an even-length hex string. `None` for odd length or other characters.
pub(crate) fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(num: u8, bytes: &[u8]) -> Vec<u8> {
        let mut v = vec![(num << 3) | 2, bytes.len() as u8];
        v.extend_from_slice(bytes);
        v
    }

    #[test]
    fn reads_only_32_byte_values_of_field_1_in_order() {
        let a = [0xab; 32];
        let b = [0x01; 32];
        let mut blob = field(1, &a);
        blob.extend(field(3, &[7; 32])); // another field: ignored
        blob.extend(field(1, &[9; 5])); // wrong length: ignored
        blob.extend([0x50, 0x2a]); // field 10, varint
        blob.extend(field(1, &b));
        assert_eq!(field1_refs(&blob), Some(vec![hex(&a), hex(&b)]));
    }

    #[test]
    fn skips_fixed_width_fields() {
        let mut blob = vec![(2 << 3) | 1];
        blob.extend([0; 8]);
        blob.push((3 << 3) | 5);
        blob.extend([0; 4]);
        blob.extend(field(1, &[1; 32]));
        assert_eq!(field1_refs(&blob), Some(vec![hex(&[1; 32])]));
    }

    #[test]
    fn rejects_truncated_and_unknown_wire_types() {
        assert_eq!(field1_refs(&[0x0a, 0x20, 1, 2]), None, "length beyond end");
        assert_eq!(field1_refs(&[0x0b]), None, "wire type 3");
        assert_eq!(field1_refs(&[0x08]), None, "varint cut off");
        assert_eq!(field1_refs(&[0x09, 1, 2]), None, "fixed64 cut off");
        assert_eq!(field1_refs(&[0x0d, 1]), None, "fixed32 cut off");
        assert_eq!(field1_refs(&[]), Some(vec![]));
    }

    #[test]
    fn lengths_that_need_more_than_one_varint_byte_are_read() {
        // A 200-byte value in field 3 (length varint: 0xc8 0x01), then a ref.
        let mut blob = vec![(3 << 3) | 2, 0xc8, 0x01];
        blob.extend([0u8; 200]);
        blob.extend(field(1, &[5; 32]));
        assert_eq!(field1_refs(&blob), Some(vec![hex(&[5; 32])]));
        // A varint field value over 127 is skipped as a whole.
        let mut blob = vec![(10 << 3), 0xac, 0x02];
        blob.extend(field(1, &[6; 32]));
        assert_eq!(field1_refs(&blob), Some(vec![hex(&[6; 32])]));
    }

    #[test]
    fn hex_round_trips() {
        assert_eq!(unhex("00ff10"), Some(vec![0, 255, 16]));
        assert_eq!(hex(&[0, 255, 16]), "00ff10");
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }
}
