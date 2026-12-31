//! 三种提醒（护眼 / 喝水 / 久坐起身）的文案、配色与间隔。

use crate::config::Config;
use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 护眼：20-20-20 法则，带 20 秒倒计时环
    Eye,
    /// 喝水
    Water,
    /// 久坐起身活动
    Stand,
}

pub const ALL_KINDS: [Kind; 3] = [Kind::Eye, Kind::Water, Kind::Stand];

impl Kind {
    pub fn index(self) -> usize {
        match self {
            Kind::Eye => 0,
            Kind::Water => 1,
            Kind::Stand => 2,
        }
    }

    /// 日志 / 配置里用的英文代号
    pub fn key(self) -> &'static str {
        match self {
            Kind::Eye => "eye",
            Kind::Water => "water",
            Kind::Stand => "stand",
        }
    }

    pub fn enabled(self, cfg: &Config) -> bool {
        match self {
            Kind::Eye => cfg.eye_enabled,
            Kind::Water => cfg.water_enabled,
            Kind::Stand => cfg.stand_enabled,
        }
    }

    pub fn interval_secs(self, cfg: &Config) -> u64 {
        match self {
            Kind::Eye => cfg.dev_eye_sec.unwrap_or(cfg.eye_interval_min as u64 * 60),
            Kind::Water => cfg
                .dev_water_sec
                .unwrap_or(cfg.water_interval_min as u64 * 60),
            Kind::Stand => cfg
                .dev_stand_sec
                .unwrap_or(cfg.stand_interval_min as u64 * 60),
        }
    }

    // ---- 卡片文案（按当前界面语言取）----

    pub fn title(self, lang: Lang) -> &'static str {
        let t = lang.t();
        match self {
            Kind::Eye => t.eye_title,
            Kind::Water => t.water_title,
            Kind::Stand => t.stand_title,
        }
    }

    /// 主页面 / 设置列表里的名字
    pub fn panel_title(self, lang: Lang) -> &'static str {
        let t = lang.t();
        match self {
            Kind::Eye => t.eye_panel,
            Kind::Water => t.water_panel,
            Kind::Stand => t.stand_panel,
        }
    }

    pub fn badge(self, lang: Lang) -> &'static str {
        let t = lang.t();
        match self {
            Kind::Eye => t.eye_badge,
            Kind::Water => t.water_badge,
            Kind::Stand => t.stand_badge,
        }
    }

    pub fn subtitle(self, lang: Lang) -> &'static str {
        let t = lang.t();
        match self {
            Kind::Eye => t.eye_sub,
            Kind::Water => t.water_sub,
            Kind::Stand => t.stand_sub,
        }
    }

    pub fn done_label(self, lang: Lang) -> &'static str {
        let t = lang.t();
        match self {
            Kind::Eye => t.eye_done,
            Kind::Water => t.water_done,
            Kind::Stand => t.stand_done,
        }
    }

    /// 只有护眼带倒计时环，到 0 自动关窗
    pub fn is_countdown(self) -> bool {
        matches!(self, Kind::Eye)
    }

    // ---- 配色（主色 / 浅底 / 深文字）----

    pub fn accent(self) -> u32 {
        match self {
            Kind::Eye => 0x2563EB,
            Kind::Water => 0x0284C7,
            Kind::Stand => 0x16A34A,
        }
    }

    /// 主按钮 hover 时的深一档颜色
    pub fn accent_hover(self) -> u32 {
        match self {
            Kind::Eye => 0x1D4ED8,
            Kind::Water => 0x0369A1,
            Kind::Stand => 0x15803D,
        }
    }

    pub fn accent_soft(self) -> u32 {
        match self {
            Kind::Eye => 0xDBEAFE,
            Kind::Water => 0xE0F2FE,
            Kind::Stand => 0xDCFCE7,
        }
    }

    pub fn accent_text(self) -> u32 {
        match self {
            Kind::Eye => 0x1D4ED8,
            Kind::Water => 0x0369A1,
            Kind::Stand => 0x15803D,
        }
    }

    /// 对应图标资源路径（assets/icons/*.svg，由 assets::Assets 编译期内嵌）
    pub fn icon_path(self) -> &'static str {
        match self {
            Kind::Eye => "icons/eye.svg",
            Kind::Water => "icons/droplet.svg",
            Kind::Stand => "icons/stand.svg",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_matches_position_in_all_kinds() {
        for (i, k) in ALL_KINDS.into_iter().enumerate() {
            assert_eq!(k.index(), i, "{} 的 index 与 ALL_KINDS 顺序不一致", k.key());
        }
    }

    #[test]
    fn keys_are_unique_and_stable() {
        assert_eq!(ALL_KINDS.map(|k| k.key()), ["eye", "water", "stand"]);
    }

    #[test]
    fn only_eye_has_countdown() {
        assert!(Kind::Eye.is_countdown());
        assert!(!Kind::Water.is_countdown());
        assert!(!Kind::Stand.is_countdown());
    }

    #[test]
    fn enabled_follows_config_flags() {
        let cfg = Config {
            eye_enabled: false,
            ..Config::default()
        };
        assert!(!Kind::Eye.enabled(&cfg));
        assert!(Kind::Water.enabled(&cfg));
        assert!(Kind::Stand.enabled(&cfg));
    }

    #[test]
    fn interval_prefers_dev_override() {
        let mut cfg = Config::default();
        assert_eq!(Kind::Eye.interval_secs(&cfg), 20 * 60);
        assert_eq!(Kind::Water.interval_secs(&cfg), 60 * 60);
        assert_eq!(Kind::Stand.interval_secs(&cfg), 60 * 60);

        cfg.dev_eye_sec = Some(6);
        cfg.dev_water_sec = Some(7);
        cfg.dev_stand_sec = Some(8);
        assert_eq!(Kind::Eye.interval_secs(&cfg), 6);
        assert_eq!(Kind::Water.interval_secs(&cfg), 7);
        assert_eq!(Kind::Stand.interval_secs(&cfg), 8);
    }
}
