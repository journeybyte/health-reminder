//! 三种提醒（护眼 / 喝水 / 久坐起身）的文案、配色与间隔。

use crate::config::Config;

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
            Kind::Water => cfg.dev_water_sec.unwrap_or(cfg.water_interval_min as u64 * 60),
            Kind::Stand => cfg.dev_stand_sec.unwrap_or(cfg.stand_interval_min as u64 * 60),
        }
    }

    // ---- 卡片文案 ----

    pub fn title(self) -> &'static str {
        match self {
            Kind::Eye => "护眼时间到",
            Kind::Water => "该喝水了",
            Kind::Stand => "起来活动一下",
        }
    }

    /// 主页面 / 设置列表里的名字
    pub fn panel_title(self) -> &'static str {
        match self {
            Kind::Eye => "护眼 · 20-20-20",
            Kind::Water => "喝水",
            Kind::Stand => "久坐起身",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Kind::Eye => "20-20-20",
            Kind::Water => "喝水提醒",
            Kind::Stand => "久坐提醒",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Kind::Eye => "看向 6 米外的远处，让眼睛放松 20 秒",
            Kind::Water => "起身接杯水，喝几口水",
            Kind::Stand => "站起来走一走，伸展一下肩颈",
        }
    }

    pub fn done_label(self) -> &'static str {
        match self {
            Kind::Eye => "完成",
            Kind::Water => "喝完了",
            Kind::Stand => "活动完了",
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
