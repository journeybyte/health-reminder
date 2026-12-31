# 安全策略（SECURITY）

## 支持的版本

| 版本 | 是否接收安全修复 |
| --- | --- |
| `0.1.x`（最新 GitHub Release，当前 `v0.1.1`） | 是 |
| 更早版本、非 Release 渠道获取的构建 | 否，请先升级到最新 Release |

## 报告漏洞

- 请通过 GitHub 仓库的私密漏洞报告提交：仓库页面 **Security → Report a vulnerability**（GitHub Security Advisories），仓库地址 `https://github.com/journeybyte/health-reminder`
- 不要在公开 issue / PR 中贴出可直接利用的细节或 PoC；如果私密报告入口不可用，可先开一个不含细节的 issue 说明希望私下联系维护者
- 报告尽量包含：受影响的版本与平台（Windows 或 macOS）、复现步骤、影响范围、预期行为与实际行为；有修复建议可一并附上
- 项目未承诺固定的响应时限；确认后会通过该私密渠道同步处理进展

## 范围

- 在范围内：由本仓库源码构建的 Windows / macOS 应用及其 Release 产物（Windows 单文件 exe / macOS DMG）；配置读取（`config.json`）、日志文件（`health-reminder.log`）、开机自启项（Windows `HKCU\...\Run` / macOS `~/Library/LaunchAgents`）、单实例锁文件（`instance.lock`）、CI 发布流程
- 不在范围：非官方渠道分发或被修改的二进制、第三方依赖自身的漏洞（请上报给对应上游项目）、用户自行改动的系统或账户环境

## 安全相关设计事实

- 应用不发起网络请求，不收集或上传用户数据
- 不需要管理员权限：开机自启只写当前用户级位置，配置与锁文件位于用户配置目录
- 日志只写本地临时目录（可用 `--log` 改路径），每次启动截断重写
- macOS 签名 / 公证凭据只通过 GitHub Secrets 注入 CI，不存放在仓库内
