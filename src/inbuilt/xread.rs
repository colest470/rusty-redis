use std::{collections::HashMap, sync::{Arc, Mutex}};

type Entry = (String, Vec<String>);
type Stream = (String, Vec<Entry>);
type Group  = Vec<Stream>;
type Parsed = Vec<Group>;

pub fn xread(input_arg: Vec<String>, xadd_ids: &Arc<Mutex<HashMap<String, Vec<String>>>>) -> Option<Parsed> {
    if input_arg.len() < 4 {
        return None;
    }
    let key = input_arg[3].clone();

    let values: Vec<String> = {
        let lock = xadd_ids.lock().unwrap();
        match lock.get(&key) {
            Some(v) => v.clone(),
            None => return None,
        }
    };

    if values.len() < 2 {
        return None;
    }

    let entry: Entry = (values[0].clone(), values[1..].to_vec());

    let stream: Stream = (key, vec![entry]);
    let group:  Group  = vec![stream];
    let parsed: Parsed = vec![group];

    print!("{:?}", parsed);

    Some(parsed)
}
