// use crate::helper::{encode_resp_command};

pub fn subscribe(input_arg: Vec<String>) -> Option<String> {
    let channel = &input_arg[0];
    let count = 1;

    let mut response = String::new();
    response.push_str("*3\r\n");
    response.push_str(&format!("$9\r\nsubscribe\r\n"));
    response.push_str(&format!("${}\r\n{}\r\n", channel.len(), channel));
    response.push_str(&format!(":{}\r\n", count));

    Some(response)
}