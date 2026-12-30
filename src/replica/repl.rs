use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use crate::helper;

use crate::inbuilt::{
    geo::execute as execute_geo,
    increment::increment,
    lpush::lpush,
    rpush::rpush,
    setbit::bitop,
    set_get::set_get,
    watch::{mark_modified, mark_set_modified, KeyVersions},
};

pub async fn replicate(
    master_stream: &mut BufReader<TcpStream>,
    set_hash: &Arc<Mutex<HashMap<String, String>>>,
    rpush_list: &Arc<Mutex<HashMap<String, Vec<String>>>>,
    zadd_list: &Arc<Mutex<HashMap<String, Vec<Vec<String>>>>>,
    key_versions: &KeyVersions,
) {
    let mut offset = 0usize;

    while let Some((command, command_bytes)) = helper::read_resp_command(master_stream).await {
        if command.first().is_some_and(|arg| arg.eq_ignore_ascii_case("REPLCONF"))
            && command.get(1).is_some_and(|arg| arg.eq_ignore_ascii_case("GETACK"))
        {
            let ack = helper::encode_resp_command(&[
                String::from("REPLCONF"),
                String::from("ACK"),
                offset.to_string(),
            ]);
            if master_stream
                .get_mut()
                .write_all(ack.as_bytes())
                .await
                .is_err()
            {
                break;
            }
            offset += command_bytes;
            continue;
        }

        let command_name = command
            .first()
            .map(|name| name.to_ascii_uppercase())
            .unwrap_or_default();

        match command_name.as_str() {
            "SET" => {
                if set_get(command.clone(), set_hash).is_some() {
                    mark_set_modified(&command, key_versions);
                }
            }
            "INCR" => {
                if increment(command.clone(), set_hash).is_some() {
                    if let Some(key) = command.get(1) {
                        mark_modified(key, key_versions);
                    }
                }
            }
            "BITOP" => {
                if bitop(&command, set_hash).is_ok() {
                    if let Some(destination) = command.get(2) {
                        mark_modified(destination, key_versions);
                    }
                }
            }
            "GEOADD" | "GEOSEARCHSTORE" | "GEORADIUS" | "GEORADIUSBYMEMBER" => {
                if execute_geo(&command, zadd_list).is_ok() {
                    let destination = match command_name.as_str() {
                        "GEOADD" | "GEOSEARCHSTORE" => command.get(1),
                        _ => command
                            .iter()
                            .position(|arg| arg.eq_ignore_ascii_case("STORE") || arg.eq_ignore_ascii_case("STOREDIST"))
                            .and_then(|index| command.get(index + 1)),
                    };
                    if let Some(destination) = destination {
                        mark_modified(destination, key_versions);
                    }
                }
            }
            "LPUSH" => {
                if let Some(key) = command.get(1).cloned() {
                    let _ = lpush(command, rpush_list);
                    mark_modified(&key, key_versions);
                }
            }
            "RPUSH" => {
                if let Some(key) = command.get(1).cloned() {
                    let _ = rpush(command, rpush_list);
                    mark_modified(&key, key_versions);
                }
            }
            _ => {}
        }

        offset += command_bytes;
    }
}