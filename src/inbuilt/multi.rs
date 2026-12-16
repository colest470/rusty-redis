pub fn multi(input_args: Vec<String>, qued_commands: &mut Vec<String>) -> String {
    if input_args.first().unwrap().clone() == String::from("WATCH") {
        return String::from("-ERR WATCH inside MULTI is not allowed\r\n");
    }

    qued_commands.push(input_args.join(" "));

    return String::from("+QUEUED\r\n");
}