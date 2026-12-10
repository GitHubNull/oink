# Linux 登录前（pre-login）键鼠共享实施交接

2026-12-10 · 分支 `feat/linux-prelogin`（基线 `ca0e3d6` `chore(release): start 0.4.0`）

## 1. 一句话状态

**代码、自动化门禁与 LightDM 登录界面真机验收全部完成（2026-12-11，构建 900022）。**
用户按 §9 执行了完整验收链：认领 → 注销/greeter 对端键鼠（两轮）→ 登录交接 →
重启冷启动 → worker fd 红线取样 → 免确认释放，全部通过；仅 purge 未执行（按需）。

## 2. 基线环境与 git 状态

- 仓库：`/home/wgh/dev/cross_platform_app/oink`，分支 `feat/linux-prelogin`。
- 设计文档：`doc/design/linux-prelogin.md`（状态已更新为「已实施」，评审点 A/B 已定稿）。
- 本机栈：Linux Mint Cinnamon + **LightDM**（Mint 21+ 默认；X11 greeter，Xorg
  `/usr/lib/xorg/Xorg :0 -auth /var/run/lightdm/root/:0`，auth 目录 0700 root），systemd 255，
  `systemd-analyze` 可用。设计文档早期写的「MDM」为旧版 Mint 栈，已更正。
- 构建纪律：安装包必须从干净已提交树经 `build-support/build.py` 产出，`--source-commit` 取 `git rev-parse HEAD` 完整 40 位；本地构建号地板 `900017`，本轮最终使用 `900022`（`900018`–`900021` 均为含已修 bug 的作废包）。
- 未推送、未打 tag、未发版（push / tag / 合并 main 均需用户单独指令）。

## 3. 任务表

| ID | 范围 | 状态 | 证据 / 下一步 |
|---|---|---|---|
| P1 | `oink-linsvc` 机器存储、wire 协议、polkit 认领 | 已完成 | `crates/oink-linsvc/src/{lib,store,policy,wire,claim}.rs` |
| P2 | X server 发现、会话互斥、supervisor、worker Linux 臂 | 已完成 | `xserver.rs`、`session.rs`、`supervisor.rs` + `supervisor/tests.rs`、`oink-agent/src/prelogin/{linux,worker}.rs` |
| P3 | deb 打包（unit/policy/maintainer scripts/verify） | 已完成 | `packaging/linux/{oink-prelogin.service,com.hachiwii.oink.policy,postinst,prerm,postrm}`、`deb.py` |
| P4 | UI 接线（复用开关、Wayland 提示、卸载 purge 引导） | 已完成 | `SettingsPage.tsx`、`UninstallControl.tsx`、四语 i18n |
| P5 | 自动化门禁 | 已完成 | 见 §4 |
| P6 | LightDM 真机验收（装包→认领→greeter 键鼠→登录/注销交接→冷启动→释放→purge） | **已完成（2026-12-11）** | 见 §4 真机小节与 §10 记录；purge 未执行（按需） |

## 4. 已验证证据（自动化）

- `cargo test -p oink-linsvc -p oink-autostart -p oink-agent --all-targets`：全绿（`oink-linsvc` 22 项、`oink-autostart` 46 项、`oink-agent` 1200+ 项及集成测试）。
  - `prelogin::export_tests::platform_export::normal_exit_flushes_pending_snapshot_without_waiting_for_debounce`：用 `Node::prepare` + `FakeStore` 验证在 2s 防抖尚未触发时正常退出也会通过捕获的活 `store` 完成最终快照推送（修复重构引入的 `S::default()` `unreachable!` panic 回归，同时保护 Windows 与 Linux）。
  - `supervisor_end_to_end_claim_push_spawn_handoff_and_release`（0.55s）：临时目录 Layout + 伪 `/proc/42/cmdline`（`Xorg :99 -auth …`）+ 记录型 `TestUnits`（**不触碰宿主机 systemd**），走完 socket Status → claim → Snapshot 推送 → 子进程环境断言（`DISPLAY`/`XAUTHORITY`/`HOME`/`XDG_CACHE_HOME`/`OINK_PRELOGIN=1`）→ 用户登录 SIGTERM 回收 → 回到 greeter 退避复起（PID 变化）→ Release 停机 + `disable` 单元 + 退出清理 socket。
- `cargo clippy -p oink-linsvc -p oink-autostart -p oink-agent -p oink-ui --all-targets -- -D warnings`：0 告警。
- `python3 packaging/tests/test_linux_deb.py`：15 项 OK（含 `postinst` 无 `enable` 红线、`dpkg-deb -e` 校验 maintainer scripts 0755、`systemd-analyze verify` 正常/缺失跳过/坏单元拒绝）。
- 前端：`tsc --noEmit`、目标 vitest（含 Wayland 提示与授权按钮隐藏用例）、`cargo check -p oink-ui --features custom-protocol`。
- 依赖与署名：`Cargo.lock` 仅新增内部 path crate `oink-linsvc`，零新增外部 registry 依赖，`third-party-licenses.json` / `THIRD_PARTY_LICENSES.md` / `NOTICE` 无漂移。
- 行数约束：所有新增/修改 Rust 文件 ≤436 行；`SettingsPage.tsx`（553→557）与 `SettingsPage.test.tsx`（538→552）在 HEAD 已超限，本次仅最小增量（+10/-3、+14）。

### 真机验收（2026-12-11，900022，LightDM）

- greeter 键鼠：注销后监督者 1.5s 轮询内拉起 worker（`display=:0`），对端 TLS/bootstrap 与 `remote:true` 输入事件在日志中可见（两轮注销实测）。
- 登录交接：登录瞬间 worker `pre-login backend stopping`，用户后端接管；任一时间至多一个 oink-backend 业务实例。
- 冷启动：开关保持开启时重启，单元随 boot 自启（supervisor PID 低位），greeter 未登录即可由对端控制并完成密码登录。
- root 会话总线隔离：登录界面期间 `journalctl -u oink-prelogin.service | grep -iE "screen ?saver|dbus|gvfs|at-spi|portal"` 零输出；服务 cgroup 仅 supervisor（与 greeter 期的 worker）。
- worker fd 红线：`.release-tools/audit-worker-fd.sh` 取样 34 份，零 `/home`/`/Users` 句柄。
- 释放：关闭开关不弹授权（socket Release），`state.json` → `{"enabled":false,"owner_uid":null}`，`identity/` 删除，单元 `disabled`；supervisor 进程保留至重启（`disable` 不带 `--now`，设计如此），重启后不再拉起。

## 5. 产品代码现状（关键锚点）

- `crates/oink-linsvc/src/lib.rs:52`：`Layout::system()` → `/var/lib/oink`（`state.json` 0644 / `identity/` 0700 / `work/` 0700 / `Logs/` 0700）、`/run/oink/prelogin.sock`（0666）、`/opt/oink/{oink-agent,oink-backend}`；`packaged_install()` 要求 `installed.json` + `oink` + `/run/systemd/system`。
- `crates/oink-linsvc/src/store.rs:202`：`ready()` 要求 `state.enabled && state.owner_uid == snapshot_owner`；快照整目录原子替换（`identity.new.<pid>` → `identity.old.<pid>`），文件 0600，拒绝符号链接。
- `crates/oink-linsvc/src/supervisor.rs:314`：`run_with_probe` 主循环（1.5s `POLL`、5s `RESTART_DELAY`、2.5s `STOP_GRACE`）；`ChildProcess::spawn` `env_clear()` 后仅注入白名单 env；Release 时 `systemctl disable`（不带 `--now`，避免自杀 cgroup）。
- `crates/oink-linsvc/src/xserver.rs:128`：扫 `/proc/<pid>/cmdline` 匹配 `Xorg`/`X`，`-auth` → `environ` → MDM/LightDM/GDM 路径兜底；`wayland_only()` 区分无 Xorg 但有 DM 进程。
- `crates/oink-linsvc/src/session.rs:50`：`user_backend_alive` 读 `/proc/<pid>/status` 的 `Uid:`（**不能看 `exe` 属主**，安装后二进制恒为 root），排除 supervisor 自身 child pid。
- `crates/oink-agent/src/prelogin/linux.rs:50`：`MachineLayer` 实现——`claim` 走 `pkexec /opt/oink/oink-agent prelogin-claim`；`release` 走 socket `Release` 帧（免确认，`SO_PEERCRED` uid==owner）；`wayland_only` 上报 UI。
- `crates/oink-agent/src/prelogin/worker.rs:1`：`oink-backend --prelogin` 入口校验、单向重建 `work/`、初始化日志与 `Profile::Prelogin`（无 IPC/tray/UI/剪贴板，XTEST 注入）。
- `crates/oink-agent/src/backend/main.rs`：Linux 下 `--prelogin-supervise` → `oink_linsvc::run()`，`--prelogin` → `oink_agent::prelogin::run()`，先于普通 session 分类。

## 6. 环境手册与构建命令

- Node 钉版：`PATH="$PWD/.release-tools/node-v24.14.1-linux-x64/bin:$PATH"`（shell 默认 24.14.0 会撞 `EBADENGINE`）。
- 构建（干净已提交树）：
  ```bash
  TREE=$(python3 build-support/provenance.py)
  COMMIT=$(git rev-parse HEAD)
  PATH="$PWD/.release-tools/node-v24.14.1-linux-x64/bin:$PATH" \
    python3 build-support/build.py \
      --target x86_64-unknown-linux-gnu \
      --source-tree-sha256 "$TREE" \
      --source-commit "$COMMIT" \
      --build 900022 \
      --symbols-output /home/wgh/oink-symbols/900022
  ```
- 产物：`target/x86_64-unknown-linux-gnu/release/oink_0.4.0-build900022_amd64.deb`。
- 隔离测试入口：supervisor 测试用 `#[tokio::test(start_paused = true)]` + `Probe` / `UnitControl` 注入，无需 root、不碰真实 `/var/lib/oink`、`/run/oink` 或 `systemctl`。

## 7. 已知坑与平台限制

1. **Tokio 暂停时钟陷阱**：`start_paused = true` 下，测试里只做真实 `spawn_blocking(sleep)` 会让 1500ms 虚拟 `POLL` 永不触发；而等待真实子进程退出时若无真实阻塞任务，虚拟时钟又会瞬间耗尽 `STOP_GRACE`/socket 超时。测试侧用「100ms 虚拟推进 + 5ms 真实让出」轮询，并在 `Release` 期间用 `exchange_realtime` 保持真实节拍。
2. **systemd 沙箱红线**：unit 用 `ProtectHome=read-only`（保留 `/run/user/<gdm-uid>/gdm/Xauthority` 可读），**绝不能加 `PrivateTmp=true`**（会隔离 `/tmp/.X11-unix/X0`）。
3. **DM 覆盖**：LightDM 已真机核实（Mint 21+）；MDM/GDM 已实现但**未经真机验证**。
   `wayland_only()` 在用户态运行：LightDM auth 目录 0700 root 用户态不可读，判据必须是
   「Xorg 进程是否存在」（`1e530ba` 的 `has_x_server`），不能用 `discover()` 是否成功。
4. **Wayland-only DM**：平台限制，不支持登录前键鼠；监督者安静待命，设置页显示提示并隐藏「授权」按钮。
5. **greeter 密码代输**：已决策不做（凭证在用户 keyring，登录前不可用）；greeter 密码由共享键盘远程手动输入。
6. **日志时间戳**：UTC（Z 后缀），对照本机口述时间需 +8。
7. **Node 绑定的 Store 禁止实现 panic 型 `Default`**：`ExportTrigger` 存于非泛型 `NodeInner`，退出钩子须通过 `Arc<dyn Fn(&Path) + Send + Sync>` 捕获活 `store`（`exit_flush`），不能用 `S::default()` 重建（`6b4d823` 修复）。
8. **用户态 `store::status()` 权限链路**（`e94174c` 修复）：`identity/`（0700 root）不可被用户进程进入，修复前 `Machine::status()` 恒 `PermissionDenied → Rejected`——claim 后 UI 状态错误、快照导出链 `enabled()` 失败导致快照永不推送（worker 永不启动）、关开关跳过 release 残留 enabled。修复：`status()` 对 `PermissionDenied` 降级为 `snapshot=false`（UI 只用 `enabled/owner`，root 侧 supervisor 不受影响），用 identity 目录内 symlink（同 `ErrorKind`）模拟 EACCES 做回归测试。**教训：store 测试里 claim/push 的文件由测试进程自己创建（owner==caller），模拟不出「root 创建、用户读取」——跨权限面必须用错误类型注入**。
9. **Wayland-only 下跳过 claim**（`e94174c`）：修复前打开开关仍会弹 polkit 授权并 enable 单元，违背决策 4「安静待命」；现 `apply_layers` 在 `wayland_only` 时不调 `claim()`（测试用 panic 断言 claim 不被调用），用户层注册不变，UI 提示与隐藏授权按钮一致。
10. **`wayland_only()` 用户态误报**（`1e530ba`，装机后实测发现）：用户后端以普通用户身份调 `wayland_only()`，LightDM 的 `/var/run/lightdm/root`（0700 root）使其 `discover()` 必然失败，X11 会话被误判 Wayland-only——UI 显示「Wayland 不支持」且不弹授权。修复：新增 `has_x_server()` 只看 Xorg/X 进程存在性（不看 auth），`discover()` 仍只用于 root supervisor。**教训：任何面向 UI 的 /proc 探测都要按调用者权限设计，测试 fixture 的 auth 文件由测试进程自建，模拟不出 root-only auth**。
11. **注销残留会话永久 closing**（`b0d4bf6`，装机实测发现）：geoclue demo agent / printer applet 等桌面辅助进程注销后以 PPID=1 残留，logind 会话停在 `State=closing` 永不 `Removed`（`last` 可见会话已 logout、`loginctl` 可见 closing），互斥判定误当作人类会话 → greeter 期间 worker 永不启动、journal 只有一行 Started。修复：读取 logind 会话 `State` 属性，`closing` 不计入人类会话（未知状态仍保守阻止）。**排查手法：`last -x` 看登录历史、`loginctl show-session <id> -p Class,Type,State` 看 closing、`journalctl -u systemd-logind` 看 “Waiting for processes to exit” 且无 “Removed session”，cgroup.procs 定位挂住进程**。
12. **worker 拉起 root 会话总线**（`f23c53e`，装机实测发现）：pre-login worker 的 GTK/GIO 依赖在缺 `DBUS_SESSION_BUS_ADDRESS` 时经 greeter X11 autolaunch 拉起 **root dbus-daemon**，并 D-Bus 激活 `at-spi`、`gvfsd`、`xdg-desktop-portal` 等 root 会话服务（Cinnamon 屏保被以 root 激活并报 `loginctl show-user root`）。修复：worker env 加 `DBUS_SESSION_BUS_ADDRESS=disable:`、`GTK_A11Y=none`、`NO_AT_BRIDGE=1`，e2e 断言三变量；accept 脚本新增「服务 cgroup 只允许 supervisor/worker」审计。**教训：任何在图形会话里运行的进程都要显式切断会话总线，libdbus 的 X11 autolaunch 会自动以当前用户身份拉起服务**。
13. **释放后 supervisor 进程保留**：release 只 `disable` 不 `stop`（避免 `systemctl` 杀掉自身
    cgroup），进程与 socket 存活到重启为止；`is-enabled=disabled` 已保证下次 boot 不再拉起。
    accept 脚本的已释放判读文案已按此修正。**这也是「关闭开关后 pgrep 仍见 `--prelogin-supervise`」
    属预期而非残留的原因。**
14. **greeter 的 X server 由 DM 管理、不可假定连续**：LightDM 实测注销后会为 greeter 新起 Xorg
    （`:0`，pid 变化，`backend started` 日志里的 pid 是 Xorg 而非 worker）；监督者每轮重新
    `discover()`，不依赖登录前后的 server 连续性。

## 8. 用户红线与禁止事项

- **严禁向用户真实桌面注入合成键鼠**（XTEST/xdotool/对端转发搬动指针）；greeter 输入验证由用户在登录界面物理/对端手动操作，代理不得注销用户当前会话。
- **root 进程永不读写用户 home**：快照单向（用户 → 机器），`work/` 不回拷。
- 需要 sudo 的操作只提供脚本交用户执行，不尝试非交互 sudo。
- 未经用户明确指令：不 push、不打 tag、不合并 main、不触发发版。

## 9. 验收标准（DoD，交用户执行）

安装与验收脚本：`.release-tools/install-900022.sh`（装包 + 自动静态审计；已释放态会停掉旧监督者清理 cgroup）、`.release-tools/accept-900022.sh`（认领后状态/fd/互斥与 cgroup 审计）、`.release-tools/audit-worker-fd.sh`（注销前启动、跨 greeter 窗口的 worker fd 取样器）。

1. 安装 `900022` 后，`oink-prelogin.service` 处于 **disabled**（未认领不启动；此前已认领的升级会保留认领并由 `postinst` 重启监督者，属预期）。
2. 设置页打开「开机自动启动」→ 弹出一次 polkit 授权 → 允许后 `systemctl is-enabled oink-prelogin.service` = `enabled`，`/var/lib/oink/identity/` 生成且权限 0700/`device.key` 0600。
3. **登录界面可用**：对端局域网主机连接本机，在本机 MDM greeter 移动鼠标、输入用户名与密码并登录成功（反向死局解除）。
4. **交接互斥**：登录瞬间 `--prelogin` worker 退出，用户会话 oink 接管；注销回到 greeter 后 worker 复起；`pgrep -fa oink-backend` 任一时刻至多一个实例。
5. **红线审计**：supervisor 与 worker 的 `/proc/<pid>/fd` 无任何 `/home/` 路径。
6. **释放免确认**：关闭「开机自动启动」→ 不弹授权框，`identity/` 清空、单元 disabled、worker 停止。
7. **卸载清理**：需要彻底卸载时使用 `sudo dpkg --purge oink`，确认 `/var/lib/oink` 与 `/run/oink` 被清除。

## 10. 交接记录

| 日期 | 代理 | 范围 | 结果 | 产物 |
|---|---|---|---|---|
| 2026-12-10 | Qoder | P1–P5 实现 + 退出导出修复 + 自动化门禁 + 文档同步 | `7bf0d28` 功能、`ecbf69e` 文档、`6b4d823` 退出导出修复、`e94174c`+`3f13e3f` 审查修复（均未推送）；真机验收以 `900022` 为准 | `crates/oink-linsvc/`、`oink-agent/src/prelogin/`、`packaging/linux/`、`.release-tools/{install,accept}-900022.sh` |
| 2026-12-10 | Qoder | 代码审查 + 重打 | 审查发现 status 权限链（🔴）与 Wayland claim（🟡）并已修复重打；`900018`（含两处 bug 的旧代码包）已作废删除 | `oink_0.4.0-build900019_amd64.deb`（sha256 `4e09520dea…1c9659`，commit `3f13e3f`；已被 900020 取代） |
| 2026-12-10 | Qoder | 装机实测 + `wayland_only` 修复 | 900019 安装后实测：X11 会话被误报 Wayland（LightDM auth 0700 用户态不可读）；`1e530ba` 修复并升号 900020，`900019` 作废 | `oink_0.4.0-build900020_amd64.deb`（sha256 `98464f22…3e35d`，commit `c6c6150`；已被 900021 取代） |
| 2026-12-10 | Qoder | 注销交接实测 + closing 会话修复 | 900020 实测：两次注销后 greeter 期间 worker 不启动、journal 无记录；根因 logind 会话卡 `State=closing`（geoclue/printer applet 残留）被误判人类会话；`b0d4bf6` 修复排除 closing，`900019`/`900020` 均作废 | `oink_0.4.0-build900021_amd64.deb`（sha256 `cbe37887…fd972c`，commit `7d94e1e`；已被 900022 取代） |
| 2026-12-11 | Qoder | greeter 实测 + root 会话总线隔离 | 900021 实测：greeter 键鼠成功、登录交接、release 均通过；发现 worker 经 X11 autolaunch 拉起 root 会话总线并激活 at-spi/gvfs/portal（屏保以 root 激活）；`f23c53e` 禁用 worker 会话总线，accept 增加 cgroup 审计 | `oink_0.4.0-build900022_amd64.deb`（30.4MB，sha256 `3493b9fd80312de7dcd67b56ffc30300933db15f2cbeb4ec0f95d1d4c16dac92`，commit `957722d`，tree `3e6b3e81…97294b`） |
| 2026-12-11 | 用户执行 / Qoder 收口 | 900022 全量真机验收：greeter×2 → 登录交接 → 冷启动 → worker fd 红线 → 释放 | 全部通过（purge 未执行，按需）；`f23c53e` 修复确认（root 总线噪声零输出、cgroup 干净） | 验收记录与脚本 `accept-900022.sh`/`audit-worker-fd.sh`；本行随文档提交 |
