# 变更记录（Changelog）

本文件记录项目的重要变更。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循 [Semantic Versioning](https://semver.org/lang/zh-CN/)。

## [Unreleased]

暂无。

## [0.1.0] - 2026-12-31

首个公开版本。

### Added

- 三档健康提醒：护眼 20-20-20（带倒计时环，归零自动关闭）、喝水、久坐起身，每档独立间隔与开关
- 主页面：三档实时倒计时与进度条、重置计时 / 立即提醒 / 重置全部、间隔数字框（步进与直接输入）、通用设置（护眼倒计时、推迟时长、离开重置、开机自启、语言）
- 提醒卡片：主屏右下角无边框置顶小窗，滑入动画，「完成 / 推迟 N 分钟」；提醒期间所有倒计时暂停
- 空闲检测：键鼠空闲超过阈值暂停计时，回来后重置全部计时
- 托盘 / 菜单栏常驻：Windows 左键单击打开主页面、右键菜单；macOS 菜单栏图标弹菜单；关闭主页面仅隐藏到托盘
- 中英双语界面，默认跟随系统语言，可在主页面切换并持久化
- 单实例、开机自启（Windows 当前用户 Run 项 / macOS LaunchAgent）、配置持久化到 `config.json`
- 调试用命令行参数（间隔、倒计时、推迟、空闲阈值、语言、日志路径覆盖）
- Windows x64 与 macOS 通用（Apple Silicon + Intel）构建；GitHub Actions 自动打包并在 `v*` tag 创建 Release
- 图标生成器 `tools/icon-gen`：`icon.svg` → 多尺寸 `app.ico`、`app.icns`、托盘 RGBA 与预览图；界面线性 SVG 图标编译期内嵌
