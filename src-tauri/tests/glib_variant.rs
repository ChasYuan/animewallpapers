//! GTK3兼容补丁回归；需要在Release优化下运行，覆盖公告中的全部迭代入口。
#![cfg(target_os = "linux")]

use gtk::glib::{Variant, variant::ToVariant};

#[test]
fn string_variant_iterator_reads_both_directions_under_optimization() {
    let values = ["首项", "second", "", "末项"];
    let variant = values.to_variant();
    assert_eq!(
        variant.array_iter_str().unwrap().collect::<Vec<_>>(),
        values
    );
    assert_eq!(
        variant.array_iter_str().unwrap().rev().collect::<Vec<_>>(),
        values.into_iter().rev().collect::<Vec<_>>()
    );
    assert_eq!(variant.array_iter_str().unwrap().last(), Some("末项"));
    assert_eq!(variant.array_iter_str().unwrap().nth(1), Some("second"));
    assert_eq!(variant.array_iter_str().unwrap().nth_back(1), Some(""));
    let mut mixed = variant.array_iter_str().unwrap();
    assert_eq!(mixed.next(), Some("首项"));
    assert_eq!(mixed.next_back(), Some("末项"));
    assert_eq!(mixed.next_back(), Some(""));
    assert_eq!(mixed.next(), Some("second"));
    assert_eq!(mixed.next(), None);
    assert_eq!(mixed.next_back(), None);
}

#[test]
fn empty_and_wrong_variant_types_preserve_the_iterator_contract() {
    let empty = Vec::<String>::new().to_variant();
    let mut iter = empty.array_iter_str().unwrap();
    assert_eq!(iter.next(), None);
    assert_eq!(iter.next_back(), None);
    assert_eq!(empty.array_iter_str().unwrap().last(), None);
    assert!(Variant::from(42i32).array_iter_str().is_err());
}
