use serde::de::{Error, MapAccess, Visitor};
use std::collections::BTreeMap;

pub(super) struct TagTypes(pub(super) BTreeMap<String, String>);
impl<'de> serde::Deserialize<'de> for TagTypes {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TypesVisitor;
        impl<'de> Visitor<'de> for TypesVisitor {
            type Value = TagTypes;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("有界且无重复键的标签类型映射")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut types = BTreeMap::new();
                while let Some((name, kind)) = map.next_entry::<String, String>()? {
                    if types.len() >= 4096
                        || name.is_empty()
                        || name.len() > 256
                        || name.chars().any(|c| c.is_whitespace() || c.is_control())
                        || kind.is_empty()
                        || kind.len() > 32
                        || !kind.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')
                        || types.insert(name, kind).is_some()
                    {
                        return Err(M::Error::custom("标签类型映射不符合契约"));
                    }
                }
                Ok(TagTypes(types))
            }
        }
        deserializer.deserialize_map(TypesVisitor)
    }
}
