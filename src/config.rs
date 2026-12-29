use crate::i18n::{tr, Language, Text};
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
    /// Original shortcut, retained independently from an explicit icon resource.
    #[serde(default)]
    pub source_path: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LauncherSettings {
    pub icon_size: u32,
    pub cell_size: u32,
    pub max_columns: u32,
    pub opacity: u32,
}
impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            icon_size: 32,
            cell_size: 48,
            max_columns: 6,
            opacity: 96,
        }
    }
}
impl LauncherSettings {
    pub fn valid(&self) -> bool {
        (16..=64).contains(&self.icon_size)
            && (1..=12).contains(&self.max_columns)
            && (self.icon_size + 8..=96).contains(&self.cell_size)
            && (40..=100).contains(&self.opacity)
    }
    pub fn normalize(&mut self) {
        self.icon_size = self.icon_size.clamp(16, 64);
        self.cell_size = self.cell_size.clamp(24, 96).max(self.icon_size + 8);
        self.max_columns = self.max_columns.clamp(1, 12);
        self.opacity = self.opacity.clamp(40, 100);
    }
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub hotkey_modifiers: u32,
    pub hotkey_key: u32,
    pub entries: Vec<Entry>,
    pub launcher: LauncherSettings,
    pub language: Language,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            hotkey_modifiers: 4,
            hotkey_key: 32,
            entries: vec![],
            launcher: LauncherSettings::default(),
            language: Language::default(),
        }
    }
}
pub fn location() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or(tr(Text::NoLocalData))?;
    Ok(PathBuf::from(base).join("Porta").join("config.json"))
}
pub fn load(path: &Path) -> Result<Config, String> {
    if !path.exists() {
        let c = Config::default();
        save(path, &c)?;
        return Ok(c);
    }
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let mut config: Config = serde_json::from_slice(&data)
        .map_err(|e| format!("{}\n{}\n{e}", tr(Text::ConfigCorrupt), path.display()))?;
    config.launcher.normalize();
    Ok(config)
}
pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    fs::create_dir_all(path.parent().ok_or(tr(Text::InvalidLocation))?)
        .map_err(|e| e.to_string())?;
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
        assert_eq!(c.launcher, LauncherSettings::default());
    }
    #[test]
    fn v010_compatibility() {
        let old = r#"{"version":1,"hotkey_modifiers":4,"hotkey_key":32,"entries":[{"name":"旧設定","target":"D:\\日本語.exe","arguments":"--ok","working_directory":"D:\\","icon_path":"D:\\old.lnk","icon_index":2}]}"#;
        let c: Config = serde_json::from_str(old).unwrap();
        assert_eq!(c.entries[0].icon_index, 2);
        assert_eq!(c.launcher.icon_size, 32);
        assert!(c.entries[0].source_path.is_empty());
    }
    #[test]
    fn v011_language_migration_and_user_data() {
        let old = r#"{"version":1,"launcher":{"icon_size":40,"cell_size":56,"max_columns":4,"opacity":75},"entries":[{"name":"翻訳しない名前","target":"D:\\日本語.exe"}]}"#;
        let mut c: Config = serde_json::from_str(old).unwrap();
        assert_eq!(c.language, Language::system());
        assert_eq!(c.launcher.icon_size, 40);
        for language in [Language::Ja, Language::En] {
            c.language = language;
            let d: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
            assert_eq!(d.language, language);
            assert_eq!(d.entries[0].name, "翻訳しない名前");
            assert_eq!(d.entries[0].target, r"D:\日本語.exe");
        }
    }
    #[test]
    fn settings_bounds_and_roundtrip() {
        let mut c = Config::default();
        c.launcher = LauncherSettings {
            icon_size: 999,
            cell_size: 1,
            max_columns: 0,
            opacity: 0,
        };
        c.launcher.normalize();
        assert_eq!(
            (
                c.launcher.icon_size,
                c.launcher.cell_size,
                c.launcher.max_columns,
                c.launcher.opacity
            ),
            (64, 72, 1, 40)
        );
        assert_eq!(
            serde_json::from_str::<Config>(&serde_json::to_string(&c).unwrap())
                .unwrap()
                .launcher,
            c.launcher
        );
    }
}
