use anime_wallpaper::{
    core::{
        AppError, ContentRating, Post, Site,
        image::{ImageVariant, VariantKind},
    },
    sites,
};

pub fn fixture() -> serde_json::Value {
    let post = Post {
        site: Site::Yandere,
        post_id: 42,
        width: 2000,
        height: 1000,
        uploader: "synthetic_uploader".into(),
        content_rating: ContentRating::Safe,
        aggregate_score: 9,
        tags: vec!["synthetic_tag".into()],
        tag_types: Default::default(),
        preview_token: "fixture-resource".into(),
        source_url: None,
        image_variants: vec![
            ImageVariant {
                kind: VariantKind::Sample,
                width: Some(2000),
                height: Some(1000),
                size_bytes: Some(1234),
                format: Some("jpeg".into()),
                download_available: true,
            },
            ImageVariant {
                kind: VariantKind::Original,
                width: Some(10000),
                height: Some(10000),
                size_bytes: Some(1234),
                format: Some("png".into()),
                download_available: true,
            },
        ],
    };
    serde_json::json!({
        "capabilities": { "version":1, "sites":Site::ALL.map(sites::capabilities),
            "platform": anime_wallpaper::platform::PlatformCapabilities {directory_picker:true,persistent_directory:true,secure_storage:true,recovery_selection:true,system_open:true} },
        "post":post,
        "error":AppError::cancelled(),
        "accountStatus":anime_wallpaper::providers::account_read::ReadStatus {
            limits:Default::default(),can_continue:false,pending:false,session_generation:Some(7),progress:None,
            identity:Some(anime_wallpaper::providers::identity::CheckReport {
                site:Site::Yandere,remote_user_id:9,username:"synthetic_user".into(),application_login:true,
            }),
        },
    })
}
