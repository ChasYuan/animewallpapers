#[path = "support/contracts.rs"]
mod contracts;

#[test]
fn frontend_fixture_matches_rust_serialization() {
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("../../src/lib/fixtures/backend-contract.json")).unwrap();
    assert_eq!(contracts::fixture(), expected);
}

#[test]
fn unopened_site_has_no_network_or_image_authority() {
    use anime_wallpaper::{
        core::{Rating, SearchSpec, Site},
        providers, sites,
    };
    let site = Site::Konachan;
    let capabilities = sites::capabilities(site);
    assert!(
        !capabilities.browsing
            && !capabilities.images
            && !capabilities.account_read
            && !capabilities.account_write
    );
    // 历史最简查询可读，不赋予任何实际请求许可。
    let query = SearchSpec::new(site, Rating::All, 1, 24);
    assert!(sites::validate_query(&query).is_ok());
    assert!(providers::list_url(&query).is_err());
    assert!(
        providers::validate_preview(site, "https://assets.yande.re/data/preview/test.jpg").is_err()
    );
    assert!(sites::require_account(site).is_err());
}
