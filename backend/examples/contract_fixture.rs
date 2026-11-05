//! 输出脱敏跨语言契约样本，不访问网络、钱包或数据库。
#[path = "../tests/support/contracts.rs"]
mod contracts;
fn main() {
    println!(
        "{}",
        serde_json::to_string_pretty(&contracts::fixture()).unwrap()
    );
}
