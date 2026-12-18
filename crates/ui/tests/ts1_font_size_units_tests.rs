//! TS1 (Run 21): every `font-size` in the app's stylesheet has a unit. The
//! toolkit ignores a bare number (`font-size: 11;` draws at the inherited
//! 14 px), so a bare number says one size and draws another; 53 such lines
//! hid that way from the prototype until PL1 and TS1.

#[test]
fn every_stylesheet_font_size_has_a_unit() {
    let css = include_str!("../src/theme/style.css");
    let mut bare = Vec::new();
    for (i, line) in css.lines().enumerate() {
        let Some(at) = line.find("font-size:") else { continue };
        let value = line[at + "font-size:".len()..].split(';').next().unwrap_or("").trim();
        let number = !value.is_empty() && value.chars().all(|c| c.is_ascii_digit() || c == '.');
        if number {
            bare.push(format!("line {}: {}", i + 1, line.trim()));
        }
    }
    assert!(bare.is_empty(), "font sizes with no unit (the toolkit ignores them; write px):\n{}", bare.join("\n"));
}

