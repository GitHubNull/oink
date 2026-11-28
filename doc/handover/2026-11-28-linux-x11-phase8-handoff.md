# Linux X11 阶段 8 交接 · 阶段 7 实施完成与打包前登记（第十三轮）

## 0. 一句话状态

**阶段 7（协议、设置与桌面配套）W1–W8 全部实现并逐波本地提交：Unknown 解码门、InputTransform Linux 槽全链、XDG 登录项、崩溃信号数值胶囊、本地 .deb 更新、设置面收尾、Win→Linux 拖拽虚影、C4 出向仪器化。** 全部门禁绿（全量 workspace 测试 10 failed ⊆ 登记基线 12，W1 顺带修复 2 条，零新增）。**未推送**；阶段 8（打包/安装态）未开始；C4 待用户按 §4 流程复测一次。

## 1. 仓库、环境与 git 状态

- 仓库：`/home/wgh/dev/cross_platform_app/oink`，分支 `main`，工作区干净；未创建任何 tag/release。
- 远端：`origin` = `git@github.com:GitHubNull/oink`（**公开仓库**，commit 内容勿写入内网地址/主机名/凭证）。本地领先 `origin/main`（`6827051`）**14 个提交**，推送须用户当次明确授权。
- 基线环境：Linux Mint（Cinnamon，X11，真实会话 `DISPLAY=:0`）；私有 Xephyr 供探针；bounded = `systemd-run --user --scope -p MemoryMax=4G -p CPUQuota=200% -p TasksMax=1024`（全量 cargo test **不加** bounded）。
- 登记失败基线：`.release-tools/linux-probes/phase5-gate-2026-11-21/w7/gates/failed-names.txt`（12 条；其中两条 echo marker 已被 W1 修复，现行期望 = 10 条）。

## 2. 阶段 7 提交总表（`3950fc1..HEAD`，全部本地）

| commit | 波次 | 内容 |
|---|---|---|
| `286877e` | W1 前置 | dedupe 测试抽为子文件 |
| `50c8188` | W1 | Unknown 解码门排除 Unknown==Unknown；`MARKER_LINUX`（application/x-oink-clip）全链 |
| `e9ca837` | W2 前置 | input_transform 测试抽拆 |
| `866234b` | W2 | InputTransform linux 槽（wire key 4 appended-optional）、routing `Os::Linux`、`KeySupport.linux`、前端 targetOs 槽位编辑；compatibility.py 两处 0.2.0 系陈旧期望修复（附证据注释） |
| `cd00dde` | W3 前置 | autostart 测试抽拆 |
| `bccd715` | W3 | XDG autostart desktop entry（`--autostart` respawn 链复用、磁盘回读 status、packaged 门槛） |
| `f744afc` | W4 前置 | capsule 测试抽拆 |
| `19823f3` | W4 | Linux 致命信号数值胶囊（无锁 handler、SA_RESETHAND、OsVersionClass::Linux=4）；telemetry `Platform` 闭枚举**本轮刻意不加 Linux** |
| `1861855` | W5 | 本地 .deb 更新（dpkg-deb 只读校验、X-Oink-Build 必需、xdg-open 交系统安装器、无在线 feed） |
| `a87ab71` | W6 | 设置面：autoUnlock/syncUnlock 对 linux 隐藏，sectionsFor('linux') 快照 |
| `5de7d12` | 测试基建 | native harness 子进程 PDEATHSIG（harness 被 SIGKILL 时 Xephyr 等不再孤儿化，实测随死） |
| `23e6433` | W7 | Win→Linux 拖拽虚影（depth-32 ARGB ghost、跟随/换图/单点销毁、穿透命中测试、无 visual 降级） |
| `a5bcd0a` | W8 | C4 出向仪器化（`linux/dnd/trace.rs` 纯数值轨迹 kind 10–18 + agent 白名单 `x11_dnd_numeric_field`） |

## 3. 阶段 8 登记事项（打包时必须处理）

1. **`X-Oink-Build` / `X-Oink-Source-Tree`**：.deb control 必须写入 `X-Oink-Build: <构建号>`（`local_deb.rs` 校验缺失即 CorruptPackage，拒绝安装）；建议同时写 `X-Oink-Source-Tree` 便于溯源。
2. **D1 安装态复核**：Nemo 注册门（`6827051`）与 autostart `packaged()` 门槛都依赖「`oink` 二进制 + 同级 `installed.json`」；打包布局必须满足，安装后复核自动注册与登录项真实生效。
3. **telemetry `Platform` 枚举**：闭枚举仍无 Linux（避免 schema 扰动，W4 决策）；`OsVersionClass::Linux`（byte82=4）已上线，旧端拒识方向安全。后续若要 Platform::Linux 须走 schema 流程。
4. **DiagOs 登记**：`crates/oink-agent/src/diagnostics/wire_values.rs:273-275` —— 冻结的 DiagOs 枚举无 Linux，诊断导出中 Linux 报 `Other`（注释已写明）；改枚举属协议变更，阶段 8 不动。
5. **虚影退化口径**：无 depth-32 TrueColor visual 的 X 服务器（极少见）与无效/超限 DragImage 均降级为无影拖拽，仅发纯数值 `oink_dnd_x11` 事件（kind 1–4）；无合成器环境下 override-redirect ARGB 窗由 X 服务器直接合成，实测 Xephyr 24-bit（含 32 位 visual）正常。
6. **架构口径**：.deb `Architecture` 按 `std::env::consts::ARCH`（amd64/arm64）；非 dpkg 系发行版报「缺 dpkg-deb」明确错误，不误判包损坏。

## 4. C4 复测流程（需用户操作一次）

目的：判别 Linux→Windows 浏览器拖拽的 XdndEnter 是否到达过 Linux catcher（此前诊断窗口内只有 Nemo 文件拖拽，无浏览器源记录）。

1. 双方在线，打开设置→诊断开关（诊断记录开启）。
2. 从 Linux 浏览器（Chromium/Firefox 各试一次更佳）拖一段文字/链接到屏幕边缘，尝试移交给 Windows；无论成功与否都做下一步。
3. 导出诊断包（设置→诊断→导出），解出 `merged.ndjson`。
4. 检索 `"oink_dnd_x11"` 行（时间戳为 UTC，本机 +8 换算）：
   - `kind=15`（probe）应有：证明探测窗在边缘就位；
   - `kind=10`（enter，含 version/types/kind_mask）：**有** = 浏览器源到过 catcher，问题在后续链路；**无** = 浏览器 XDND 源从未 enter（坐实此前判定，转平台限制定性）；
   - `kind=14`（capture，含 result/reps/bytes/elapsed_us）、`kind=11/12/13`（leave/drop/finish）按实际路径出现；
   - `kind=1–4` 为拖拽虚影事件（本机作为源时）。
5. 把 ndjson 中 `oink_dnd_x11` 行交给代理定性（纯数值、无正文，可直接粘贴）。

## 5. 真会话复测清单（用户按需）

| 项 | 操作 | 期望 |
|---|---|---|
| 键映射双向 | 设置→输入映射，分别连 Win/mac 对端编辑槽位 | 单对端自动选槽；多对端出 Segmented；Linux 目标无 Mac Command 预设 |
| 登录项 | 设置→通用→开机启动 开/关 | `~/.config/autostart/oink.desktop` 出现/消失，重登生效（调试栈按设计不注册，需安装态；调试栈拒绝注册与状态查询已于 11-28 晚活测，见 §8） |
| .deb 安装 | 设置→升级→拖入阶段 8 产物 .deb | 校验通过→「打开系统安装器并退出 Oink」；坏包/降级/缺 X-Oink-Build 明确拒绝（stage 校验链已用真实 dpkg-deb 活测，见 §8） |
| 虚影目视 | Win11 拖文件/文本到本机（本机为源反向也试） | 本机作为源拖出时指针旁有缩略虚影跟随，落点/取消后消失 |
| C4 取证 | 按 §4 | `oink_dnd_x11` 数值行 |

## 6. 环境坑与排障实证（本轮新增）

- **depth-32 子窗 BadMatch**：depth-32 窗口建在 depth-24 根下会继承 CopyFromParent 边框 pixmap（深度不匹配），即使 border width=0 服务器也以 BadMatch 拒绝，且 `None` 不是合法 border pixmap；必须 `border_pixel=0 + CWBorderPixel`（x11_dl 常量 CWBorderPixmap=0x4 / CWBorderPixel=0x8）。XCreateWindow 异步失败仍返回非 0 id，benign error handler 会吞错——「日志说建了窗但 xwininfo 查不到」即此形态。
- **xdpyinfo 深度行多空格**：`depth:    32 planes` 多个空格，`grep "depth: 32"`（单空格）永远不匹配；24-bit Xephyr 实际带 16 个 depth-32 TrueColor visual，`-screen WxHxD` 后缀无意义（镜像宿主）。
- **harness 孤儿化**：`linux-native-test.py` 子进程全部 `start_new_session`，harness 被工具超时 SIGKILL 时 finally 不跑 → Xephyr 残留用户桌面。已修（`5de7d12` PDEATHSIG），但**每次原生测试后仍应 pgrep -x Xephyr 核实零残留**。
- **探针生命周期**：phase7 虚影探针在拖拽结束后继续服役（供拆除断言），仅 quit/stdin EOF 退出；别沿用 phase5 的 ended 即退模式。
- **XInitThreads 竞态**：探针 main 里 XTest 连接可能先于拖拽线程的 Conn::open，XInitThreads 必须在进程首个 Xlib 调用前完成。
- **原生套件负载敏感**：全量 cargo test 刚结束（系统高负载）立刻跑阶段 5 DnD 套件，曾 5/8 挂在角色 GTK press 未注册（raw_down=1 但 press=0，XDND 尚未开始）；系统空闲后同一二进制 A/B/A 三轮全绿，与产品代码无关。原生套件请在低负载下运行，失败先看是否紧跟重负载。
- **全量 cargo test 不可裹限额**：clippy 用 bounded（4G/200%/1024），但全量 `cargo test --workspace` 必须不加限额——本轮误与 clippy 同裹一个 scope，编译期被 systemd-oomd SIGTERM（exit 143「已终止」）。

## 7. 红线复述

不 sudo、不装系统包、不改 CI、不 tag/Release；push/合并须用户当次明确授权；不记录正文/按键/音频/凭证（诊断仅结构化数值）；严禁向 `DISPLAY=:0` 注入合成键鼠（探针走私有 Xephyr）；破坏性操作须用户点名；原生测试跑完收尸（pgrep -x Xephyr 核实）；全量 cargo test 不加 bounded；交付构建顺序 `npm run build` → `cargo build -p oink-ui --features custom-protocol --bin oink` → `cargo build -p oink-agent --bins`，live 验证前逐二进制核对 mtime。

## 8. 2026-11-28 晚自测波（代理可及项全做，用户物理项见 §4/§5）

交付构建 BUILD_OK（npm build → custom-protocol UI 19:19:54 → agent bins 19:20:46）；`oink-agent run` 实栈（:0）起后对端 sz_win11（0.3.5 build 900001，protocol_baseline 1）秒连。sz_win11 侧由 Qoder peer 会话配合执行（工作区 E:\devs\cross_plamform_app\oink）。

- **剪贴板双向回环 3/3（跨版本实链）**：Win SET a1 19:22:45.354 → Linux xclip 读到；Linux SET b1 19:22:58 → Win GOT 19:23:00.436；b2 19:23:13 → GOT 19:23:15.488；a3 19:23:15.491 → Linux 19:23:16 读到；b3 19:23:19 → GOT 19:23:20.499。双向时延 1.5–2.5 s（轮询粒度 5 s 内），无回声/无令牌拍打（W1 MARKER_LINUX 抑制自写回环生效）。本机→对端与对端→本机均通，旧端（无 wire key 4）与新端互通正常。
- **C4 仪器化端到端**：探针加 `OINK_DND_TRACE_STDERR` 环境门（默认关闭，不影响解析 stdout 的既有场景）；新场景 `build-support/linux_dnd_trace_scenarios.py`（catcher-trace）在私有 Xephyr 用真实 GTK XDND 源跑通：kind 序列 **[15,10,14,12,13,16]**（probe→enter→capture→drop→finish→unprobe）顺序正确，trace 行零正文/atom 名/类型串泄漏。用户在真会话复测（§4）时同链事件必落 merged.ndjson。
- **虚影像素级验证**：双色测试图（左红右蓝 8×8→24×24）经 PNG→预乘 BGRA→depth-32 窗口，xwd 落盘两帧（映射原位/移动后）目视正确——无 R/B 通道翻转、无步长错乱、移动后内容保持。
- **autostart 活测（只读+拒绝路径）**：`launch_at_login_status` 返回 `state=unavailable / problem=main_app_required / prelogin=unsupported`（如实上报）；`set_launch_at_login(true)` 被 `invalid_state` 拒绝且 `~/.config/autostart/oink.desktop` 零写盘（调试栈 packaged() 门按设计生效）。
- **.deb stage 真实工具活测**：`local_deb.rs` 新增测试用真实 `dpkg-deb --build` 造包跑真 `stage()`——好包字段全对（version/build/arch/source_tree/sha256），错产品 WrongProduct，缺 X-Oink-Build CorruptPackage；dpkg-deb 缺失时优雅跳过。
- **roles 二进制坑（后续代理注意）**：`.release-tools/linux-probes/dnd-roles` 是 11-17 旧协议版（R 帧字段数与现行 `linux_dnd_protocol.FIELDS` 不符，报 invalid report shape/status）；现行二进制用 `.release-tools/linux-probes/phase5-gate-2026-11-21/w7/bin/dnd-roles`（sha256 c157533e…，phase6 同哈希）。
- **残留说明**：测试令牌 b3 留在本机剪贴板（原内容为空被覆盖前未备份——Windows 侧初始为空，本机侧为临时令牌链）；实栈 `oink-agent run`（后台任务）仍在跑，供用户直接做 §4 C4 复测，不需要时 `oink-agent stop` 或杀进程即可。
- **仍属用户物理项**：C4 真浏览器拖拽（Chromium 无视 XTEST 拖拽起始，已登记平台限制）、键映射真键注入（红线）、虚影真链目视、.deb 实际安装（阶段 8 产物 + 系统安装器）。
