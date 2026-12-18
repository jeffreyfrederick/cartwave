//! The name on Cartwave: the About panel, the author and the packaging
//! metadata say Jeffrey Scott Frederick (the owner's decisions, 2026-12-07).

const NAME: &str = "Jeffrey Scott Frederick";

/// The manifests whose `authors`, `description` and bundle metadata a
/// package or installer shows.
const MANIFESTS: &[(&str, &str)] = &[
    ("app", include_str!("../../app/Cargo.toml")),
    ("ui", include_str!("../Cargo.toml")),
    ("engine", include_str!("../../engine/Cargo.toml")),
    ("chip", include_str!("../../chip/Cargo.toml")),
];

/// The repository's URL.
const REPO_URL: &str = "https://github.com/jeffreyfrederick/cartwave";

#[test]
fn the_author_is_jeffrey_scott_frederick() {
    assert_eq!(ui::identity::AUTHOR, NAME);
}

#[test]
fn about_says_made_by_the_author_with_a_copyright_line() {
    let lines = ui::views::modal::about_lines();
    assert!(lines.iter().any(|l| l.contains(&format!("© 2026 {NAME}"))), "{lines:#?}");
}

#[test]
fn the_licence_line_stays() {
    let lines = ui::views::modal::about_lines();
    assert!(lines.iter().any(|l| l == "License: MIT OR Apache-2.0."), "{lines:#?}");
}

#[test]
fn every_manifest_names_the_author() {
    for (krate, toml) in MANIFESTS {
        let field = |k: &str| toml.lines().find(|l| l.starts_with(k)).unwrap_or_else(|| panic!("{krate}: no {k}"));
        assert_eq!(field("authors"), format!("authors = [\"{NAME}\"]"), "{krate}");
        assert_eq!(field("homepage"), format!("homepage = \"{REPO_URL}\""), "{krate}");
    }
}

#[test]
fn the_bundle_carries_the_copyright_line() {
    let app = MANIFESTS[0].1;
    let bundle = app.split("[package.metadata.bundle]").nth(1).expect("app has bundle metadata");
    assert!(bundle.lines().any(|l| l == format!("copyright = \"© 2026 {NAME}\"")), "{bundle}");
}

#[test]
fn the_identifier_is_the_app_id() {
    assert_eq!(ui::identity::APP_ID, "com.jeffreyscottfrederick.cartwave");
    let app = MANIFESTS[0].1;
    let bundle = app.split("[package.metadata.bundle]").nth(1).expect("app has bundle metadata");
    assert!(bundle.lines().any(|l| l == format!("identifier = \"{}\"", ui::identity::APP_ID)), "{bundle}");
}

