//! 目录身份仅由Rust选择器签发；单条有界授权与下载记录分开保存。
use super::{Database, Storage, storage_error};
use crate::core::AppError;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DirectoryIdentity {
    pub path: String,
    pub device: u64,
    pub inode: u64,
}
impl DirectoryIdentity {
    fn validate(&self) -> Result<(), AppError> {
        if self.path.len() > 3500
            || self.path.contains('\0')
            || !std::path::Path::new(&self.path).is_absolute()
            || self.inode == 0
        {
            return Err(AppError::new(
                "storage_contract",
                "保存目录授权无效，请重新选择",
            ));
        }
        Ok(())
    }
}
impl Database {
    pub(crate) fn download_directory_permission(
        &self,
    ) -> Result<Option<DirectoryIdentity>, AppError> {
        let json: Option<String> = self.connection.query_row(
            "SELECT identity FROM download_directory_permission WHERE singleton=1 AND length(identity)<=4096",
            [], |row| row.get(0),
        ).optional().map_err(storage_error)?;
        json.map(|json| {
            let identity: DirectoryIdentity = serde_json::from_str(&json)
                .map_err(|_| AppError::new("storage_contract", "保存目录授权无效，请重新选择"))?;
            identity.validate()?;
            Ok(identity)
        })
        .transpose()
    }
    pub(crate) fn save_download_directory_permission(
        &self,
        identity: Option<DirectoryIdentity>,
    ) -> Result<Option<DirectoryIdentity>, AppError> {
        if let Some(identity) = identity {
            identity.validate()?;
            let json = serde_json::to_string(&identity).map_err(|_| AppError::contract())?;
            self.connection.execute("INSERT INTO download_directory_permission(singleton,identity) VALUES(1,?1) ON CONFLICT(singleton) DO UPDATE SET identity=excluded.identity", [json]).map_err(storage_error)?;
            Ok(Some(identity))
        } else {
            self.connection
                .execute("DELETE FROM download_directory_permission", [])
                .map_err(storage_error)?;
            Ok(None)
        }
    }
}
impl Storage {
    pub(crate) async fn download_directory_permission(
        &self,
    ) -> Result<Option<DirectoryIdentity>, AppError> {
        self.directory_permission_request(super::Action::ReadDownloadDirectory)
            .await
    }
    pub(crate) async fn save_download_directory_permission(
        &self,
        identity: Option<DirectoryIdentity>,
    ) -> Result<(), AppError> {
        self.directory_permission_request(super::Action::SaveDownloadDirectory(identity))
            .await
            .map(|_| ())
    }
    async fn directory_permission_request(
        &self,
        action: super::Action,
    ) -> Result<Option<DirectoryIdentity>, AppError> {
        match self.request(action).await? {
            super::Response::DownloadDirectory(identity) => Ok(identity),
            _ => Err(AppError::contract()),
        }
    }
}
