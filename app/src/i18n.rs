//! 界面文案（中文 / English）与语言设置。
//!
//! - `Language` 是配置里保存的选项：`Auto`（跟随系统，默认）/ `Zh` / `En`；
//! - `Lang` 是解析后的实际语言：`Zh` 或 `En`；
//! - 所有界面文案集中放在 `Texts` 结构体里：`ZH` / `EN` 两份常量，字段一一对应，
//!   编译期就能保证两种语言不会漏翻（少写一个字段直接编译不过）。

use serde::{Deserialize, Serialize};

/// 配置里保存的语言选项：默认跟随系统语言
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// 跟随系统语言（中文系统 → 中文，其它 → English）
    #[default]
    Auto,
    Zh,
    En,
}

impl Language {
    /// 配置 / 日志里用的小写代号
    pub fn key(self) -> &'static str {
        match self {
            Language::Auto => "auto",
            Language::Zh => "zh",
            Language::En => "en",
        }
    }

    /// 解析成实际生效的语言（`Auto` → 看系统语言）
    pub fn resolve(self) -> Lang {
        match self {
            Language::Zh => Lang::Zh,
            Language::En => Lang::En,
            Language::Auto => crate::platform::system_language(),
        }
    }
}

/// 实际生效的语言
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    pub fn key(self) -> &'static str {
        match self {
            Lang::Zh => "zh",
            Lang::En => "en",
        }
    }

    /// 取该语言的文案表
    pub fn t(self) -> &'static Texts {
        match self {
            Lang::Zh => &ZH,
            Lang::En => &EN,
        }
    }
}

/// 一份完整的界面文案表（字段名即用途）
pub struct Texts {
    // ---- 主页面 ----
    pub app_title: &'static str,
    pub subtitle: &'static str,
    pub subtitle_idle: &'static str,
    pub reset_all: &'static str,

    // ---- 三档提醒：主页面区块标题 / 卡片标题 / 卡片徽标 / 卡片副标题 / 完成按钮 ----
    pub eye_panel: &'static str,
    pub water_panel: &'static str,
    pub stand_panel: &'static str,
    pub eye_title: &'static str,
    pub water_title: &'static str,
    pub stand_title: &'static str,
    pub eye_badge: &'static str,
    pub water_badge: &'static str,
    pub stand_badge: &'static str,
    pub eye_sub: &'static str,
    pub water_sub: &'static str,
    pub stand_sub: &'static str,
    pub eye_done: &'static str,
    pub water_done: &'static str,
    pub stand_done: &'static str,

    // ---- 每一档区块里的状态 / 操作 ----
    pub next_reminder: &'static str,
    pub state_off: &'static str,
    pub state_paused: &'static str,
    pub state_reminding: &'static str,
    pub interval: &'static str,
    pub reset_timer: &'static str,
    pub remind_now: &'static str,
    pub unit_min: &'static str,
    pub unit_sec: &'static str,

    // ---- 通用设置 ----
    pub section_general: &'static str,
    pub eye_countdown_label: &'static str,
    pub snooze_delay_label: &'static str,
    pub idle_reset_label: &'static str,
    pub autostart_label: &'static str,
    pub language_label: &'static str,
    pub lang_auto: &'static str,
    pub lang_zh: &'static str,
    pub lang_en: &'static str,

    // ---- 页脚 ----
    pub tip: &'static str,
    pub hide_to_tray: &'static str,

    // ---- 提醒卡片：推迟按钮 = 前缀 + N + 后缀 ----
    pub snooze_prefix: &'static str,
    pub snooze_suffix: &'static str,

    // ---- 托盘菜单 ----
    pub tray_open_main: &'static str,
    pub tray_test_eye: &'static str,
    pub tray_test_water: &'static str,
    pub tray_test_stand: &'static str,
    pub tray_quit: &'static str,
}

impl Texts {
    /// “推迟 N 分钟” / “Snooze N min”
    pub fn snooze_button(&self, minutes: u32) -> String {
        format!("{}{}{}", self.snooze_prefix, minutes, self.snooze_suffix)
    }
}

pub static ZH: Texts = Texts {
    app_title: "健康提醒",
    subtitle: "护眼 · 喝水 · 久坐起身",
    subtitle_idle: "已暂停：键鼠离开中，回来后重置全部计时",
    reset_all: "重置全部",

    eye_panel: "护眼 · 20-20-20",
    water_panel: "喝水",
    stand_panel: "久坐起身",
    eye_title: "护眼时间到",
    water_title: "该喝水了",
    stand_title: "起来活动一下",
    eye_badge: "20-20-20",
    water_badge: "喝水提醒",
    stand_badge: "久坐提醒",
    eye_sub: "看向 6 米外的远处，让眼睛放松 20 秒",
    water_sub: "起身接杯水，喝几口水",
    stand_sub: "站起来走一走，伸展一下肩颈",
    eye_done: "完成",
    water_done: "喝完了",
    stand_done: "活动完了",

    next_reminder: "下次提醒",
    state_off: "已关闭",
    state_paused: "暂停中",
    state_reminding: "提醒中…",
    interval: "间隔",
    reset_timer: "重置计时",
    remind_now: "立即提醒",
    unit_min: "分钟",
    unit_sec: "秒",

    section_general: "通用",
    eye_countdown_label: "护眼倒计时",
    snooze_delay_label: "推迟后再提醒",
    idle_reset_label: "键鼠空闲多久算离开",
    autostart_label: "开机自启",
    language_label: "语言",
    lang_auto: "自动",
    lang_zh: "中文",
    lang_en: "English",

    tip: "提示：点击数字直接输入，回车或点别处确认，Esc 取消",
    hide_to_tray: "隐藏到托盘",

    snooze_prefix: "推迟 ",
    snooze_suffix: " 分钟",

    tray_open_main: "打开主页面",
    tray_test_eye: "立即护眼（测试）",
    tray_test_water: "立即喝水（测试）",
    tray_test_stand: "立即起身（测试）",
    tray_quit: "退出",
};

pub static EN: Texts = Texts {
    app_title: "Health Reminder",
    subtitle: "Eye rest · Hydration · Stand up",
    subtitle_idle: "Paused — you're away. Timers reset when you're back.",
    reset_all: "Reset all",

    eye_panel: "Eye rest · 20-20-20",
    water_panel: "Hydration",
    stand_panel: "Stand up",
    eye_title: "Time for eye rest",
    water_title: "Time to drink water",
    stand_title: "Time to stand up",
    eye_badge: "20-20-20",
    water_badge: "Hydration",
    stand_badge: "Sit less",
    eye_sub: "Look at something 6 m away for 20 s",
    water_sub: "Grab some water and take a few sips",
    stand_sub: "Stand up, walk around and stretch",
    eye_done: "Done",
    water_done: "Done",
    stand_done: "Done",

    next_reminder: "Next reminder",
    state_off: "Off",
    state_paused: "Paused",
    state_reminding: "Reminding…",
    interval: "Interval",
    reset_timer: "Reset timer",
    remind_now: "Remind now",
    unit_min: "min",
    unit_sec: "sec",

    section_general: "General",
    eye_countdown_label: "Eye rest countdown",
    snooze_delay_label: "Snooze delay",
    idle_reset_label: "Idle time before away",
    autostart_label: "Launch at login",
    language_label: "Language",
    lang_auto: "Auto",
    lang_zh: "中文",
    lang_en: "English",

    tip: "Tip: click a number to type; Enter confirms, Esc cancels",
    hide_to_tray: "Hide to tray",

    snooze_prefix: "Snooze ",
    snooze_suffix: " min",

    tray_open_main: "Open main window",
    tray_test_eye: "Test: eye rest",
    tray_test_water: "Test: drink water",
    tray_test_stand: "Test: stand up",
    tray_quit: "Quit",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_key_matches_serde_representation() {
        for (lang, key) in [
            (Language::Auto, "auto"),
            (Language::Zh, "zh"),
            (Language::En, "en"),
        ] {
            assert_eq!(lang.key(), key);
            assert_eq!(serde_json::to_string(&lang).unwrap(), format!("\"{key}\""));
            assert_eq!(
                serde_json::from_str::<Language>(&format!("\"{key}\"")).unwrap(),
                lang
            );
        }
    }

    #[test]
    fn explicit_languages_resolve_without_system_lookup() {
        assert_eq!(Language::Zh.resolve(), Lang::Zh);
        assert_eq!(Language::En.resolve(), Lang::En);
    }

    #[test]
    fn snooze_button_uses_language_prefix_and_suffix() {
        assert_eq!(ZH.snooze_button(5), "推迟 5 分钟");
        assert_eq!(EN.snooze_button(5), "Snooze 5 min");
    }

    #[test]
    fn lang_selects_matching_texts_table() {
        assert_eq!(Lang::Zh.key(), "zh");
        assert_eq!(Lang::En.key(), "en");
        assert_eq!(Lang::Zh.t().app_title, ZH.app_title);
        assert_eq!(Lang::En.t().app_title, EN.app_title);
        assert_ne!(ZH.app_title, EN.app_title);
    }
}
