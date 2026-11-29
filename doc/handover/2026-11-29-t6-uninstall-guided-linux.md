# W6 波次记录：T6 Linux 卸载引导页 + T7/T7b 设计文档

2026-11-29 · 差距收口第六波。范围决策（用户拍板）：T6 = 引导页方案、零提权；T7/T7b 本轮只出设计评审文档。

## 交付物

### T6 — Linux 卸载引导页

- `apps/oink/src/settings/schema.tsx`：uninstall 项 `only:'mac'` → `not:'win'`（mac+linux 可见）；desc 按平台分叉（Linux：「移除 Oink 及其数据、登录项与文件管理器集成」）；keywords 三语目录同步扩词（登录项/文件管理器）。
- `apps/oink/src/settings/UninstallControl.tsx`：加 `platform` 属性，Linux 分支对话框——说明「安装文件由包管理器持有，应用不提权」、`sudo dpkg -r oink` 命令框+复制按钮、「同时清除我的配置与数据」勾选（默认勾）：勾选→主按钮「清理并退出」调 `shell_uninstall`；不勾→仅显示命令+「关闭」。失败文案按 Linux 步名逐条（autostart/integrations/stop_backend/remove_data/installed_app）。
- `apps/oink/src-tauri/src/uninstall_linux.rs`（新文件，避让 uninstall.rs 500 行上限）：五步清理序列 `InstalledApp → Autostart → Integrations → StopBackend → RemoveData`，全部 $HOME 内操作零提权：
  - InstalledApp：守卫——仅打包布局（GUI 同名 `oink` + 旁置 `installed.json`，与文件管理器集成同一 `packaged()` 口径）可清理，开发树拒绝（防误删开发数据）；
  - Autostart：`oink_autostart::set_enabled(false, &NoMachineLayer)`（Linux 现状机器层恒 NoMachineLayer，与设置开关同路径）；
  - Integrations：`AgentConfig::load_from(data)` → `paste_as_file=false` → `save()` → `paste_file::apply()`（**走设置同路径反注册** nemo/dolphin/thunar；这些条目在 `~/.local/share/nemo/actions` 等数据目录之外，绝不靠 rm 数据目录带走）；
  - StopBackend：复用 `oink_agent::host::stop_backend`（15s）；
  - RemoveData：删 `data_dir()`/`cache_dir()`/`log_dir()`，NotFound 容忍；打开中的日志/锁文件按 Linux unlink 语义安全。
- `apps/oink/src-tauri/src/uninstall.rs`：Step 增 `Autostart/Integrations/RemoveData`（`cfg(any(linux,test))`）；mac 专有变体/`Failure::Microphone`/`prepare()`/`installed_bundle()` 反向 `cfg(any(macos,test))` 收拢——双向零 dead_code 告警。
- `apps/oink/src-tauri/src/commands.rs` + `app.rs`：Linux 版 `shell_uninstall`（无 messages 参数，清理完 `app.exit(0)`）；`uninstalling` 守卫三处 `cfg(macos)` 放宽为 `any(macos,linux)`——清理期间后端订阅断开延迟 UI 退出的既有逻辑对 Linux 生效。
- `apps/oink/src/api/client.ts`：`uninstall(messages?)` 可选化（Linux 空调用）。
- `crates/oink-agent/src/paste_file.rs`：`apply` 由 `pub(crate)` 提为 `pub`（卸载清理复用同一 apply 路径）。
- i18n：en/ja/ko 三语目录新增 15 键 + 替换 keywords 键（en 为基准键集，catalog completeness 测试过）。
- dpkg 口径：给 `-r` 不给 `-P`——purge 也清不掉 $HOME 数据，避免误导；命令框标注「在终端中执行」。

### T7/T7b — 设计评审文档（本轮不写实现）

- `doc/design/linux-auto-unlock.md`：Secret Service（dbus 0.9）凭证存储 + ScreenSaver/logind 锁屏检测 + XTEST 代输臂（ASCII-only v1）+ redacted/zeroize 卫生；现状 stub 资产盘点与 macOS 语义对齐表。
- `doc/design/linux-prelogin.md`：systemd 系统服务 + DM XAUTHORITY 发现 + `/var/lib/oink` 机器身份（对照 winsvc HKLM 认领）+ 与 XDG autostart 所有权互斥 + 威胁模型。

## 门禁

- `cargo fmt --check` / `cargo clippy --all-targets`（oink-ui + oink-agent）：零告警（mac 专有项与 Linux 新项双向 cfg 收拢，无 dead_code）。
- `cargo test --locked --workspace --no-fail-fast`：**CARGO_EXIT=0，113 二进制全 ok，3472 passed / 0 failed**（较 W5 +4：uninstall_linux 序列/守卫/删目录/序列化）。
- 前端：`tsc --noEmit` 零错；`vitest run` 108 文件 1607 全过（含 i18n catalog completeness、UninstallControl 14、SettingsPage 90）；`npm run build` 过。

## 遗留与诚实登记

- Linux 清理序列的**真机卸载演练未做**（不能卸载本机开发环境）；单测覆盖序列顺序/首败即停/守卫/删目录语义/序列化，autostart 与 integrations 两臂的真实系统效果挂用户手测清单（装 900004 包的机器上验证）。
- `sudo dpkg -r oink` 面向 .deb 安装（包名 `oink`）；其它发行版/安装形态不在本轮范围。
- T7/T7b 文档状态「待评审」，实现另起轮次。
