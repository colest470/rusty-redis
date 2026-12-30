use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub fn setbit(
    args: &[String],
    set_hash: &Arc<Mutex<HashMap<String, String>>>,
) -> Result<u8, &'static str> {
    if args.len() != 4 {
        return Err("ERR wrong number of arguments for 'setbit' command");
    }

    let offset = args[2]
        .parse::<u32>()
        .map_err(|_| "ERR bit offset is not an integer or out of range")? as usize;
    let value = args[3]
        .parse::<u8>()
        .ok()
        .filter(|value| *value <= 1)
        .ok_or("ERR bit is not an integer or out of range")?;

    let byte_index = offset / 8;
    let bit_mask = 1 << (7 - offset % 8);
    let mut values = set_hash.lock().unwrap();
    let stored_value = values.entry(args[1].clone()).or_default();
    let mut bytes = stored_value.as_bytes().to_vec();
    if bytes.len() <= byte_index {
        bytes.resize(byte_index + 1, 0);
    }

    let original = u8::from(bytes[byte_index] & bit_mask != 0);
    if value == 1 {
        bytes[byte_index] |= bit_mask;
    } else {
        bytes[byte_index] &= !bit_mask;
    }
    *stored_value = String::from_utf8_lossy(&bytes).into_owned();

    Ok(original)
}

pub fn getbit(
    args: &[String],
    set_hash: &Arc<Mutex<HashMap<String, String>>>,
) -> Result<u8, &'static str> {
    if args.len() != 3 {
        return Err("ERR wrong number of arguments for 'getbit' command");
    }

    let offset = args[2]
        .parse::<u32>()
        .map_err(|_| "ERR bit offset is not an integer or out of range")? as usize;
    let byte_index = offset / 8;
    let bit_mask = 1 << (7 - offset % 8);
    let values = set_hash.lock().unwrap();

    Ok(values
        .get(&args[1])
        .and_then(|value| value.as_bytes().get(byte_index))
        .map_or(0, |byte| u8::from(byte & bit_mask != 0)))
}

pub fn strlen(
    args: &[String],
    set_hash: &Arc<Mutex<HashMap<String, String>>>,
) -> Result<usize, &'static str> {
    if args.len() != 2 {
        return Err("ERR wrong number of arguments for 'strlen' command");
    }

    let values = set_hash.lock().unwrap();
    Ok(values.get(&args[1]).map_or(0, String::len))
}

pub fn bitcount(
    args: &[String],
    set_hash: &Arc<Mutex<HashMap<String, String>>>,
) -> Result<u32, &'static str> {
    if args.len() != 2 && args.len() != 4 {
        return Err("ERR wrong number of arguments for 'bitcount' command");
    }

    let range = if args.len() == 4 {
        let start = args[2]
            .parse::<usize>()
            .map_err(|_| "ERR value is not an integer or out of range")?;
        let end = args[3]
            .parse::<usize>()
            .map_err(|_| "ERR value is not an integer or out of range")?;
        Some((start, end))
    } else {
        None
    };

    let values = set_hash.lock().unwrap();
    let Some(value) = values.get(&args[1]) else {
        return Ok(0);
    };
    let bytes = value.as_bytes();

    let bytes = if let Some((start, end)) = range {
        if start > end || start >= bytes.len() {
            return Ok(0);
        }
        &bytes[start..=end.min(bytes.len() - 1)]
    } else {
        bytes
    };

    Ok(bytes.iter().map(|byte| byte.count_ones()).sum())
}
