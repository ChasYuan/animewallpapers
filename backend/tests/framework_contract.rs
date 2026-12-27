#[path = "support/contracts.rs"]
mod contracts;

#[test]
fn frontend_fixture_matches_rust_serialization() {
    let mut expected: serde_json::Value =
        serde_json::from_str(include_str!("../../src/lib/fixtures/backend-contract.json")).unwrap();
    if !cfg!(any(target_os = "linux", target_os = "windows")) {
        let site = &mut expected["capabilities"]["sites"][1];
        site["browsing"] = false.into();
        site["api"] = false.into();
        site["webpage"] = false.into();
        site["images"] = false.into();
        site["query"]["maxTags"] = 0.into();
        site["uploader"] = false.into();
        for key in ["geometry", "score", "ascending", "dates", "ranking"] {
            site["query"][key] = false.into();
        }
    }
    assert_eq!(contracts::fixture(), expected);
}

#[test]
fn native_browsing_does_not_grant_account_or_other_site_image_authority() {
    use anime_wallpaper::{
        core::{Rating, SearchSpec, Site},
        providers, sites,
    };
    let site = Site::Konachan;
    let capabilities = sites::capabilities(site);
    assert!(
        capabilities.browsing == cfg!(any(target_os = "linux", target_os = "windows"))
            && capabilities.images == cfg!(any(target_os = "linux", target_os = "windows"))
            && capabilities.account_read == cfg!(any(target_os = "linux", target_os = "windows"))
            && capabilities.account_write == cfg!(any(target_os = "linux", target_os = "windows"))
    );
    // Linux使用隔离网页会话；账号和其他站点的图片权限独立。
    let query = SearchSpec::new(site, Rating::All, 1, 24);
    assert!(sites::validate_query(&query).is_ok());
    assert_eq!(
        providers::list_url(&query).is_ok(),
        cfg!(any(target_os = "linux", target_os = "windows"))
    );
    assert!(
        providers::validate_preview(site, "https://assets.yande.re/data/preview/test.jpg").is_err()
    );
    assert_eq!(
        sites::require_account(site).is_ok(),
        cfg!(any(target_os = "linux", target_os = "windows"))
    );
}
