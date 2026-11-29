# Linux X11 阶段 8 交接 · 阶段 7 实施完成与打包前登记（第十三轮）

## 0. 一句话状态

**阶段 7（协议、设置与桌面配套）W1–W8 全部实现并逐波本地提交：Unknown 解码门、InputTransform Linux 槽全链、XDG 登录项、崩溃信号数值胶囊、本地 .deb 更新、设置面收尾、Win→Linux 拖拽虚影、C4 出向仪器化；C4（Linux→Windows 浏览器拖拽）四轮根因修复后已闭环——2026-11-29 用户目视确认 Chrome 文字与链接拖入 Windows 均成功；同批复测键映射真键盘、Win→Linux 虚影目视均通过。** 全部门禁绿（全量 workspace 测试 10 failed ⊆ 登记基线 12，W1 顺带修复 2 条，零新增）。**本地提交均未推送**；阶段 8（打包/安装态）未开始；反向遗留项（Win11→Linux Chrome 页面区打开链接）已闭环（§4.3，修复 `09f8c18`+诊断 `cd1ee87`，2026-11-29 用户复测 5 项全过）；新增一条**设计如此**登记：拖文字到对端编辑器活动选区上被拒=目标应用自身政策，非 oink 缺陷（§4.4）。

## 1. 仓库、环境与 git 状态

- 仓库：`/home/wgh/dev/cross_platform_app/oink`，分支 `main`，工作区干净；未创建任何 tag/release。
- 远端：`origin` = `git@github.com:GitHubNull/oink`（**公开仓库**，commit 内容勿写入内网地址/主机名/凭证）。本地领先 `origin/main`（`6827051`）**23 个提交**（含本文档收口提交），推送须用户当次明确授权。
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
| `416cd02` | 收尾 | 阶段 7 实施记录 + 阶段 8 交接文档初版 |
| `c2b91ba` | 测试 | dpkg-deb 真实打包 staging、C4 trace 端到端（kind 15→10→14→12→13→16）、虚影像素验证 |
| `0d1f919` | W7 修复 | 虚影在场时对端文件夹拖放恢复 |
| `29dcdc6` | C4-1 | 拖拽捕获发出 Native 项——此前捕获不产 Native → 空 wire inventory → 0.3.5 wanted(Windows)=0 → 对端 Unsupported |
| `d818280` | C4-2 | 会话拆除全路径埋点（kind 21–27）+ 僵尸会话自愈（Chromium 取消可不发 Leave/Drop） |
| `9bca908` | C4-3 | catcher 永久边缘条 + WM_NAME + 每次 probe XRaiseWindow——Chromium WindowCache 拖拽起始即固化 mapped/几何，且 walk 要求 WM_NAME |
| `c3bde64` | C4-4 | capture 所有权校验放宽 owner!=0——Chromium 用 dummy window 持有 XdndSelection 而 Enter 报 aura 窗口；新增 kind=28 失败原因码 |

## 3. 阶段 8 登记事项（打包时必须处理）

1. **`X-Oink-Build` / `X-Oink-Source-Tree`**：.deb control 必须写入 `X-Oink-Build: <构建号>`（`local_deb.rs` 校验缺失即 CorruptPackage，拒绝安装）；建议同时写 `X-Oink-Source-Tree` 便于溯源。
2. **D1 安装态复核**：Nemo 注册门（`6827051`）与 autostart `packaged()` 门槛都依赖「`oink` 二进制 + 同级 `installed.json`」；打包布局必须满足，安装后复核自动注册与登录项真实生效。
3. **telemetry `Platform` 枚举**：闭枚举仍无 Linux（避免 schema 扰动，W4 决策）；`OsVersionClass::Linux`（byte82=4）已上线，旧端拒识方向安全。后续若要 Platform::Linux 须走 schema 流程。
4. **DiagOs 登记**：`crates/oink-agent/src/diagnostics/wire_values.rs:273-275` —— 冻结的 DiagOs 枚举无 Linux，诊断导出中 Linux 报 `Other`（注释已写明）；改枚举属协议变更，阶段 8 不动。
5. **虚影退化口径**：无 depth-32 TrueColor visual 的 X 服务器（极少见）与无效/超限 DragImage 均降级为无影拖拽，仅发纯数值 `oink_dnd_x11` 事件（kind 1–4）；无合成器环境下 override-redirect ARGB 窗由 X 服务器直接合成，实测 Xephyr 24-bit（含 32 位 visual）正常。
6. **架构口径**：.deb `Architecture` 按 `std::env::consts::ARCH`（amd64/arm64）；非 dpkg 系发行版报「缺 dpkg-deb」明确错误，不误判包损坏。

## 4. C4 闭环记录（2026-11-29）

**结论：已闭环。** 2026-11-29 用户目视确认（两批）：Chrome 文字慢拖到屏幕左缘进入 Windows，Win11 记事本出现该文字；Chrome 链接同样通过；此前的「到边缘变 + 图标、寸步难行」已消失。同批还确认了键映射真键盘与 Win→Linux 拖拽虚影目视。

### 4.1 四轮根因与修复

1. `29dcdc6` **数据面**：捕获不发 `ClipData::Native` → wire inventory 空 → 0.3.5 对端 `wanted(Windows)=0` → Unsupported。修复 `ship_native`。
2. `d818280` **生命周期**：拆除路径不可见 + 僵尸会话（Chromium 取消可不发 Leave/Drop）。新增 kind 21–27 埋点与自愈。
3. `9bca908` **命中测试**：Chromium `WindowCache` 在拖拽起始固化窗口 mapped/几何，模态拖拽循环不派结构事件，probe 时才映射的 catcher 对其不可见；且其 walk 要求 `has_wm_name`，无名的 catcher 被跳过、拖拽落到下方窗口。修复为永久全跨边缘条 + WM_NAME + 每次 probe `XRaiseWindow`。
4. `c3bde64` **所有权**：Chromium 用 dummy window（其 `XOSExchangeDataProvider` 的 `x_window_`）持有 XdndSelection，而 `XdndEnter` data[0] 报 aura 窗口 → 我们的 `owner==source` 校验 1ms 内拒捕。放宽为 `owner!=0`（转换寻址 selection，永远到达真 owner），并加 kind=28 失败原因码。

### 4.2 复测证据

- `oink_dnd_x11` 轨迹（`/tmp/oink-live-agent.log`，11-28 晚用户复测共 26 个会话）：Chrome 外来拖拽会话完整走通 `kind=10`（version=5，types 7–12）→ `kind=14 result=1 reps=7–12 bytes=1600–1851 elapsed_us≈8.6ms` → `kind=13 accepted=1`；Firefox 双向同时正常。
- 后续取证入口：检索 `"oink_dnd_x11"` 行（UTC，+8 换算），正常序列 15→10→14→12→13→16（probe→enter→capture→drop→finish→unprobe_source）。

### 4.3 反向 Win11→Linux Chrome 页面区拖放（已闭环，2026-11-29）

- **现象**：Chrome 链接拖到 Linux Chrome 页面区不打开（地址栏可以；Firefox 双向可以）。own-drag 轨迹落点 `OwnStatus result=0`。
- **根因（kind=30 serve 轨迹证实）**：Chromium 作为 XDND 目标时，每个在抓取链未完成期间到达的 XdndPosition 都会重置其格式抓取队列；oink 此前的连续 Position（120ms + 移动）把 8 格式抓取链（约 350ms）反复清零，uri-list 永远抓不到 → 渲染进程 `ContainsURL()` false → 全部裁决拒绝。Firefox 不预取全部格式，故不受影响。
- **修复 `09f8c18`**：Position 串行化（上一枚 XdndStatus 未回不发下一枚）；被拒裁决给同点最多 3 次复评（渲染进程 accept 晚抓取完成一个往返到达）；松手时对未裁决目标等 600ms 宽限。诊断侧 `cd1ee87`：XdndSelection 每次转换发 kind=30 纯数值事件（class/result/bytes/elapsed_us）。
- **验证**：私有 Xephyr 连续移动场景 4/4 失败 → 全过（DOM 含 text/uri-list 且导航）；2026-11-29 用户真机复测 5 项全过（Chrome 页面区/地址栏、Firefox 页面、文本编辑器、Nemo 文件）。

### 4.4 拖文字到对端编辑器活动选区被拒（设计如此，2026-11-29 定性）

- **现象（用户报告，双向）**：拖文字到对端文本编辑器时，若落点处有先前选中的文字，既不能覆盖也不能插在选区后；须先取消选区再拖。
- **定性：目标应用自身政策，非 oink 缺陷。** 决定性 A/B（私有 Xephyr，真实 GTK 拖拽源=build-support dnd-roles 变体，仅提供 UTF8_STRING/text/plain，与 oink 文字拖拽同形；落点坐标两次完全一致，仅选区状态不同）：
  - 无选区（光标在文末）：xed 裁决 **接受**（XdndStatus action=COPY），文字**插入成功**（回读缓冲区含载荷）。
  - ctrl+a 全选：xed 裁决**拒绝**（action=NONE，源端 drag-failed），缓冲区原样不动。
  - 与 oink 作为源时的观察完全一致（dropped:false 仅当落点在选区上）→ 拒绝由目标控件在 XdndStatus 阶段作出，源端（含 GTK 原生拖拽）无法强制。GTK 文本视图对落在当前选区内的放置恒返回拒绝；Sublime 同样拒绝（oink 探针证据）。Windows 方向同形：oink 在 Windows 发起真实 OLE DoDragDrop，落点接受与否由目标应用的 DragOver 逐位置裁决，oink 无干预点（可选对照：Windows 本机应用间拖文字到选区，预期同样被拒）。
- **结论**：不改代码；规避方法=拖前取消选区或落到选区外。若未来产品上要"拖入替换选区"，需按平台目标应用逐一核实支持度，属新需求而非缺陷修复。
- **排障坑（本轮实证，复用防踩）**：dnd-roles 三格式含 text/uri-list 时 xed 会把纯文本载荷当文件名"打开"（报 Could not find the file 并吃掉后续回读）；载荷为单 token 可打印随机串同效；对照实验须用仅文字目标+带空格句子载荷。linux-native-test.py 不透传自定义环境变量进探针，变体二进制路径须在脚本内写死。

## 5. 真会话复测清单（用户按需）

| 项 | 操作 | 期望 |
|---|---|---|
| 键映射双向 | 设置→输入映射，分别连 Win/mac 对端编辑槽位 | 单对端自动选槽；多对端出 Segmented；Linux 目标无 Mac Command 预设（2026-11-29 用户真键盘确认 ✅） |
| 登录项 | 设置→通用→开机启动 开/关 | `~/.config/autostart/oink.desktop` 出现/消失，重登生效（调试栈按设计不注册，需安装态；调试栈拒绝注册与状态查询已于 11-28 晚活测，见 §8） |
| .deb 安装 | 设置→升级→拖入阶段 8 产物 .deb | 校验通过→「打开系统安装器并退出 Oink」；坏包/降级/缺 X-Oink-Build 明确拒绝（stage 校验链已用真实 dpkg-deb 活测，见 §8） |
| 虚影目视 | Win11 拖文件/文本到本机（本机为源反向也试） | 本机作为源拖出时指针旁有缩略虚影跟随，落点/取消后消失（2026-11-29 用户目视确认 ✅） |
| C4 | 按 §4.2 | 文字与链接方向均目视确认（11-29 ✅）；反向页面区问题见 §4.3 |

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
- **残留说明**：测试令牌 b3 留在本机剪贴板（原内容为空被覆盖前未备份——Windows 侧初始为空，本机侧为临时令牌链）；实栈 `oink-agent run` + UI（后台任务）仍在跑，供用户继续做链接方向/反向遗留复测，不需要时 `oink-agent stop` 或杀进程即可。C4 已于 11-29 闭环（§4）。
- **仍属用户物理项**：仅 .deb 实际安装（阶段 8 产物 + 系统安装器）；C4 真浏览器拖拽（文字+链接）、键映射真键盘、虚影目视均已于 11-29 用户确认（§4/§5）。

## 9. 2026-11-29 本机生产 .deb（手工补位，阶段 8 管线未建前）

- **产物**：`.release-tools/dist/oink_0.3.7_amd64.deb`（gitignored），sha256 `1c1e66b97a8b22179e85f1004a7b0759418ac721f391206a4a36349e6d1eefed`，29.9MB；版本 0.3.7、**build 900002**（fork 序列：900001=0.3.5 Windows MSI，后续本机构建须单调递增）。
- **配方**：`OINK_RELEASE_BUILD=900002 OINK_SOURCE_TREE_SHA256=041ae7c6…24f5`（provenance.source_tree_sha256 实算）→ `npm run build`（apps/oink）→ `cargo build --release --locked -p oink-ui --features custom-protocol --bin oink` → `cargo build --release --locked -p oink-agent --bins`（5m17s）。**UI 在 Linux 经 `exe.parent()/oink-backend` 拉起后端**（service.rs start_once），故载荷=三二进制 `oink`/`oink-backend`/`oink-agent` + `installed.json`（packaged() 门槛），布局 `/opt/oink/` + `/usr/bin/oink` 符号链接 + desktop 文件 + hicolor 图标 32/128/256/512。
- **control 契约**（oink 自家 local_deb 校验，缺一不可）：`Package: oink`、`Architecture: amd64`、`Version`（semver，防降级）、`X-Oink-Build`（数值 1..2^31）、`X-Oink-Source-Tree`（64 小写 hex）。Depends 依据 ldd 全闭包 **+ dlopen 审计**：`libxtst6` 必须显式列出（XTEST 注入走 x11_dl dlopen，ldd 不可见，缺了核心输入注入静默失效）；音频纯 libpulse 无外部 CLI 依赖。
- **验收**：契约复算 5/5 PASS；`cargo test -p oink-agent local_deb` 7/7（含真 dpkg-deb live staging）；`dpkg-deb -x` 解包裸跑 `oink-agent --version`=0.3.7（版本嵌入证实）；三二进制 ldd 零缺失；目录 755/文件 644/二进制 755；`--root-owner-group`。
- **边界**：未签名、无 maintainer scripts（桌面/图标缓存靠 dpkg trigger 自动刷新）、仅 dpkg 系发行版、本机用途；安装前须退出 dev 栈（共享 `~/.local/share/oink` 与实例锁）。

## 10. 2026-11-29 安装态首测缺陷：开机启动误报不支持（已修复）

- **现象**：用户安装 900002 后设置→通用→"开机自动启动"显示不支持。
- **根因**：W3 `classify_exe` 要求调用进程自身是名为 `oink` 的 GUI 二进制；该假设来自 Windows（oink.exe 一身二任），但 Linux 设置 API 由 **oink-backend** 服务 → 任何安装布局都报 MainAppRequired。安装态路径自 W3 起从未活测（§5 原注"需安装态"），用户是首个安装态测试者。
- **修复 `0872850`**：改为解析同级 GUI——调用方可以是 GUI 本身或其旁的 backend/CLI，要求解析出的 `oink` 存在且有 `installed.json` 同级标记（开发树仍被拒）；XDG 条目 Exec 恒指向 GUI。测试改写为新契约（backend 无 GUI→MainAppRequired；开发树 GUI/backend→InstalledAppRequired；安装态 backend→Ok(GUI)）。
- **门禁**：autostart 17/17、fmt、bounded clippy、全量 workspace test 恰 10 failed ⊆ 基线零新增。
- **重打包 build 900003**（源码树哈希 60aebdf1…80aba）：`.release-tools/dist/oink_0.3.7-build900003_amd64.deb`，sha256 `9e05414eb54f23fdb54cd2d1c17f79a54d08f17eb7c0722ebe05dcf5530ebb03`，替代 900002（900002 保留作 §9 记录实物）；契约复算 5/5、解包裸跑 0.3.7、release 4m53s 全绿。

## 11. 2026-11-29 安装态次测缺陷：粘贴为文件选中文件时静默无效（经三轮修复 `f7e72d7`，build 900007 验证通过）

- **现象（900004）**：Nemo 选中任意文件右键"粘贴为文件"无任何效果；目录空白处右键正常。用户补充：与文件名是否含空格无关，选中即失败。
- **根因链（Nemo action 占位符语义，权威=`/usr/share/nemo/actions/sample.nemo_action` + argv 探针实证，nemo 6.6.3）**：
  1. `%f` = **首个选中项的显示名（deprecated）**，不是路径 → 首版模板把显示名传给后端，解析必然失败（修复 `3589656` 改 `%F` 选中路径列表）。
  2. Nemo 替换 `%F`/`%P` 时**自己对空格做反斜杠转义并保证结果是单个参数**；模板再加引号会把转义反斜杠当字面路径字节保留（探针：`"%F"` 送达 `a\ b`，裸 `%F` 送达 `a b`）→ 带空格路径恒失败（`249b270` 的引号即此误诊，`f7e72d7` 去引号）。
- **诊断方法（可复用）**：临时 `zz-probe*.nemo_action` 指向记录 argv 的脚本（argc+逐参落盘），对同一带空格文件分别点 引号/裸 token/背景 三探针，直接读出 Nemo 的真实替换行为；避免再犯"CLI 模拟≠前端替换语义"（900005 引号误诊即为无探针推测所致）。
- **验证（900007 安装态，用户三点右键）**：带空格文件名→行、不带空格文件名→行、空白处→行；`--menu-check` 确认两菜单 Exec 行均为裸 `%F`/`%P`。
- **坑**：dpkg 安装后**必须重启 Oink** 后端才会重写 actions；900006 首轮复测即因未重启而测了旧模板（失败面不变=诊断未中，先查模板 mtime/内容再谈代码）。install 脚本已内置 `--menu-check` 契约门。
- **边界**：Dolphin/Thunar 的 `%f` 是各自规范的路径 token，未经本机探针验证，模板维持 `249b270` 形态；仅 Nemo 面经实证与安装态验收。
- **构建**：900005（`249b270`）→900006（`3589656`）→**900007（`f7e72d7`，源码树哈希 61a57022…f26b）**，sha256 `acaf58c33ad0ef74c7691da04766e3d58b53d11fbbea713acafd46c3869da738`；900007 为本轮安装态验收实物。
