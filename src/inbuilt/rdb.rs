use std::collections::HashMap;
use std::fs;
use std::io::{self, Error, ErrorKind};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const RDB_HEADER: &[u8; 9] = b"REDIS0011";
const SELECT_DB: u8 = 0xFE;
const RESIZE_DB: u8 = 0xFB;
const EXPIRE_SECONDS: u8 = 0xFD;
const EXPIRE_MILLISECONDS: u8 = 0xFC;
const EOF: u8 = 0xFF;
const STRING_VALUE: u8 = 0x00;

pub fn load_strings(path: impl AsRef<Path>) -> io::Result<HashMap<String, String>> {
    let contents = fs::read(path)?;
    parse_strings(&contents)
}

fn parse_strings(contents: &[u8]) -> io::Result<HashMap<String, String>> {
    let mut cursor = Cursor::new(contents);
    if cursor.read_exact(RDB_HEADER.len())? != RDB_HEADER {
        return Err(invalid_data("Invalid RDB header"));
    }

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let mut values = HashMap::new();

    loop {
        match cursor.read_u8()? {
            0xFA => {
                cursor.read_string()?;
                cursor.read_string()?;
            }
            SELECT_DB => {
                let database = cursor.read_length()?;
                if cursor.read_u8()? != RESIZE_DB {
                    return Err(invalid_data("Missing RDB database size metadata"));
                }
                cursor.read_length()?;
                cursor.read_length()?;

                loop {
                    let opcode = cursor.peek_u8()?;
                    if opcode == SELECT_DB || opcode == EOF {
                        break;
                    }

                    let expires_at_ms = match opcode {
                        EXPIRE_SECONDS => {
                            cursor.read_u8()?;
                            Some(u64::from(cursor.read_u32_le()?) * 1000)
                        }
                        EXPIRE_MILLISECONDS => {
                            cursor.read_u8()?;
                            Some(cursor.read_u64_le()?)
                        }
                        _ => None,
                    };

                    if cursor.read_u8()? != STRING_VALUE {
                        return Err(invalid_data("Unsupported RDB value type"));
                    }
                    let key = cursor.read_string()?;
                    let value = cursor.read_string()?;

                    if database == 0 && expires_at_ms.is_none_or(|expires_at| expires_at > now_ms) {
                        values.insert(key, value);
                    }
                }
            }
            EOF => break,
            _ => return Err(invalid_data("Unsupported RDB opcode")),
        }
    }

    Ok(values)
}

struct Cursor<'a> {
    contents: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    fn new(contents: &'a [u8]) -> Self {
        Self { contents, position: 0 }
    }

    fn read_exact(&mut self, length: usize) -> io::Result<&'a [u8]> {
        let end = self.position.checked_add(length).ok_or_else(|| invalid_data("RDB length overflow"))?;
        let bytes = self.contents.get(self.position..end).ok_or_else(|| invalid_data("Unexpected end of RDB file"))?;
        self.position = end;
        Ok(bytes)
    }

    fn read_u8(&mut self) -> io::Result<u8> {
        Ok(self.read_exact(1)?[0])
    }

    fn peek_u8(&self) -> io::Result<u8> {
        self.contents.get(self.position).copied().ok_or_else(|| invalid_data("Unexpected end of RDB file"))
    }

    fn read_u32_le(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.read_exact(4)?.try_into().unwrap()))
    }

    fn read_u64_le(&mut self) -> io::Result<u64> {
        Ok(u64::from_le_bytes(self.read_exact(8)?.try_into().unwrap()))
    }

    fn read_length(&mut self) -> io::Result<usize> {
        let first = self.read_u8()?;
        self.read_length_with_first(first)
    }

    fn read_length_with_first(&mut self, first: u8) -> io::Result<usize> {
        match first >> 6 {
            0 => Ok(usize::from(first & 0x3F)),
            1 => {
                let next = self.read_u8()?;
                Ok((usize::from(first & 0x3F) << 8) | usize::from(next))
            }
            2 => {
                let bytes: [u8; 4] = self.read_exact(4)?.try_into().unwrap();
                Ok(u32::from_be_bytes(bytes) as usize)
            }
            _ => Err(invalid_data("Encoded string used where a size was expected")),
        }
    }

    fn read_string(&mut self) -> io::Result<String> {
        let first = self.read_u8()?;
        if first >> 6 == 0b11 {
            let value = match first & 0x3F {
                0 => i64::from(self.read_u8()? as i8),
                1 => i64::from(i16::from_le_bytes(self.read_exact(2)?.try_into().unwrap())),
                2 => i64::from(i32::from_le_bytes(self.read_exact(4)?.try_into().unwrap())),
                _ => return Err(invalid_data("Unsupported encoded RDB string")),
            };
            return Ok(value.to_string());
        }

        let length = self.read_length_with_first(first)?;
        let bytes = self.read_exact(length)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }
}

fn invalid_data(message: &str) -> Error {
    Error::new(ErrorKind::InvalidData, message)
}
