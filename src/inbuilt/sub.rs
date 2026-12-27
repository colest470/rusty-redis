use crate::ConnectionState;

pub fn subscribe(input_arg: Vec<String>, state: &mut ConnectionState) -> Option<String> {
    let channel = input_arg[1].clone();

    let count = state.subscribe(channel.clone());

    let mut response = String::new();
    response.push_str("*3\r\n");
    response.push_str("$9\r\nsubscribe\r\n");
    response.push_str(&format!("${}\r\n{}\r\n", channel.len(), channel));
    response.push_str(&format!(":{}\r\n", count));

    Some(response)
}