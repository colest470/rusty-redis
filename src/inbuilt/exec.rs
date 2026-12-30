use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::increment::increment;
use super::geo::{execute as execute_geo, SortedSets};
use super::setbit::{bitcount, bitop, getbit, setbit, strlen};
use super::set_get::set_get;
use super::watch::{mark_modified, mark_set_modified, KeyVersions};

pub fn exec(
    qued_commands: &mut Vec<String>,
    set_hash: &Arc<Mutex<HashMap<String, String>>>,
    zadd_list: &SortedSets,
    watched_keys: &HashMap<String, u64>,
    key_versions: &KeyVersions,
) -> String {
    let mut out = format!("*{}\r\n", qued_commands.len());
    let versions = key_versions.lock().unwrap();
    let watch_conflict = watched_keys
        .iter()
        .any(|(key, watched_version)| versions.get(key).copied().unwrap_or(0) != *watched_version);
    drop(versions);

    if watch_conflict {
        qued_commands.clear();
        return String::from("*-1\r\n");
    }

    for line in qued_commands.drain(..) {
        let args: Vec<String> = line
            .split_whitespace()
            .map(String::from)
            .collect();

        match args.first().map(String::as_str) {
            Some("SET") => {
                let set_args = args.clone();
                match set_get(args, set_hash) {
                    Some(_) => {
                        mark_set_modified(&set_args, key_versions);
                        out.push_str("+OK\r\n");
                    }
                    None => out.push_str("-ERR command failed\r\n"),
                }
            }

            Some("GET") => {
                match set_get(args, set_hash) {
                    Some(v) => {
                        out.push_str(&format!("${}\r\n{}\r\n", v.len(), v));
                    }
                    None => out.push_str("$-1\r\n"),
                }
            }

            Some("INCR") => {
                match increment(args, set_hash) {
                    Some(v) => {
                        if let Some(key) = line.split_whitespace().nth(1) {
                            mark_modified(key, key_versions);
                        }
                        out.push_str(&format!(":{}\r\n", v));
                    }
                    None => out.push_str("-ERR value is not an integer or out of range\r\n"),
                }
            }

            Some("SETBIT") => match setbit(&args, set_hash) {
                Ok(original_bit) => {
                    if let Some(key) = args.get(1) {
                        mark_modified(key, key_versions);
                    }
                    out.push_str(&format!(":{original_bit}\r\n"));
                }
                Err(error) => out.push_str(&format!("-{error}\r\n")),
            },

            Some("GETBIT") => match getbit(&args, set_hash) {
                Ok(bit) => out.push_str(&format!(":{bit}\r\n")),
                Err(error) => out.push_str(&format!("-{error}\r\n")),
            },

            Some("STRLEN") => match strlen(&args, set_hash) {
                Ok(length) => out.push_str(&format!(":{length}\r\n")),
                Err(error) => out.push_str(&format!("-{error}\r\n")),
            },

            Some("BITCOUNT") => match bitcount(&args, set_hash) {
                Ok(count) => out.push_str(&format!(":{count}\r\n")),
                Err(error) => out.push_str(&format!("-{error}\r\n")),
            },

            Some("BITOP") => match bitop(&args, set_hash) {
                Ok(length) => {
                    if let Some(destination) = args.get(2) {
                        mark_modified(destination, key_versions);
                    }
                    out.push_str(&format!(":{length}\r\n"));
                }
                Err(error) => out.push_str(&format!("-{error}\r\n")),
            },

            Some("GEOADD") | Some("GEODIST") | Some("GEOHASH") | Some("GEOPOS")
            | Some("GEOSEARCH") | Some("GEOSEARCH_RO") | Some("GEOSEARCHSTORE")
            | Some("GEORADIUS") | Some("GEORADIUS_RO") | Some("GEORADIUSBYMEMBER")
            | Some("GEORADIUSBYMEMBER_RO") => match execute_geo(&args, zadd_list) {
                Ok(response) => {
                    let destination = match args.first().map(String::as_str) {
                        Some("GEOADD" | "GEOSEARCHSTORE") => args.get(1),
                        Some("GEORADIUS" | "GEORADIUSBYMEMBER") => args
                            .iter()
                            .position(|arg| arg.eq_ignore_ascii_case("STORE") || arg.eq_ignore_ascii_case("STOREDIST"))
                            .and_then(|index| args.get(index + 1)),
                        _ => None,
                    };
                    if let Some(key) = destination {
                        mark_modified(key, key_versions);
                    }
                    out.push_str(&response);
                }
                Err(error) => out.push_str(&format!("-{error}\r\n")),
            },

            _ => out.push_str("-ERR unknown command\r\n"),
        }
    }

    out
}