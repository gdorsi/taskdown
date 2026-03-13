fn main() {
    if let Err(error) = taskdown::run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}
