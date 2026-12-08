use std::{collections::VecDeque, sync::Arc};

// 原型预算只限制压缩预览正文，不代表 WebView 解码或进程树内存预算。
pub const PREVIEW_CACHE_BYTES: usize = 16 * 1024 * 1024;
pub const PREVIEW_CACHE_ENTRIES: usize = 128;

pub struct PreviewCache {
    entries: VecDeque<(String, Arc<[u8]>)>,
    bytes: usize,
    max_bytes: usize,
    max_entries: usize,
}

impl PreviewCache {
    #[cfg(test)]
    pub fn usage(&self) -> (usize, usize) {
        (self.entries.len(), self.bytes)
    }

    pub fn new(max_bytes: usize, max_entries: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            max_bytes,
            max_entries,
        }
    }

    pub fn get_shared(&mut self, key: &str) -> Option<Arc<[u8]>> {
        let index = self.entries.iter().position(|(url, _)| url == key)?;
        let entry = self.entries.remove(index)?;
        let body = Arc::clone(&entry.1);
        self.entries.push_back(entry);
        Some(body)
    }

    pub fn get(&mut self, key: &str) -> Option<Vec<u8>> {
        self.get_shared(key).map(|body| body.to_vec())
    }

    pub fn insert_shared(&mut self, key: String, body: Arc<[u8]>) {
        // 不让不可缓存的响应挤掉有效内容。
        if body.is_empty() || body.len() > self.max_bytes || self.max_entries == 0 {
            return;
        }
        if let Some(index) = self.entries.iter().position(|(url, _)| url == &key) {
            let (_, previous) = self.entries.remove(index).expect("缓存索引");
            self.bytes -= previous.len();
        }
        while self.entries.len() >= self.max_entries || body.len() > self.max_bytes - self.bytes {
            let (_, removed) = self.entries.pop_front().expect("缓存淘汰");
            self.bytes -= removed.len();
        }
        self.bytes += body.len();
        self.entries.push_back((key, body));
    }

    pub fn insert(&mut self, key: String, body: Vec<u8>) {
        self.insert_shared(key, Arc::from(body));
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_budget_evicts_least_recently_read_body() {
        let mut cache = PreviewCache::new(6, 10);
        cache.insert("a".into(), vec![1; 3]);
        cache.insert("b".into(), vec![2; 3]);
        assert_eq!(cache.get("a"), Some(vec![1; 3]));
        cache.insert("c".into(), vec![3; 3]);
        assert_eq!(cache.get("b"), None);
        assert_eq!(cache.get("a"), Some(vec![1; 3]));
        assert_eq!(cache.bytes, 6);
    }

    #[test]
    fn entry_budget_also_bounds_tiny_previews() {
        let mut cache = PreviewCache::new(100, 2);
        for i in 0..1000 {
            cache.insert(i.to_string(), vec![1]);
            assert!(cache.entries.len() <= 2);
            assert!(cache.bytes <= 2);
        }
        assert_eq!(cache.get("997"), None);
        assert_eq!(cache.get("999"), Some(vec![1]));
    }

    #[test]
    fn replacing_body_updates_budget_without_duplicate_entries() {
        let mut cache = PreviewCache::new(6, 2);
        cache.insert("a".into(), vec![1; 2]);
        cache.insert("b".into(), vec![2; 2]);
        cache.insert("a".into(), vec![3; 5]);
        assert_eq!(cache.bytes, 5);
        assert_eq!(cache.entries.len(), 1);
        assert_eq!(cache.get("a"), Some(vec![3; 5]));
        assert_eq!(cache.get("b"), None);
    }

    #[test]
    fn uncacheable_bodies_preserve_existing_entries() {
        let mut cache = PreviewCache::new(2, 1);
        cache.insert("a".into(), vec![1]);
        cache.insert("a".into(), vec![2; 3]);
        cache.insert("empty".into(), vec![]);
        assert_eq!(cache.get("a"), Some(vec![1]));
        let mut disabled = PreviewCache::new(0, 0);
        disabled.insert("a".into(), vec![1]);
        assert_eq!(disabled.get("a"), None);
    }
}
