//! PL1: `docs/batch4a/parameters.md` (written from the registry by
//! `cargo test -p ui write_parameters_md -- --ignored`) lists the Scale
//! device's 14 scales by value and its Follow song switch.

#[test]
fn parameters_md_lists_the_scales_and_follow() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/batch4a/parameters.md");
    let doc = std::fs::read_to_string(path).unwrap();
    let n = ui::scales::ALL.len();
    assert_eq!(n, 14);
    assert!(doc.contains(&format!("| `midi.scale.<id>.scale` | Scale | choice | 0 … {} | 0 | note |", n - 1)), "the Scale row's range");
    assert!(doc.contains("| `midi.scale.<id>.follow` | Follow song | on/off | 0 … 1 | 0 | note |"), "the Follow row");
    let list: Vec<String> = ui::scales::ALL.iter().enumerate().map(|(i, s)| format!("{i} {}", s.name)).collect();
    assert!(doc.contains(&format!("- **Scale**: {}.", list.join(", "))), "the 14 scales by value");
}
