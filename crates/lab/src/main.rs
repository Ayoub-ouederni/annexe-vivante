//! Tools to find where the engine is wrong.
//!
//! ```text
//! lab floats 3000000           random arithmetic against the processor
//! lab workbooks <files...>     recompute real workbooks, compare with the results they hold
//! lab strict <files...>        the verdict the contract would give, without its size limits
//! ```

mod floats;
mod workbooks;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let command = arguments.first().map(String::as_str);
    let clean = match (command, &arguments[1.min(arguments.len())..]) {
        (Some("floats"), [count]) => floats::compare(count.parse().expect("a number of draws")),
        (Some("workbooks"), files) if !files.is_empty() => workbooks::compare(files),
        (Some("strict"), files) if !files.is_empty() => workbooks::verdicts(files),
        _ => {
            eprintln!("usage: lab floats <count> | lab workbooks <files...> | lab strict <files...>");
            false
        }
    };
    std::process::exit(!clean as i32);
}
