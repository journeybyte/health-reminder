//! 配置：三档提醒的开关 / 间隔，通用时长，以及持久化到 `%APPDATA%\health-reminder\config.json`。
//!
//! 带 `dev_*` 前缀的字段只用于命令行覆盖（方便测试），不会写入配置文件。

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::{Lang, Language};

pub const APP_DIR_NAME: &str = "health-reminder";
pub const CONFIG_FILE_NAME: &str = "config.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 护眼（20-20-20）
    pub eye_enabled: bool,
    pub eye_interval_min: u32,
    pub eye_countdown_sec: u32,
    /// 喝水
    pub water_enabled: bool,
    pub water_interval_min: u32,
    /// 久坐起身
    pub stand_enabled: bool,
    pub stand_interval_min: u32,
    /// 「推迟」后再提醒的等待时长
    pub snooze_min: u32,
    /// 键鼠空闲超过多久算“离开”，回来后重置全部计时
    pub idle_reset_min: u32,
    /// 界面语言：`auto`（跟随系统，默认）/ `zh` / `en`
    pub language: Language,

    // ---- 仅命令行调试用，不持久化 ----
    #[serde(skip)]
    pub dev_eye_sec: Option<u64>,
    #[serde(skip)]
    pub dev_water_sec: Option<u64>,
    #[serde(skip)]
    pub dev_stand_sec: Option<u64>,
    #[serde(skip)]
    pub dev_countdown_sec: Option<u32>,
    #[serde(skip)]
    pub dev_snooze_sec: Option<u64>,
    #[serde(skip)]
    pub dev_idle_sec: Option<u64>,
    /// `--lang zh|en|auto`：本轮进程临时指定语言，不写回配置文件
    #[serde(skip)]
    pub dev_lang: Option<Language>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            eye_enabled: true,
            eye_interval_min: 20,
            eye_countdown_sec: 20,
            water_enabled: true,
            water_interval_min: 60,
            stand_enabled: true,
            stand_interval_min: 60,
            snooze_min: 5,
            idle_reset_min: 3,
            language: Language::Auto,
            dev_eye_sec: None,
            dev_water_sec: None,
            dev_stand_sec: None,
            dev_countdown_sec: None,
            dev_snooze_sec: None,
            dev_idle_sec: None,
            dev_lang: None,
        }
    }
}

impl Config {
    pub fn config_dir() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(appdata) = std::env::var("APPDATA")
                && !appdata.is_empty()
            {
                return PathBuf::from(appdata).join(APP_DIR_NAME);
            }
            std::env::temp_dir().join(APP_DIR_NAME)
        }
        #[cfg(target_os = "macos")]
        {
            // ~/Library/Application Support/health-reminder
            if let Some(home) = std::env::var_os("HOME") {
                return PathBuf::from(home)
                    .join("Library/Application Support")
                    .join(APP_DIR_NAME);
            }
            std::env::temp_dir().join(APP_DIR_NAME)
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            std::env::temp_dir().join(APP_DIR_NAME)
        }
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join(CONFIG_FILE_NAME)
    }

    /// 读取配置；文件不存在或损坏时退回默认值。
    pub fn load() -> Self {
        let path = Self::config_path();
        match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Config>(&text) {
                Ok(cfg) => cfg.sanitized(),
                Err(e) => {
                    crate::log(format!("config_parse_error {e}，使用默认配置"));
                    Config::default()
                }
            },
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self).unwrap_or_default();
        fs::write(&path, text)
    }

    /// 把数值夹到合理范围，避免手改配置文件后出现 0 分钟之类的情况。
    pub fn sanitized(mut self) -> Self {
        self.eye_interval_min = self.eye_interval_min.clamp(1, 120);
        self.eye_countdown_sec = self.eye_countdown_sec.clamp(1, 60);
        self.water_interval_min = self.water_interval_min.clamp(1, 240);
        self.stand_interval_min = self.stand_interval_min.clamp(1, 240);
        self.snooze_min = self.snooze_min.clamp(1, 30);
        self.idle_reset_min = self.idle_reset_min.clamp(1, 30);
        self
    }

    // ---- 运行时实际生效的秒数（优先用命令行调试值）----

    /// 当前实际生效的界面语言：`--lang` 调试覆盖 > 配置项（auto 时看系统语言）
    pub fn lang(&self) -> Lang {
        self.dev_lang.unwrap_or(self.language).resolve()
    }

    pub fn eye_countdown(&self) -> u32 {
        self.dev_countdown_sec.unwrap_or(self.eye_countdown_sec)
    }

    pub fn snooze_secs(&self) -> u64 {
        self.dev_snooze_sec.unwrap_or(self.snooze_min as u64 * 60)
    }

    pub fn idle_reset_secs(&self) -> u64 {
        self.dev_idle_sec.unwrap_or(self.idle_reset_min as u64 * 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Lang;

    #[test]
    fn default_matches_documented_values() {
        let c = Config::default();
        assert!(c.eye_enabled && c.water_enabled && c.stand_enabled);
        assert_eq!(c.eye_interval_min, 20);
        assert_eq!(c.eye_countdown_sec, 20);
        assert_eq!(c.water_interval_min, 60);
        assert_eq!(c.stand_interval_min, 60);
        assert_eq!(c.snooze_min, 5);
        assert_eq!(c.idle_reset_min, 3);
        assert_eq!(c.language, Language::Auto);
    }

    #[test]
    fn sanitized_clamps_below_min_to_lower_bounds() {
        let c = Config {
            eye_interval_min: 0,
            eye_countdown_sec: 0,
            water_interval_min: 0,
            stand_interval_min: 0,
            snooze_min: 0,
            idle_reset_min: 0,
            ..Config::default()
        }
        .sanitized();
        assert_eq!(
            (
                c.eye_interval_min,
                c.eye_countdown_sec,
                c.water_interval_min,
                c.stand_interval_min,
                c.snooze_min,
                c.idle_reset_min
            ),
            (1, 1, 1, 1, 1, 1)
        );
    }

    #[test]
    fn sanitized_clamps_above_max_to_upper_bounds() {
        let c = Config {
            eye_interval_min: u32::MAX,
            eye_countdown_sec: u32::MAX,
            water_interval_min: u32::MAX,
            stand_interval_min: u32::MAX,
            snooze_min: u32::MAX,
            idle_reset_min: u32::MAX,
            ..Config::default()
        }
        .sanitized();
        assert_eq!(
            (
                c.eye_interval_min,
                c.eye_countdown_sec,
                c.water_interval_min,
                c.stand_interval_min,
                c.snooze_min,
                c.idle_reset_min
            ),
            (120, 60, 240, 240, 30, 30)
        );
    }

    #[test]
    fn sanitized_keeps_in_range_values_untouched() {
        let c = Config {
            eye_interval_min: 45,
            eye_countdown_sec: 10,
            water_interval_min: 90,
            stand_interval_min: 30,
            snooze_min: 15,
            idle_reset_min: 10,
            ..Config::default()
        }
        .sanitized();
        assert_eq!(c.eye_interval_min, 45);
        assert_eq!(c.eye_countdown_sec, 10);
        assert_eq!(c.water_interval_min, 90);
        assert_eq!(c.stand_interval_min, 30);
        assert_eq!(c.snooze_min, 15);
        assert_eq!(c.idle_reset_min, 10);
    }

    #[test]
    fn missing_json_fields_fall_back_to_defaults() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(cfg.eye_interval_min, 20);
        assert_eq!(cfg.language, Language::Auto);
        assert!(cfg.eye_enabled);
    }

    #[test]
    fn invalid_language_in_json_is_rejected() {
        assert!(serde_json::from_str::<Config>(r#"{"language":"fr"}"#).is_err());
    }

    #[test]
    fn dev_fields_are_not_serialized() {
        let c = Config {
            dev_eye_sec: Some(6),
            dev_lang: Some(Language::Zh),
            ..Config::default()
        };
        let text = serde_json::to_string(&c).unwrap();
        assert!(!text.contains("dev_"), "dev_* 字段不应写盘: {text}");
        let back: Config = serde_json::from_str(&text).unwrap();
        assert!(back.dev_eye_sec.is_none());
        assert!(back.dev_lang.is_none());
    }

    #[test]
    fn dev_overrides_take_priority_at_runtime() {
        let mut c = Config {
            language: Language::En,
            ..Config::default()
        };
        assert_eq!(c.lang(), Lang::En);

        c.dev_lang = Some(Language::Zh);
        assert_eq!(c.lang(), Lang::Zh);

        c.dev_countdown_sec = Some(4);
        assert_eq!(c.eye_countdown(), 4);

        c.dev_snooze_sec = Some(2);
        assert_eq!(c.snooze_secs(), 2);

        c.dev_idle_sec = Some(3600);
        assert_eq!(c.idle_reset_secs(), 3600);
    }
}
