use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

static BITMAP_DATA: OnceLock<Mutex<HashMap<String, Vec<u8>>>> = OnceLock::new();

fn bitmap_data() -> &'static Mutex<HashMap<String, Vec<u8>>> {
    BITMAP_DATA.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn clear_bitmap(key: &str) {
    bitmap_data().lock().unwrap().remove(key);
}

fn bytes_for_key(
    key: &str,
    set_hash: &Arc<Mutex<HashMap<String, String>>>,
) -> Option<Vec<u8>> {
    if let Some(bytes) = bitmap_data().lock().unwrap().get(key).cloned() {
        return Some(bytes);
    }
    set_hash.lock().unwrap().get(key).map(|value| value.as_bytes().to_vec())
}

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
    let mut bitmaps = bitmap_data().lock().unwrap();
    let mut bytes = bitmaps
        .entry(args[1].clone())
        .or_insert_with(|| stored_value.as_bytes().to_vec())
        .clone();
    if bytes.len() <= byte_index {
        bytes.resize(byte_index + 1, 0);
    }

    let original = u8::from(bytes[byte_index] & bit_mask != 0);
    if value == 1 {
        bytes[byte_index] |= bit_mask;
    } else {
        bytes[byte_index] &= !bit_mask;
    }
    bitmaps.insert(args[1].clone(), bytes.clone());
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
    let bytes = bytes_for_key(&args[1], set_hash);

    Ok(bytes
        .as_deref()
        .and_then(|value| value.get(byte_index))
        .map_or(0, |byte| u8::from(byte & bit_mask != 0)))
}

pub fn strlen(
    args: &[String],
    set_hash: &Arc<Mutex<HashMap<String, String>>>,
) -> Result<usize, &'static str> {
    if args.len() != 2 {
        return Err("ERR wrong number of arguments for 'strlen' command");
    }

    Ok(bytes_for_key(&args[1], set_hash).map_or(0, |bytes| bytes.len()))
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

    let Some(value) = bytes_for_key(&args[1], set_hash) else {
        return Ok(0);
    };
    let bytes = value.as_slice();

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
