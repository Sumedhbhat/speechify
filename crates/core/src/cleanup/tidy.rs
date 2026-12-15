use super::TextStage;
use super::words::capitalise;

pub struct Tidy;

impl TextStage for Tidy {
    fn apply(&self, text: &str) -> String {
        let lines: Vec<String> = text.lines().map(tidy_line).collect();
        lines.join("\n").trim().to_string()
    }
}

fn tidy_line(line: &str) -> String {
    let joined = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let attached = [" ,", " .", " ?", " !", " ;", " :"]
        .iter()
        .fold(joined, |text, spaced| text.replace(spaced, &spaced[1..]));
    let without_leading = attached.trim_start_matches([',', ';', ':', ' ']);
    capitalise(without_leading)
}
