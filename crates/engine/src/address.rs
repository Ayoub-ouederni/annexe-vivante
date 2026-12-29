//! Stellar addresses, as written in a cell (SEP-23 "strkey").

/// An account (`G...`) or a contract (`C...`), checksum verified.
pub type Address = [u8; 56];

const ACCOUNT: u8 = 6 << 3;
const CONTRACT: u8 = 2 << 3;

/// Checks the checksum, so that a typing mistake cannot send money nowhere.
pub fn parse(text: &[u8]) -> Option<Address> {
    let address: Address = text.trim_ascii().try_into().ok()?;
    let mut bytes = [0u8; 35];
    let (mut buffer, mut bits, mut length) = (0u32, 0, 0);
    for c in address {
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            _ => return None,
        };
        buffer = buffer << 5 | value as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes[length] = (buffer >> bits) as u8;
            length += 1;
            buffer &= (1 << bits) - 1;
        }
    }
    let known = bytes[0] == ACCOUNT || bytes[0] == CONTRACT;
    let checksum = u16::from_le_bytes([bytes[33], bytes[34]]);
    (known && crc16(&bytes[..33]) == checksum).then_some(address)
}

/// CRC-16/XMODEM.
fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0, |crc, byte| {
        (0..8).fold(crc ^ (*byte as u16) << 8, |crc, _| if crc & 0x8000 != 0 { crc << 1 ^ 0x1021 } else { crc << 1 })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_accounts_and_contracts_only() {
        let account = b"GB5BDYC62FAJAAQGPVBFYWTAW4GFXKSTL4SJ5KEP2Y4YGV6DOZJCCI3V";
        assert!(parse(account).is_some());
        assert!(parse(b" GB5BDYC62FAJAAQGPVBFYWTAW4GFXKSTL4SJ5KEP2Y4YGV6DOZJCCI3V\n").is_some());
        assert!(parse(b"CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC").is_some());
        let mut typo = *account;
        typo[10] = b'B';
        assert!(parse(&typo).is_none());
        assert!(parse(b"").is_none());
        // A valid Stellar key, but not one that can hold money.
        assert!(parse(b"TBU2RRGLXH3E5CQHTD3ODLDF2BWDCYUSSBLLZ5GNW7JXHDIYKXZWHXL7").is_none());
        assert!(parse(&account.to_ascii_lowercase()).is_none());
    }
}
