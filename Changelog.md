## v2.5.10-traffic.1

- 合并官方 v2.5.10，保留软件流量历史、分组和定制版在线更新

## v2.5.5-traffic.1

- 新增定制版在线更新通道，升级时保留流量功能并验证安装包签名
- 合并官方 v2.5.5 修复，保留快速历史查询和软件流量记录

## v2.5.4 + Traffic (local build)

- 优化历史流量查询与切换速度，降低记录开销，避免查询阻塞采样或误显示记录状态

- 支持右键隐藏订阅流量卡片并在管理显示中恢复；记录状态不再受历史未记录时段影响
- 修复软件图标：自动读取本机 EXE 图标；ChatGPT 与 Codex 默认合并为 OpenAI，软件明细仅按直连和订阅汇总
- 新增「流量」页面：按软件和订阅查询历史用量，支持自动归并与自定义分组
- 重做「流量」页面的卡片、软件图标和活动明细布局，将历史覆盖说明收进记录状态详情

## v2.5.4
## v2.5.5
<!-- Release-notes skeleton. Entries accumulate in ./Changelog.md as PRs land;
     before publishing a release, distill them:
     - user-visible changes only — no dev tooling, CI fixes, or refactors whose
       effect is already covered by another entry
     - describe outcomes, not internals: no internal module names, IPC or
       protocol details, or implementation mechanics — write what the user
       observes, not how the code achieves it
     - one line per theme: merge entries that share a root cause
     - each entry fits a single readable line (about 60 CJK characters); if it
       overflows, it is packing multiple themes or detail that belongs in the
       linked issue/PR — split it or drop the detail
     - line grammar: open with a verb (修复/新增/优化), with the platform
       first (Windows/macOS/Linux) when the change is platform-specific;
       merge sub-symptoms as 主题：症状、症状; full-width punctuation,
       「」 for UI labels, backticks for config keys and commands
     - platform entries sit under their platform heading (bold, emoji
       prefixed, ordered Windows/macOS/Linux, combined for pairs like
       macOS/Linux) at the end of their section;
       scripts-workflow/group_platforms.sh regroups, --check verifies
     HTML comments are stripped by the update dialog's sanitizer and hidden on
     GitHub, so they never reach users. -->
## v2.5.10

<details>
<summary><strong> 🐞 修复问题 </strong></summary>

- 修复全局模式缺少 `GLOBAL` 策略组，无法单独选择全局出口
- 修复服务模式下，SSH 节点的 `private-key` 使用私钥文件时内核无法启动
- 修复服务模式下，内核更新的 GEO 数据库不会同步回应用目录，导致使用新分类的规则无法通过校验
- 修复订阅的 DNS 配置变化后，「DNS 覆写」实际已关闭但开关仍显示开启且没有提示

**🖥️ Windows**

- Windows：修复安装程序重新安装或覆盖时未提示退出运行中应用，导致卸载报错或覆盖失败

</details>

<details>
<summary><strong> ✨ 新增功能 </strong></summary>


</details>

<details>
<summary><strong> 🚀 优化改进 </strong></summary>


</details>
