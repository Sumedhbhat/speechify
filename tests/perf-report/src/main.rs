use speechify_perf_report::{Options, Result, report};
use std::path::PathBuf;

const USAGE: &str = "usage: perf-report --column <label>=<readings.jsonl>... --base <side> --head <side> --title <text> --markdown <file> [--json <file>]";
const WORSE: i32 = 3;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match report_options(&arguments).and_then(|options| report(&options)) {
        Ok(false) => {}
        Ok(true) => std::process::exit(WORSE),
        Err(error) => {
            eprintln!("perf-report: {error}");
            std::process::exit(1);
        }
    }
}

fn report_options(arguments: &[String]) -> Result<Options> {
    let mut options = Options {
        columns: Vec::new(),
        base: String::new(),
        head: String::new(),
        title: String::new(),
        markdown: PathBuf::new(),
        json: None,
    };
    for pair in arguments.chunks(2) {
        let [flag, value] = pair else { return Err(USAGE.into()) };
        match flag.as_str() {
            "--column" => {
                let (label, path) = value.split_once('=').ok_or(USAGE)?;
                options.columns.push((label.to_string(), PathBuf::from(path)));
            }
            "--base" => options.base.clone_from(value),
            "--head" => options.head.clone_from(value),
            "--title" => options.title.clone_from(value),
            "--markdown" => options.markdown = PathBuf::from(value),
            "--json" => options.json = Some(PathBuf::from(value)),
            _ => return Err(USAGE.into()),
        }
    }
    if options.columns.is_empty() || options.head.is_empty() || options.markdown.as_os_str().is_empty() {
        return Err(USAGE.into());
    }
    Ok(options)
}
