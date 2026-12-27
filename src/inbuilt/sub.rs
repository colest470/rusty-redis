// use crate::helper::{encode_resp_command};

pub fn subscribe(input_arg: Vec<String>) -> Option<String> {
    let mut sub_arg = input_arg;

    sub_arg[0] = sub_arg[0].to_lowercase();

    sub_arg.push(String::from("1"));

    // let final = encode_resp_command(sub_arg.as_slice());

    //Some(encode_resp_command(sub_arg.as_slice()))

    Some(String::from(":1\r\n"))
}