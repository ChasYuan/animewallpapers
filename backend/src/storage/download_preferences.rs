//! 用户明确选择的快捷保存变体；不可用时由界面提示，不自动降低或替换。
use super::{AppError, Database, Storage, storage_error};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DownloadPreference {
    Preview,
    Sample,
    Jpeg,
    Original,
}
impl DownloadPreference {
    fn name(self) -> &'static str {
        match self {
            Self::Preview => "preview",
            Self::Sample => "sample",
            Self::Jpeg => "jpeg",
            Self::Original => "original",
        }
    }
}
impl Database {
    pub fn download_preference(&self) -> Result<DownloadPreference, AppError> {
        let value: String = self
            .connection
            .query_row(
                "SELECT variant FROM download_preferences WHERE singleton=1",
                [],
                |row| row.get(0),
            )
            .map_err(storage_error)?;
        match value.as_str() {
            "preview" => Ok(DownloadPreference::Preview),
            "sample" => Ok(DownloadPreference::Sample),
            "jpeg" => Ok(DownloadPreference::Jpeg),
            "original" => Ok(DownloadPreference::Original),
            _ => Err(AppError::new(
                "storage_contract",
                "默认保存设置无效，原数据已保留",
            )),
        }
    }
    pub fn save_download_preference(
        &mut self,
        variant: DownloadPreference,
    ) -> Result<DownloadPreference, AppError> {
        let changed = self
            .connection
            .execute(
                "UPDATE download_preferences SET variant=?1 WHERE singleton=1",
                [variant.name()],
            )
            .map_err(storage_error)?;
        if changed != 1 {
            return Err(AppError::new(
                "storage_contract",
                "默认保存设置不可用，原数据已保留",
            ));
        }
        Ok(variant)
    }
}
impl Storage {
    pub async fn download_preference(&self) -> Result<DownloadPreference, AppError> {
        match self.request(super::Action::ReadDownloadPreference).await? {
            super::Response::DownloadPreference(value) => Ok(value),
            _ => Err(AppError::contract()),
        }
    }
    pub async fn save_download_preference(
        &self,
        variant: DownloadPreference,
    ) -> Result<DownloadPreference, AppError> {
        match self
            .request(super::Action::SaveDownloadPreference(variant))
            .await?
        {
            super::Response::DownloadPreference(value) => Ok(value),
            _ => Err(AppError::contract()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{MIGRATIONS, migrate};
    #[test]
    fn old_databases_gain_preview_default_without_changing_existing_data() {
        for version in 1..MIGRATIONS.len() {
            let mut connection = rusqlite::Connection::open_in_memory().unwrap();
            migrate(&mut connection, &MIGRATIONS[..version]).unwrap();
            connection.execute_batch("UPDATE settings SET rating='safe'; INSERT INTO posts VALUES('yandere',123,32,24,'kept','safe',9); INSERT INTO local_favorites(site,post_id) VALUES('yandere',123);").unwrap();
            migrate(&mut connection, MIGRATIONS).unwrap();
            let mut db = Database { connection };
            assert_eq!(
                db.download_preference().unwrap(),
                DownloadPreference::Preview
            );
            for preference in [
                DownloadPreference::Sample,
                DownloadPreference::Jpeg,
                DownloadPreference::Original,
                DownloadPreference::Preview,
            ] {
                assert_eq!(db.save_download_preference(preference).unwrap(), preference);
                assert_eq!(db.download_preference().unwrap(), preference);
            }
            assert_eq!(db.settings().unwrap().rating, crate::core::Rating::Safe);
            assert_eq!(
                db.connection
                    .query_row(
                        "SELECT count(*) FROM local_favorites WHERE post_id=123",
                        [],
                        |row| row.get::<_, u32>(0)
                    )
                    .unwrap(),
                1
            );
        }
    }
    #[test]
    fn invalid_preference_and_missing_singleton_are_errors_not_silent_defaults() {
        for raw in ["null", "1", r#""unknown""#, r#"{"variant":"jpeg"}"#] {
            assert!(serde_json::from_str::<DownloadPreference>(raw).is_err());
        }
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&mut connection, MIGRATIONS).unwrap();
        let mut db = Database { connection };
        db.connection.execute_batch("PRAGMA ignore_check_constraints=ON; UPDATE download_preferences SET variant='unknown';").unwrap();
        assert_eq!(
            db.download_preference().unwrap_err().code,
            "storage_contract"
        );
        db.connection
            .execute_batch("DELETE FROM download_preferences")
            .unwrap();
        assert!(db.download_preference().is_err());
        assert!(
            db.save_download_preference(DownloadPreference::Original)
                .is_err()
        );
    }
}
