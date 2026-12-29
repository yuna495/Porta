use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Entry {
    pub name: String,
    pub target: String,
    #[serde(default)]
    pub arguments: String,
    #[serde(default)]
    pub working_directory: String,
    #[serde(default)]
    pub icon_path: String,
    #[serde(default)]
    pub icon_index: i32,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub hotkey_modifiers: u32,
    pub hotkey_key: u32,
    pub entries: Vec<Entry>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            hotkey_modifiers: 4,
            hotkey_key: 32,
            entries: vec![],
        }
    }
}
pub fn location() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATAが取得できません")?;
    Ok(PathBuf::from(base).join("Porta").join("config.json"))
}
pub fn load(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        let c = Config::default();
        save(path, &c)?;
        return Ok(c);
    }
    let data = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&data).map_err(|e| {
        format!(
            "設定を読み込めません。元ファイルを保持しています。\n{}\n{e}",
            path.display()
        )
    })
}
pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    fs::create_dir_all(path.parent().ok_or("保存先が不正です")?).map_err(|e| e.to_string())?;
    let data = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, data).map_err(|e| e.to_string())?;
    // Keep the previous valid configuration until the replacement succeeds.
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let src: Vec<u16> = temp.as_os_str().encode_wide().chain(Some(0)).collect();
        let dst: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        #[link(name = "kernel32")]
        extern "system" {
            fn MoveFileExW(a: *const u16, b: *const u16, flags: u32) -> i32;
        }
        if unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), 0x9) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    #[cfg(not(windows))]
    fs::rename(temp, path).map_err(|e| e.to_string())?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistence_safety() {
        let folder = std::env::current_dir().unwrap().join(".verification");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("config-test-{}.json", std::process::id()));
        let mut c = load(&path).unwrap();
        c.entries.push(Entry {
            name: "日本語".into(),
            target: r"D:\日本語\アプリ.exe".into(),
            ..Default::default()
        });
        save(&path, &c).unwrap();
        assert_eq!(load(&path).unwrap().entries[0].target, c.entries[0].target);
        fs::write(&path, b"{broken").unwrap();
        assert!(load(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
    }
    #[test]
    fn unicode_roundtrip() {
        let mut c = Config::default();
        c.entries.push(Entry {
            name: "日本語".into(),
            target: r"D:\アプリ\実行.exe".into(),
            arguments: "--test \"a b\"".into(),
            ..Default::default()
        });
        let s = serde_json::to_string(&c).unwrap();
        let d: Config = serde_json::from_str(&s).unwrap();
        assert_eq!(d.entries[0].target, c.entries[0].target);
        assert_eq!(d.entries[0].arguments, c.entries[0].arguments);
    }
    #[test]
    fn corrupt_rejected() {
        assert!(serde_json::from_str::<Config>("{broken").is_err());
    }
    #[test]
    fn defaults() {
        let c: Config = serde_json::from_str("{}").unwrap();
        assert_eq!((c.hotkey_modifiers, c.hotkey_key), (4, 32));
    }
}
