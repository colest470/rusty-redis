pub fn multi(input_args: Vec<String>, qued_commands: &mut Vec<String>) -> String {
    match input_args.first().map(|command| command.to_uppercase()).as_deref() {
        Some("WATCH") => return String::from("-ERR WATCH inside MULTI is not allowed\r\n"),
        Some("UNWATCH") => return String::from("-ERR UNWATCH inside MULTI is not allowed\r\n"),
        _ => {}
    }

    qued_commands.push(input_args.join(" "));

    return String::from("+QUEUED\r\n");
}