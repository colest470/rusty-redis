use std::{collections::HashMap, sync::{Arc, Mutex}};

pub fn xread(input_arg: Vec<String>, xadd_ids: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<String> {
    let xadd_lock = xadd_ids.lock().unwrap();
    let mut final_vec: Vec<Vec<(String, Vec<(String, Vec<String>)>)>> = Vec::new();
    match xadd_lock.get(input_arg[3].as_str()) {
        Some(v) => {
            final_vec.push(vec!());
            let tuple2: (&str, Vec<String>) = (v.first().unwrap(), v[1..].to_owned());
            let tuple1 = (input_arg[3].clone(), tuple2);

            println!("{:?}", tuple1);

            // final_vec.push(Vec::new(tuple1));
        },
        None => {
            return None;
        }
    }

    Some(String::from(""))
}

// fn parse_vec(input_arg: Vec<String>) -> Vec<Vec<(String, Vec<(String, Vec<String>)>)>> { // I want this to return a data type of that nature when arguments are empty or I will implement the rest myself in the later stages when there is argument
//     let final = 
// }