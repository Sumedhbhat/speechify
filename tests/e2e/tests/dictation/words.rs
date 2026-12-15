pub fn error_rate(expected: &str, heard: &str) -> f32 {
    let expected = words(expected);
    let heard = words(heard);
    let mut previous: Vec<usize> = (0..=heard.len()).collect();
    for (row, word) in expected.iter().enumerate() {
        let mut current = vec![row + 1];
        for (column, candidate) in heard.iter().enumerate() {
            let substitution = previous[column] + usize::from(word != candidate);
            current.push(substitution.min(previous[column + 1] + 1).min(current[column] + 1));
        }
        previous = current;
    }
    previous[heard.len()] as f32 / expected.len().max(1) as f32
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}
