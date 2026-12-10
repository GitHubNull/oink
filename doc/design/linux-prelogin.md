# Linux 登录前（pre-login）键鼠共享设计

2026-11-29 评审 · 2026-12-10 实施 · 2026-12-11 真机验收 · 状态：**已实施并验收**（分支 `feat/linux-prelogin`；LightDM 登录界面真机验收全部通过，仅 purge 按需未执行）

## 1. 背景与目标

Linux oink 是纯用户会话应用：XDG autostart 在登录后才拉起，登录界面（显示管理器的 X 会话）里
没有任何 oink 进程。后果：「对端已登录 → 本机在登录界面」方向可用（对端操作本机），反向
「本机已登录 → 对端在登录界面」与「双端都在登录界面」是死局（用户 2026-11-29 实感提出）。

Windows 已有完整 pre-login 架构（`crates/oink-winsvc/src/platform/prelogin.rs` +
`docs/design/winsvc.md`「登录前后台」，后者在上游仓库）：SYSTEM 服务登录前监督
`oink.exe --prelogin`，机器级身份（HKLM 认领 + `%ProgramData%` 保护快照，管理员批准一次）。

目标：Linux 等价物——登录界面里键鼠共享可用、机器级身份一次认领、与用户会话 oink 互斥交接。

非目标（与交接一致）：Wayland 显示管理器；无 root 方案的幻想（登录界面的 X server 属于 root/DM，
不拿特权没有任何合规通路）。

## 2. 可行性证据（交接已证 + 本机核实）

- **先例**：`x11vnc -auth /var/run/mdm/…` 以 root 挂显示管理器 X server 实现登录界面远程键鼠是
  成熟做法；X 协议层面对「root 客户端连 DM 的 X server」没有任何特殊限制，普通 X11 客户端即可。
- **X server 生命周期**：由显示管理器管理，监督者不依赖其连续性——LightDM 实测注销后会为
  greeter 新起 Xorg（`:0`，pid 变化），1.5s 轮询会重新发现 display/auth 并拉起 worker。
- **本机栈**：Linux Mint Cinnamon = MDM；`systemd` 系统服务在登录前即运行。
- **代码锚点已存在**：
  - `oink-autostart` 的两层模型：`MachineLayer` trait（`status/claim/release`）+ 用户层，
    macOS 用 `NoMachineLayer`，Linux 当前同样无机器层——**接口就是为这个设计预留的**。
  - `oink-agent/src/prelogin.rs`：Windows 的快照导出/预登录 Node（`Profile::Prelogin`，无 IPC/tray/UI）
    骨架，导出触发点（组变更/设置编辑/正常退出）平台无关。

## 3. 方案总览

```
┌─ systemd 系统服务 oink-prelogin.service（root，开机即起）──────────┐
│  1. 发现 DM 的 X server（display + XAUTHORITY）                     │
│  2. 机器身份已认领 && 当前无人登录 → 启动 `oink-backend --prelogin`  │
│  3. 用户会话出现 → 停止 prelogin 实例（所有权交接）                  │
│  4. 会话结束回到 greeter → 重新启动 prelogin 实例                    │
└──────────────────────────────────────────────────────────────────┘
用户会话内：现有 XDG autostart 用户 oink（不变）
```

### 3.1 systemd 系统服务

- 单元：`/usr/lib/systemd/system/oink-prelogin.service`（`packaging/linux/oink-prelogin.service`），
  `After=display-manager.service`、`Wants=display-manager.service`、`WantedBy=graphical.target`、
  `Type=simple`，以 root 运行**薄监督者** `/opt/oink/oink-backend --prelogin-supervise`。
- 沙箱：`ProtectSystem=full`、`ProtectHome=read-only`（保留 `/run/user/<gdm-uid>/gdm/Xauthority`
  可读）、`ProtectKernelTunables/Modules/ControlGroups=true`、`LockPersonality=true`、
  `RestrictRealtime=true`；**禁止 `PrivateTmp=true`**，否则 `/tmp/.X11-unix/X*` 不可达。
- 打包：`.deb` 附带单元 + polkit policy + `postinst/prerm/postrm`；`postinst` 只建
  `/var/lib/oink`（0755）并 `daemon-reload`，**绝不默认 enable**（保留认领跨升级重启）；
  `prerm` 在 remove/deconfigure 时 `disable --now`；`postrm` 在 purge 时删除
  `/var/lib/oink` 与 `/run/oink`。`Recommends: policykit-1`。
- 监督者（`crates/oink-linsvc/src/supervisor.rs`）：1.5s 周期观察 X server / 会话 / 用户后端，
  拉起或 SIGTERM（2.5s 宽限后 SIGKILL）worker；退出或停止后 5s 退避再启；自身零网络/协议逻辑。

### 3.2 显示管理器 X 会话接入

| DM | X server | XAUTHORITY 典型位置 |
| --- | --- | --- |
| LightDM（本机 Mint 21+） | `:0`，root 所有（`-auth /var/run/lightdm/root/:0`，目录 0700 root） | Xorg `-auth` 参数（root 可读） |
| MDM（旧版 Mint） | `:0`，root 所有 | Xorg `-auth` 参数，或 `/var/run/mdm/:0`、`run/mdm/*` |
| GDM3 | `:0`（Xorg 模式） | `/run/user/<gdm-uid>/gdm/Xauthority`、`/var/lib/gdm3/.Xauthority` |

发现策略（`crates/oink-linsvc/src/xserver.rs`）：直接扫 `/proc/<pid>/cmdline` 匹配
`Xorg`/`X`（不 fork `ps`），提取 display（支持 `:N` 或 environ `DISPLAY`）与 `-auth`
（或 environ `XAUTHORITY`），文件须存在非空；再按上表 DM 路径兜底。拿到后以
`XAUTHORITY=<file> DISPLAY=<dpy>` 启动 worker。
Wayland-only DM（无 Xorg 进程但有 gdm/sddm/lightdm/mdm 等进程）：监督者安静待命（不崩溃、不刷错误），
设置页显示「Wayland 登录界面暂不支持登录前键鼠共享」并隐藏「授权」按钮。
注意 `wayland_only()` 由**普通用户权限**的用户后端执行，只能判断「Xorg 进程是否存在」；
LightDM 的 auth 目录是 0700 root，用户态 `discover()` 必然读不到，不能作为 Wayland 判据。

### 3.3 机器级身份与所有权互斥（对照 winsvc 语义）

- 存储根（`crates/oink-linsvc/src/lib.rs` `Layout::system()`）：
  - `/var/lib/oink/state.json`（0644，root）：仅 `{enabled, owner_uid}`，任意用户可读状态，无密钥。
  - `/var/lib/oink/identity/`（0700，root）：`device.key`(32B)、`group-state.json`、
    `settings.json`、`addresses.json`、`detached-screens.json` + `owner.uid`；整目录原子替换
    （`identity.new.<pid>` → `identity.old.<pid>`），拒绝符号链接。
  - `/var/lib/oink/work/`（0700，root）：worker 的 HOME / `XDG_*` 根，每次启动清空并从
    `identity/` 单向重建，**绝不回拷**；日志在 `/var/lib/oink/Logs/`（0700）。
- 通道：`/run/oink/prelogin.sock`（0666，`OPL1` 帧协议），`SO_PEERCRED` 鉴权；
  root 永不读写任何用户 home。
- 认领（claim）：复用设置页「开机自动启动」开关——开启时先注册 XDG 用户登录项，再调
  `pkexec /opt/oink/oink-agent prelogin-claim`（polkit action
  `com.hachiwii.oink.prelogin-claim`，固定 `exec.path` + `exec.argv1`，`auth_admin` 弹窗一次；
  取消返回 126 映射为 Declined）。root 侧校验 euid==0 与 `PKEXEC_UID >= 1000`，写 `state.json`
  并 `systemctl enable --now oink-prelogin.service`；**首个快照由用户后端经 socket 推送**，
  root 不搬运用户文件。
- 释放（release，评审点 A 定稿）：**免二次确认**——owner 在用户后端里关闭开关，用户后端向
  socket 发 `Release` 帧，监督者校验 `SO_PEERCRED` uid == `owner_uid` 后停止 worker、清空
  `identity/`、并 `systemctl disable oink-prelogin.service`（不带 `--now`，避免杀掉自身 cgroup）。
- 互斥（`crates/oink-linsvc/src/session.rs`）：logind `ListSessions` + `Class == "user"`
  （D-Bus 不可达时 utmp 兜底；uid < 1000 与 gdm/lightdm/mdm/sddm/root 不计；
  **`State == "closing"` 的注销残留会话不计**——桌面辅助进程不退导致会话永久 closing 是常态），
  **或**存在非 root `oink-backend` 进程（解析 `/proc/<pid>/status` 的 `Uid:`，排除监督者自己的子进程）
  → 立即停止 worker，保证同一时刻只有一个身份在线。
- 用户目录保护：worker 启动前校验 euid==0、`OINK_PRELOGIN=1`、`DISPLAY`、`XAUTHORITY`，
  `env_clear()` 后仅注入白名单环境变量，`HOME` 与全部 `XDG_*` 指向 `/var/lib/oink/work`。

### 3.4 prelogin worker

`oink-backend --prelogin`（`crates/oink-agent/src/prelogin/worker.rs`）：复用 `Profile::Prelogin`
语义——无 IPC、无 tray、无 UI、无剪贴板；输入捕获/注入走现有 X11 后端（XTEST + XI2），
`mode_switch_in_callback=false`、`capture_reports_key_repeat=true`、`cursor_trail=false`；
SIGTERM/SIGINT 由 `AgentHost` 的 `Termination` 监听优雅停机。
worker 环境显式禁用会话总线（`DBUS_SESSION_BUS_ADDRESS=disable:`、`GTK_A11Y=none`、
`NO_AT_BRIDGE=1`）：否则 libdbus 会经 greeter 的 X11 自动拉起 **root 会话总线**，并由 D-Bus
激活 at-spi/gvfs/xdg portal 全套 root 会话服务（实测事故，`f23c53e` 修复）。

### 3.5 与 T7（autoUnlock）联动（评审点 B 定稿）

**pre-login 明确不做密码代输**：用户凭证只存于用户 keyring（登录前不可用），机器层不引入凭证库。
greeter 密码由共享键盘远程手动输入（本任务核心价值）；自动代输仅限已登录会话内场景。

## 4. 威胁模型

| 威胁 | 缓解 |
| --- | --- |
| root 服务被利用面 | 监督者极薄（进程管理 + X 发现）；协议栈在 worker；worker 不监听本机非认证 IPC |
| 机器身份被未授权认领 | polkit 交互授权一次；owner uid 记录在 root-only 文件 |
| 用户数据被 root 写 | 单向快照、work 目录独立、代码评审红线（对照 winsvc DACL 语义） |
| greeter 注入风险 | XTEST 注入与现有远程输入同权；配对/加密链路不变（Noise 握手 + 组成员） |
| 快照陈旧/回滚 | 导出带 generation（`prelogin.rs` 的 `Exported` 去重已有）；worker 启动校验快照代际 |
| 服务残留 | `.deb` postrm purge 清理 `/var/lib/oink` 与单元（卸载引导页 T6 提示该路径需 sudo） |

## 5. 验收

自动化（已通过）：

- `cargo test -p oink-linsvc -p oink-autostart -p oink-agent --all-targets`：状态机、伪 `/proc`
  Xorg 发现（MDM/LightDM/GDM/Wayland-only）、logind/utmp 分类、非 root 后端互斥（root 拥有二进制
  不误判）、wire 帧校验、快照原子替换、supervisor 端到端（认领→推送→拉起→登录 SIGTERM 回收→
  回 greeter 复起→Release 停机并停用单元，隔离 `UnitControl` 不触宿主机 systemd）。
- `cargo clippy -p oink-linsvc -p oink-autostart -p oink-agent -p oink-ui --all-targets -- -D warnings`：零告警。
- `python3 packaging/tests/test_linux_deb.py`（15 项）：布局/权限/`postinst` 禁 enable 红线/
  `dpkg-deb` 实包字段/`systemd-analyze verify`（含坏单元拒绝）。

真机（2026-12-11 用户按 `doc/handover/2026-12-10-linux-prelogin-handoff.md` 脚本执行，1–4 通过，
purge 未执行）：

1. LightDM 登录界面真机验收：注销与冷启动两种入口下，对端 → 本机 greeter 键鼠均可用
   （反向死局解除），greeter 密码远程手动输入。
2. 交接互斥：登录瞬间 worker 退出、用户 oink 接管；注销回 greeter worker 复起；无双实例。
3. 认领/释放：polkit 弹窗一次；非 owner 用户看到 `other_user`；release 免确认且服务停用。
4. 红线复查：`/proc/<supervisor|worker pid>/fd` 无 `/home/` 路径（worker 侧经
   `.release-tools/audit-worker-fd.sh` 取样 34 份、零命中）。
5. deb 安装 → 认领 → 关闭开关 → `sudo dpkg --purge oink` 全流程（purge 可选，未执行）。

## 6. 平台限制与登记缺口

- **DM 覆盖**：通用 `/proc` Xorg 发现 + MDM/LightDM/GDM 兜底均已实现；真机环境为
  LightDM（Linux Mint Cinnamon，`/usr/lib/xorg/Xorg :0 -auth /var/run/lightdm/root/:0`），
  MDM/GDM 路径登记为「已实现，未经真机验证」。
- **Wayland-only DM**：不支持（登记为平台限制）；监督者安静待命，设置页提示并不提供授权入口。
- **pre-login 密码代输**：已决策移除/不做（§3.5），未来若做需机器层凭证存储的独立安全评审。
