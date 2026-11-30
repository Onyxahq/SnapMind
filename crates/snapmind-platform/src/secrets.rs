//! API Key 存在系统凭据库（Windows 凭据管理器 / Linux Secret Service），不写进配置文件。
//! 服务名固定为 `SnapMind`，账户名是服务商 id。
//!
//! 读到的结果在内存里缓存到程序退出：每次翻译都要解析整条备用链，不缓存就每次都去问凭据库。
//! macOS 上这很要紧——自签名的程序没有 Team ID，钥匙串按每次编译的哈希认程序，程序更新后
//! 每读一个 Key 都会弹一次「允许访问」对话框；缓存后每次启动每个 Key 最多问一次。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

const SERVICE: &str = "SnapMind";

/// 账户名 → 读到的 Key（None = 凭据库里没有）。只缓存读成功的结果，读失败（比如用户拒绝）下次再问。
fn cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn remember(account: &str, value: Option<String>) {
    cache().lock().expect("凭据缓存锁").insert(account.to_string(), value);
}

#[derive(Debug, thiserror::Error)]
#[error("访问系统凭据库失败：{0}")]
pub struct SecretError(String);

fn entry(account: &str) -> Result<keyring::Entry, SecretError> {
    keyring::Entry::new(SERVICE, account).map_err(|e| SecretError(e.to_string()))
}

/// 保存（空字符串表示删除）。
pub fn set(account: &str, secret: &str) -> Result<(), SecretError> {
    let secret = secret.trim();
    if secret.is_empty() {
        return delete(account);
    }
    entry(account)?.set_password(secret).map_err(|e| SecretError(e.to_string()))?;
    remember(account, Some(secret.to_string()));
    Ok(())
}

/// 读取；不存在时返回 None。
pub fn get(account: &str) -> Result<Option<String>, SecretError> {
    if let Some(v) = cache().lock().expect("凭据缓存锁").get(account) {
        return Ok(v.clone());
    }
    let v = match entry(account)?.get_password() {
        Ok(s) => Some(s),
        Err(keyring::Error::NoEntry) => None,
        Err(e) => return Err(SecretError(e.to_string())),
    };
    remember(account, v.clone());
    Ok(v)
}

/// 删除；本来就没有也算成功。
pub fn delete(account: &str) -> Result<(), SecretError> {
    match entry(account)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => {
            remember(account, None);
            Ok(())
        }
        Err(e) => Err(SecretError(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 读过一次之后直接用缓存，不再去问凭据库（macOS 上那会弹对话框）。
    #[test]
    fn reads_from_cache() {
        remember("snapmind-cache-test", Some("k1".into()));
        assert_eq!(get("snapmind-cache-test").unwrap().as_deref(), Some("k1"));
        remember("snapmind-cache-test", None);
        assert_eq!(get("snapmind-cache-test").unwrap(), None);
    }

    /// 真的读写一次系统凭据库（用专门的测试账户，测完删除）。
    #[cfg(windows)]
    #[test]
    fn roundtrip_in_system_store() {
        let acct = "snapmind-selftest";
        set(acct, " secret-123 ").unwrap();
        assert_eq!(get(acct).unwrap().as_deref(), Some("secret-123"));
        set(acct, "").unwrap();
        assert_eq!(get(acct).unwrap(), None);
        delete(acct).unwrap();
    }
}
