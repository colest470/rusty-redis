use crate::helper;

pub fn get_user(input_arg: &Vec<String>) -> String {
    if input_arg.len() == 2 && input_arg[1].eq_ignore_ascii_case("WHOAMI") {
        return String::from("$7\r\ndefault\r\n");
    }
    
    let mut arr: Vec<(String, Vec<String>)> = Vec::new();

    let tuple: (String, Vec<String>) = ("flags".to_owned(), Vec::new());

    arr.push(tuple);

    helper::encode_fields(&arr)
}