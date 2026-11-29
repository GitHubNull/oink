# Linux 登录前（pre-login）键鼠共享设计评审（T7b）

2026-11-29 · 状态：**待评审**（本轮只出设计，不写实现）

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
- **X server 连续性**：MDM（本机 Cinnamon 栈）/LightDM 的 greeter 与用户会话**复用同一 X server**
  （登录后 greeter 退出、用户会话在同一 display 上继续），登录前后的 X 连接无需跨 server 迁移。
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

- 单元：`/usr/lib/systemd/system/oink-prelogin.service`，`After=display-manager.service`，
  `Type=simple`，以 root 运行一个**监督者**（`oink-backend --prelogin-supervise`，新增模式）。
- 打包：`.deb` 附带单元文件 + `postinst` 里 `systemctl daemon-reload`（**不**默认 enable——
  认领动作发生时才 enable，见 §3.3）；`postrm` 对应清理。
- 监督者职责：轮询/事件驱动地判断「greeter 在前台」→ 拉起/停止 prelogin worker；自身不含
  网络/协议逻辑（薄监督，厚逻辑在 worker 的可测试代码里）。

### 3.2 显示管理器 X 会话接入

| DM | X server | XAUTHORITY 典型位置 |
| --- | --- | --- |
| MDM（本机） | `:0`，root 所有 | `/var/run/mdm/…`（x11vnc 先例路径；实施时以 `ps` 实测为准） |
| LightDM | `:0` | `/var/run/lightdm/root/:0` |
| GDM3 | `:0`（Xorg 模式） | `/run/user/<gdm-uid>/gdm/Xauthority` 或 `/var/lib/gdm3/.Xauthority` |

发现策略：解析 `ps` 中 Xorg 命令行（display 号 + `-auth` 参数）为权威来源（x11vnc 的做法），
按 DM 特化路径做兜底。拿到 display+auth 后以 `XAUTHORITY=<file> DISPLAY=<dpy>` 启动 worker。
Wayland-only DM（无 Xorg 进程）→ 服务安静待命（登记为平台限制）。

### 3.3 机器级身份与所有权互斥（对照 winsvc 语义）

- 存储根：`/var/lib/oink/`（root:root 0755；内部 `identity/` 0700）：
  - `identity/device.key`、组状态、路由记录快照——由**当前认领用户**的用户会话 oink 导出
    （复用 `prelogin.rs` 的导出触发点），经监督者的受控通道写入；**root 永不写用户目录**，
    快照单向（用户 → 机器），work 目录不回拷。
- 认领（claim）：用户在设置里打开「登录前也可用」→ 走 `MachineLayer::claim` →
  弹一次 polkit 授权（`pkexec`/polkit action `com.hachiwii.oink.prelogin-claim`）→
  root 侧把该用户的身份快照收入 `/var/lib/oink/identity/` 并记录 owner uid，enable 服务。
  对照 Windows 的「HKLM 认领 + 管理员批准一次」。
- 释放（release）：owner 自己可释放（无需再次提权？——评审点 A：写 `/var/lib/oink` 需要 root，
  release 也应走 polkit，但策略允许 owner uid 无确认通过）。
- 互斥：`MachineLayer` 状态合成已有两层模型；运行期互斥 = 监督者只在「无用户会话」时运行
  worker（logind `Session` 列表 / utmp 观察），用户 oink 起来即停 worker——同一时刻只有一个
  oink 身份在线，与 Windows 的监督语义一致。
- 用户目录保护：worker 的 HOME 指向 `/var/lib/oink/work/`（root 拥有），数据目录、日志全部
  落在机器根下；`XDG_*` 显式指到 work 下，杜绝任何对用户 home 的写。

### 3.4 prelogin worker

`oink-backend --prelogin`（Linux 臂）：复用 `Profile::Prelogin` 语义——无 IPC、无 tray、无 UI；
输入捕获/注入走现有 X11 后端（XTEST + XI2 观察在 greeter 的 X server 上同样成立）；网络/配对
用机器身份快照。与 Windows worker 的差异仅在平台后端选择。

### 3.5 与 T7（autoUnlock）联动

登录界面输入密码 = typing 通道在 greeter X server 上的复用：`--prelogin` worker 收到
「自动解锁本机」请求时，用 T7 的代输状态机对 greeter 的密码框代输。凭证仍在用户 keyring
（登录前不可用！）——评审点 B：pre-login 解锁需要凭证在机器层可用，这与「凭证只在用户
keyring」冲突。Windows 的答案是 credential provider + 服务侧 DPAPI machine store。Linux v1
建议：**pre-login 不做密码代输**（greeter 密码由物理/远程键盘手动输入——键鼠共享本身已可用，
这正是本任务的核心价值），代输留给 T7 的会话内场景。文档明确该边界。

## 4. 威胁模型

| 威胁 | 缓解 |
| --- | --- |
| root 服务被利用面 | 监督者极薄（进程管理 + X 发现）；协议栈在 worker；worker 不监听本机非认证 IPC |
| 机器身份被未授权认领 | polkit 交互授权一次；owner uid 记录在 root-only 文件 |
| 用户数据被 root 写 | 单向快照、work 目录独立、代码评审红线（对照 winsvc DACL 语义） |
| greeter 注入风险 | XTEST 注入与现有远程输入同权；配对/加密链路不变（Noise 握手 + 组成员） |
| 快照陈旧/回滚 | 导出带 generation（`prelogin.rs` 的 `Exported` 去重已有）；worker 启动校验快照代际 |
| 服务残留 | `.deb` postrm purge 清理 `/var/lib/oink` 与单元（卸载引导页 T6 提示该路径需 sudo） |

## 5. 验收（实现轮执行）

1. MDM 登录界面真机验收：对端 → 本机 greeter 键鼠可用（双向中的反向死局解除）。
2. 交接互斥：登录瞬间 worker 退出、用户 oink 接管；注销回 greeter worker 复起；无双实例。
3. 认领/释放：polkit 弹窗一次；非 owner 用户看不到「已启用」；release 后服务停用。
4. 红线复查：root 进程打开文件列表无用户 home 路径（`/proc/<pid>/fd` 审计脚本）。
5. 与 T7 边界：greeter 密码手动输入路径可用（远程键盘直通）。

## 6. 风险与开放问题

- **DM 多样性**：MDM/LightDM/GDM 的 auth 路径与 X 复用行为差异需要真机矩阵（本机只有 MDM；
  LightDM/GDM 登记为「按发现策略实现，未经真机」）。
- **评审点 A**：release 是否免确认（owner uid 匹配时 polkit `allow_active=yes` 策略）。
- **评审点 B**：pre-login 密码代输明确不做（§3.5），若未来要做需要机器层凭证存储的独立评审。
- 工作量预估：监督者 + worker Linux 臂 + polkit + 打包 ≈ 一个独立阶段（对照 winsvc prelogin 的规模），
  建议排在 T7 之后单独立项。
