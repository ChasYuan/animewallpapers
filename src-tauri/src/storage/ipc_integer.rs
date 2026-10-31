//! 本地64位整数的无损IPC表示；文件格式仍由各自版本契约序列化。
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, Visitor},
};
const MAX_SAFE: i64 = 9_007_199_254_740_991;

pub(crate) fn serialize<S: Serializer>(value: &i64, serializer: S) -> Result<S::Ok, S::Error> {
    if (-MAX_SAFE..=MAX_SAFE).contains(value) {
        serializer.serialize_i64(*value)
    } else {
        serializer.serialize_str(&value.to_string())
    }
}
pub(super) fn serialize_unsigned<S: Serializer>(
    value: &u64,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    if *value <= MAX_SAFE as u64 {
        serializer.serialize_u64(*value)
    } else {
        serializer.serialize_str(&value.to_string())
    }
}
pub(crate) struct Integer(pub(crate) i64);
impl Serialize for Integer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize(&self.0, serializer)
    }
}
impl<'de> Deserialize<'de> for Integer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Exact;
        impl Visitor<'_> for Exact {
            type Value = Integer;
            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("安全整数或正64位整数的规范十进制字符串")
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Integer, E> {
                if (-MAX_SAFE..=MAX_SAFE).contains(&value) {
                    Ok(Integer(value))
                } else {
                    Err(E::custom(
                        "大整数必须使用十进制字符串，不能接收已舍入的数字",
                    ))
                }
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Integer, E> {
                if value <= MAX_SAFE as u64 {
                    Ok(Integer(value as i64))
                } else {
                    Err(E::custom("大整数必须使用十进制字符串"))
                }
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Integer, E> {
                if value.is_empty()
                    || value.len() > 19
                    || value.starts_with('0')
                    || !value.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err(E::custom("整数标识必须是规范正十进制字符串"));
                }
                value
                    .parse::<i64>()
                    .map(Integer)
                    .map_err(|_| E::custom("整数标识超出64位范围"))
            }
        }
        deserializer.deserialize_any(Exact)
    }
}
pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    Integer::deserialize(deserializer).map(|value| value.0)
}
pub(super) fn deserialize_vec<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<i64>, D::Error> {
    Vec::<Integer>::deserialize(deserializer)
        .map(|items| items.into_iter().map(|value| value.0).collect())
}
pub(crate) fn deserialize_option<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<i64>, D::Error> {
    Option::<Integer>::deserialize(deserializer).map(|value| value.map(|value| value.0))
}
pub(super) fn serialize_option<S: Serializer>(
    value: &Option<i64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value.map(Integer).serialize(serializer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_wire_rejects_rounded_numbers_floats_noncanonical_and_overflow() {
        for raw in [
            "9007199254740992",
            "9223372036854775807",
            "1.0",
            "true",
            r#""01""#,
            r#""+1""#,
            r#"" 1""#,
            r#""0""#,
            r#""-1""#,
            r#""9223372036854775808""#,
        ] {
            assert!(serde_json::from_str::<Integer>(raw).is_err(), "{raw}");
        }
        for value in [1, MAX_SAFE, MAX_SAFE + 1, i64::MAX] {
            let encoded = serde_json::to_string(&Integer(value)).unwrap();
            assert_eq!(serde_json::from_str::<Integer>(&encoded).unwrap().0, value);
        }
        assert_eq!(
            serde_json::to_string(&Integer(i64::MIN)).unwrap(),
            format!("\"{}\"", i64::MIN)
        );
    }
}
