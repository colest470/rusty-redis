use std::sync::{Arc, Mutex};
use std::collections::HashMap;

use crate::helper;

pub fn get_user(input_arg: &Vec<String>, user_password: &Arc<Mutex<HashMap<String, String>>>) -> String {
    if input_arg.len() == 2 && input_arg[1].eq_ignore_ascii_case("WHOAMI") {
        return String::from("$7\r\ndefault\r\n");
    }

    let mut arr: Vec<(String, Vec<String>)> = Vec::new();

    let tuple_flags: (String, Vec<String>) = ("flags".to_owned(), vec!["nopass".to_owned()]);
    let mut tuple_passwords: (String, Vec<String>) = ("passwords".to_owned(), vec![]);

    match user_password.lock().unwrap().get(&input_arg[2].clone()) {
        Some(s) => {
            tuple_passwords = ("passwords".to_owned(), vec![s.to_owned()])
        },
        None => {}
    }


    arr.push(tuple_flags);
    arr.push(tuple_passwords);

    helper::encode_fields(&arr)
}

pub fn set_user(input_arg: &Vec<String>, user_password: &Arc<Mutex<HashMap<String, String>>>) -> Option<String> {
    if input_arg.len() < 4 || !input_arg[1].eq_ignore_ascii_case("SETUSER") {
        return None;
    }

    let username = &input_arg[2];
    let password = input_arg[3..]
        .iter()
        .find_map(|rule| rule.strip_prefix('>'))?;
    let password_hash = helper::sha256_hex(password.as_bytes());

    user_password
        .lock()
        .unwrap()
        .insert(username.clone(), password_hash);

    Some(String::from("+OK\r\n"))
}