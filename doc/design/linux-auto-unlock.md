# Linux autoUnlock / syncUnlock 设计评审（T7）

2026-11-29 · 状态：**待评审**（本轮只出设计，不写实现）

## 1. 背景与目标

`autoUnlock`（自动解锁本机）与 `syncUnlock`（同步解锁其它设备）当前在 Linux 上是 stub：
`crates/oink-agent/src/auto_unlock/mod.rs` 的 `platform_status()` 恒 `Ok(false)`、`platform_save()`
恒 `Err("此系统不支持自动解锁")`，设置行以 `not: 'linux'` 隐藏（`apps/oink/src/settings/schema.tsx:71-74`）。

目标：在 Linux（X11，Cinnamon 优先）上兑现与 macOS 相同的语义——

- 用户在设置里输入一次登录密码，加密存入系统凭证库；
- 本机锁屏时，从其它设备移入指针 / 收到同步解锁请求 → 自动代输密码解锁；
- 本机用户手动解锁后，向开启「自动解锁本机」的对端扇出同步解锁（sync 方向平台无关，
  `auto_unlock/sync.rs` 已通用，只缺本机两臂：凭证存储 + 代输）。

非目标：Wayland 会话；无 Secret Service 的最小系统上的降级存储（宁可不可用）。

## 2. 现状资产盘点（已核实）

| 能力 | 现状 | 位置 |
| --- | --- | --- |
| 凭证类型卫生 | `Password` 已 redacted Debug + zeroize Drop + 反序列化不回显 | `auto_unlock/mod.rs:18-43` |
| 锁屏检测（Linux） | **已实现**：logind `LockedHint` → Cinnamon ScreenSaver → XScreenSaver 三级只读观察；未知绝不当作解锁 | `crates/oink-input/src/linux/session.rs`、`linux/mod.rs:245` |
| D-Bus 客户端 | `dbus = "0.9"`（blocking）已在依赖树并在锁屏检测中使用；系统/会话总线槽位缓存 + 失败退避 30s | `oink-input/Cargo.toml:21`、`linux/session.rs:19-53` |
| 键鼠注入 | XTEST 注入通道（`InjectEvent`）已承载全部远程输入；锁屏代输可走同一注入后端 | `crates/oink-input/src/linux/inject*` |
| 尝试编排 | `attempt()` 的准入、互斥、失败落盘（`auto-unlock-failure.json`）、诊断计数全部平台无关 | `auto_unlock/mod.rs:147-177` |
| 平台契约 | 四个函数：`platform_status/save/disable/attempt`（+`platform_failure/clears_failure` Windows 专属） | `auto_unlock/mod.rs:210-302` |
| 设置面 | schema 行已存在，`not: 'linux'` 摘除即可显示；`AutoUnlockControl` 组件平台无关（密码输入/保存/禁用/失败提示） | `schema.tsx:71-74`、`settings/AutoUnlockControl.tsx` |

macOS 的语义参照：`macos.rs` 把密码存进 Keychain（kSecClassGenericPassword），`attempt` 经输入线程
`LocalUnlock` 作业在锁屏 UI 上代输；失败分类 `IncorrectPassword/LoginUiNotReady/Unknown`。

## 3. 方案

### 3.1 凭证存储：Secret Service（org.freedesktop.secrets），复用 `dbus 0.9`

选型对比：

| 方案 | 评价 |
| --- | --- |
| **Secret Service over `dbus 0.9`（推荐）** | 树内已有 dbus 依赖与连接管理先例；GNOME Keyring / KWallet（kwallet 6 起）/ Cinnamon 桌面均提供该服务；密钥环随登录解锁、落盘加密（login keyring 用登录密码加密）——满足「密码加密储存在本地」且不引入新的外部依赖 |
| `keyring`/`secret-service` crate（zbus 栈） | API 更顺手，但引入 zbus 全异步栈（几十个新 crate）只为四个调用，不值 |
| 自存文件 + 机器密钥加密 | 密钥与密文同机同用户，只是混淆；违背「凭证永不落明文」精神，否决 |

调用序列（全部在会话总线）：

1. `org.freedesktop.secrets` → `/org/freedesktop/secrets`：`OpenSession("plain")`（传输加密对同机
   D-Bus 无实际收益，`plain` 是 gnome-keyring 通用路径；评审点：是否值得实现 `dh-ietf1024-sha256-aes128-cbc-pkcs7`）。
2. 保存：`SearchItems({app:"oink", kind:"login-password"})` → 存在则 `SetSecret`，否则在默认集合
   （`"default"` alias）`CreateItem`，属性 `{app:"oink", kind:"login-password"}`，label `Oink 登录密码`，
   secret = UTF-8 密码字节。
3. 读取（仅 attempt 瞬间）：`SearchItems` → `Unlock`（如 locked）→ `GetSecret` → 立即包进 `Password`
   （zeroize 语义沿用）。
4. 禁用：`SearchItems` → `Delete`。

失败映射：服务不存在（`org.freedesktop.DBus.Error.ServiceUnknown`）→ 设置行报错「系统没有可用的
密钥环服务」，**不降级**；用户取消 keyring 解锁弹窗 → `Unknown`。

评审点 A：gnome-keyring 在未解锁状态下 `GetSecret` 会弹出系统解锁框——autoUnlock 的触发场景恰是
锁屏，keyring 若随登录解锁则此刻已解锁（锁屏≠登出），语义成立；但「开机后从未登录解锁过 keyring」
的边缘（auto-login 用户）会弹框，需要在真机验收里覆盖（自动登录场景 keyring 通常以空密码创建，不弹框）。

### 3.2 代输（typing 臂）：XTEST 复用 + 锁屏 UI 状态机

macOS 的 `typing.rs` 全文 `cfg(macos)`，但其状态机骨架可移植。Linux 臂（`auto_unlock/linux.rs` 新增，
`typing` 复用其通用部分或新增 `typing_linux`）：

1. 前置检查（全部已有）：`platform_status()==Ok(true)`、`session_locked()==Some(true)`（三级观察链）。
2. 唤醒锁屏 UI：注入一次无害按键（如 `Shift_L` 按下/抬起）——Cinnamon screensaver 由任意键唤起密码框，
   密码框默认聚焦。
3. 等待密码框就绪：无可靠的可编程信号（AT-SPI 查询焦点是可选增强，v1 不做）——固定时序：
   唤醒后 300ms 起步，代输前用 `session_locked()` 仍为 `Some(true)` 复核。
4. 代输：逐字符 XTEST。ASCII 走 keysym 映射（已有注入的文本通道若支持任意 Unicode 则直接复用；
   评审点 B：现有 `InjectEvent` 键盘通道对非 ASCII（中文密码）的覆盖——XTEST 需要临时 keysym 重映射
   （XChangeKeyboardMapping 一个空槽位），macOS 用 CGEventKeyboardSetUnicodeString 无此问题。
   v1 范围：**仅支持 ASCII 密码**，非 ASCII 在保存时拒绝并明示（与 Windows Hello-only 类似的显式失败），
   还是 v1 就实现临时 keysym 槽？——倾向前者：先把主路径做扎实，非 ASCII 报 `Unknown`→新枚举
   `UnsupportedPassword`（appended-only，需走协议兼容流程；或复用 `Unknown` 不加枚举）。
5. 回车提交；`session_locked()` 轮询至多 ~3s：
   - 变 `Some(false)` → 成功，`clear_failure`；
   - 仍 `Some(true)` → `IncorrectPassword`（锁屏 UI 抖动/慢时可能误判——重试一次后再定）；
   - `None` → `Unknown`。

安全红线（沿用 macOS 注释口径）：密码只存在于 `Password` 值与 XTEST 注入的瞬时调用里；不进日志、
不进诊断、不进崩溃报告；失败只落静态枚举（`auto-unlock-failure.json` 机制已通用）。

### 3.3 平台接线

- `auto_unlock/linux.rs` 新增：`platform_status`（Secret Service 里能否搜到条目）、`platform_save`、
  `platform_disable`、`platform_attempt`（上述状态机）。
- `mod.rs` 四个 `cfg(not(any(windows, macos)))` stub 改为 `cfg(target_os = "linux")` 转发 + 保留
  其余平台的 stub。
- `platform_failure/clears_failure`：Linux 走 `auto-unlock-failure.json`（非 Windows 分支已如此）。
- 设置面：`schema.tsx:71,74` 两行摘除 `not: 'linux'`；`FailureKind` 复用现有枚举。
- 依赖：`oink-agent` 增加 `dbus = "0.9"`（锁内已有，零新增外部依赖）。

### 3.4 syncUnlock

- 扇出（本机解锁 → 通知对端）：`local_unlock_edge` 依赖「用户解锁边沿」事件——macOS 由会话观察者
  喂入；Linux 需要同一个观察链的**边沿检测**（`session_locked()` 轮询已存在于输入线程的观察循环，
  确认它是否在解锁边沿调用 `local_unlock_edge`——若未接，接线是一行级别的挂点）。
- 接收（对端请求 → 本机解锁）：走 `attempt()`，平台无关。

## 4. 威胁模型与卫生

| 威胁 | 缓解 |
| --- | --- |
| 密码落盘明文 | 只经 Secret Service；进程内 `Password` zeroize；失败文件只存枚举 |
| 密码进日志/诊断 | 沿用现有 redacted 类型与「只落静态原因」纪律；Linux 臂 code review 专项核查 |
| 恶意进程读 keyring 条目 | Secret Service 的 ACL 以应用为单位很弱（同用户进程理论上可取）——与 macOS Keychain 的
  per-app ACL 相比是**已知的平台弱项**，在设置描述里不额外承诺；评审点 C：是否接受（Windows 用
  DPAPI per-user，同等弱度，先例可接受） |
| 代输注入被其它窗口抢焦 | 代输前 `session_locked` 复核 + 失败即停（不循环重试轰炸）；锁屏 UI 是 grabbed 会话，
  普通窗口抢不到 XTEST 目标 |
| 暴力尝试放大 | `OPERATION` 互斥 + 每次触发单次尝试，无重试循环（沿用 `attempt()` 语义） |

## 5. 验收（实现轮执行）

1. 单测：Secret Service 调用的协议编解码（mock 总线）、typing 状态机纯逻辑、非 ASCII 拒绝路径。
2. 原生探针：私有 Xephyr + 假锁屏窗口的代输回归（不触碰真会话，红线不变）。
3. 真机（用户）：Cinnamon 锁屏 → 对端移入指针自动解锁；错误密码 → 设置行显示「密码不正确」；
   keyring 锁定时保存/读取行为；syncUnlock 双向。
4. 结构级检查：崩溃包/日志/诊断中 grep 不到密码字段（沿用现有 scrub 测试模式）。

## 6. 工作量与风险

- 新增 `auto_unlock/linux.rs` ≈ 300–400 行 + typing 臂 ≈ 150 行 + 测试；无新外部依赖。
- 最大风险是锁屏 UI 时序（无就绪信号，靠固定延迟 + 状态复核）与 keyring 未解锁弹框边缘（§3.1 评审点 A）。
- 建议实施顺序：存储臂先行（可独立单测/真机验证保存-读取-禁用），typing 臂随后，最后摘 schema 门。
