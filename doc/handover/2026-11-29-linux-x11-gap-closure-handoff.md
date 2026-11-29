# Linux 差距收口任务转交（致后续 AI 编程代理）

> 本文档自包含。你接手的是 Oink（跨机键鼠/剪贴板/拖拽/音频共享，Windows/macOS/Linux）Linux X11 实现与官方 macOS/Windows 实现之间的差距清单。所有条目均经 2026-11-29 代码级核实，附现状证据、目标与验收标准。不要凭本文档以外的记忆行事；凡引用 file:line 前先自行复核（代码可能已漂移）。

## 0. 现状快照（接手基线）

- 仓库 `/home/wgh/dev/cross_platform_app/oink`，HEAD `9de945e`（main），**已全部推送 origin**（GitHubNull/oink，公开仓——提交内容不得含内网地址/主机名/凭证）。工作树干净。
- 阶段 1–7 全部收口：输入/剪贴板/文件/双向拖拽（含浏览器 C4 弧线四轮修复+反向 Chromium 抓取队列修复）/音频/虚拟麦/托盘/XDG 登录项/崩溃数值胶囊/本地 .deb 更新/InputTransform Linux 槽。
- 测试基线：**全量 `cargo test --locked --workspace --no-fail-fast` 期望恰好 10 failed**，名单=`.release-tools/linux-probes/phase5-gate-2026-11-21/w7/gates/failed-names.txt`（12 行中两条 two_nodes echo 已被阶段 7 W1 修复；少于 10 是改善，多于 10 或名单外新增=回归）。
- 本机生产 .deb 已手工交付：`.release-tools/dist/oink_0.3.7_amd64.deb`（build 900002），配方与验收记录在 `doc/handover/2026-11-28-linux-x11-phase8-handoff.md` §9。
- 阅读顺序：`doc/linux-x11/plan.md`（总计划+各阶段实施记录）→ `doc/handover/2026-11-28-linux-x11-phase8-handoff.md`（最新状态/环境坑/红线）→ 本文档。

## 1. 任务清单

### P1 缺陷类（用户可感）

**T1 边缘捕获条吃掉屏幕边缘点击**
- 现状：为对抗 Chromium WindowCache（拖拽起始时固化窗口快照），XDND catcher 是**永久映射**的 8px 深全跨边缘条（`crates/oink-clipboard/src/linux/dnd/target.rs:442` `catcher_geometry`、`window.rs` WM_NAME="Oink drag catcher"、`run.rs:95/257`）。副作用已登记：InputOnly 条吃掉触发边 x∈[0,8) 的指针点击。
- 线索（假设，须先证伪/证实）：Chromium 命中测试走 WindowCache::GetWindowAtPointImpl（top-first、mapped、rect、shape、has_wm_name、XdndAware≥5，源码研读存档在 `tmp/chromium-dnd/`，walk 复刻 `walk_sim.py`）。若其 shape 检查只看 bounding region，则可给条设置**空 input region**（XShape）让点击穿透而保持对 Chromium 可见；若它查 input region，则备选=缩窄条宽/仅悬停预热期加宽等。研读结论先落成红绿测试再动手。
- 验收：私有 Xephyr 复刻 Chromium walk 仍命中本窗（`tmp/chromium-dnd/walk_sim.py` 或其后继）；xdotool 点击边缘 x<8 处下层窗口收到事件；C4 原生场景（chrome/firefox/same-server/ghost）全绿；用户真机 Chrome 拖拽复测通过。

**T2 十条登记基线测试失败根因修复**
- 现状：failed-names.txt 现行 10 条——FUSE 内容层 4（content::grants×2/linked/namespace/transfer）、link::runtime×2、received、diagnostics::trace、exit_child。阶段 5 起按"零新增"纪律登记，**从未根因定性**（真缺陷 vs 环境 flake 未分辨）。
- 目标：逐条定性（缺陷/环境/过期断言）；缺陷修复、环境类改稳健、断言过期更新；每修一条从名单文件删除该行。
- 验收：全量 workspace test 失败数随修复递减且零名单外新增；单条修复须先附红证据（现状失败输出）再转绿。

### P2 功能对齐类

**T3 Linux 作拖拽源时生成内容缩略图（DragImage）**
- 现状：`prepare_preview`/`source_image` 是 trait 默认空实现（`crates/oink-clipboard/src/dnd.rs:413/424`），Linux 未覆写（W7 决策：X11 无原生像素来源）→ Linux 拖出时对端只显示普通光标，无跟手缩略图；反向 Win→Linux 有真缩略图虚影（W7 已验）。
- 线索：不需要"截取源应用图标"——oink 已捕获拖拽内容（text/html/png/files），可参照 Windows 侧 DragSourceHelper 的产物规格**自行合成** DragImage（文本片段渲染、文件用主题图标+文件名、图片缩略）。先读 `oink_foundation::dnd::DragImage` 结构与 Windows 侧生成点（`crates/oink-clipboard/src/windows/dnd.rs`）。
- 验收：Linux→Windows 拖文字/图片/文件，对端出现内容缩略图（用户目视）；虚影原生场景回归绿。

**T4 文件管理器集成扩展到 Nemo 之外**
- 现状：右键"粘贴为文件"等动作只注册 Nemo（`crates/oink-agent/src/paste_file/linux.rs`，Nemo actions 目录）。Dolphin（.desktop+servicemenus）、Thunar（uca.xml）、Nautilus（scripts 或 extension）未接入。
- 验收：至少新增 Dolphin 与 Thunar 两族（按检测到的已安装文件管理器注册）；每族在私有会话或真机验证菜单出现+动作可用；未安装的管理器静默跳过。

**T5 keepLocalPlayback（转发时保留本机播放）Linux 支持**
- 现状：设置行对 Linux 隐藏（`apps/oink/src/settings/schema.tsx:226`，W6 按阶段 6 F4 设计保留）；字段与共享逻辑在 `crates/oink-agent/src/audio/link.rs`（keep_local 原子量多处消费）。
- 线索：**先读阶段 6 文档弄清 F4 当初排除 Linux 的原因**（接收通路 receive_output/设备卡模型），再决定实现或维持登记。若实现：解除 schema 门+Linux 接收路径兑现语义。
- 验收：开关在 Linux 可见且行为与 Win/mac 一致（转发时对端出声、本机按开关保留/静音）；音频原生探针回归绿。

**T6 应用内卸载（Linux）**
- 现状：uninstall 流程 macOS/Windows 专属（`apps/oink/src-tauri/src/uninstall.rs` cfg 门），设置面对 Linux 隐藏；Linux 只能手工 `dpkg -r oink`。
- 线索：设计决策先行——应用不持有 root，合理形态=引导页（显示 `sudo dpkg -r oink` 命令+清理用户数据选项）或 pkexec/系统安装器移交；先给方案再实现。
- 验收：设置面 Linux 出现卸载入口，按选定方案走通；不引入静默提权。

**T7 autoUnlock / syncUnlock（自动解锁本机/同步解锁其它设备）Linux 移植**
- 现状：`crates/oink-agent/src/auto_unlock/`（凭证存储+锁屏代输 typing+跨机 sync）整体 `#[cfg(macos)]` 门（typing.rs 全文 cfg(macos,test)）；设置行隐藏（schema.tsx:71-74）。
- 线索：机制可移植——oink 已有 XTEST 注入（代输通道）与 logind 交互先例；缺口=Linux 凭证存储后端（建议 Secret Service/zbus，评估现有依赖树）+ 锁屏状态检测（org.freedesktop.ScreenSaver/logind）+ typing 的 Linux 臂。**安全敏感**：凭证永不落明文、不进日志/诊断（现 Password 类型已 redacted+zeroize，沿用该模式）。
- 验收：设计评审先行（存储后端+锁屏检测选型写进方案）；实现后真机锁屏场景用户验收；凭证零落盘明文（结构级检查）。

**T7b Linux 登录前（pre-login）键鼠共享——架构级缺口，用户 2026-11-29 实感提出**
- 现状：Linux oink 是纯用户会话应用，XDG autostart 也在登录后才拉起；登录界面（显示管理器的 X 会话）里无任何 oink 进程——两边都在登录界面时键鼠共享无解，"Linux 已登录→对端登录界面"方向可用但反向死局。
- 对照：Windows 有完整 pre-login 架构（`crates/oink-winsvc/src/platform/prelogin.rs`+`prelogin_policy.rs`，设计文档 `docs/design/winsvc.md`"登录前后台"）——SYSTEM 服务在用户登录前监督 `oink.exe --prelogin`，机器级身份（HKLM 认领+`%ProgramData%` 保护快照，管理员批准一次）；autoUnlock/credential provider 配套（T7）。Linux 无任何对应物。
- **可行性已证（是组件未写，不是平台限制）**：systemd 系统服务（root）登录前即跑，`x11vnc -auth /var/run/mdm/...` 以 root 挂显示管理器 X server 实现登录界面远程键鼠是现成先例；MDM/LightDM 的 X11 会话在登录后**复用同一 X server**（greeter 被用户会话替换），登录前后同一 X 连接可连续，无需跨 server 迁移。
- 线索（仅方向，方案须先行评审）：systemd 系统服务 + 显示管理器 X 会话接入（MDM/LightDM/GDM 各自的 X server 与 XAUTHORITY 获取，root 上下文）+ 机器级身份存储（`/var/lib/oink` root-only，对照 winsvc 快照/DACL 语义）+ 与 XDG autostart 的所有权互斥（同一时刻只有一个身份）；X 之外（Wayland DM）不在范围。安全模型比照 winsvc：用户目录永不由 root 写、快照单向（work 不回拷）。
- 验收：设计评审（含威胁模型）先行；实现后在 MDM 登录界面真机验收双向键鼠；与 T7 联动（登录界面输密码=typing 通道复用）。
- 过渡方案（已告知用户）：本机自动登录 / PiKVM / 物理键鼠。

### P3 工程/发布管线类（阶段 8 主体）

**T8 打包管线工具化（当前为手工补位）**
- 现状：`build-support/build.py` TARGETS 仅 mac/win 三目标；Linux .deb 按交接 §9 手工配方产出；无 CI、无签名、无更新 feed。
- 目标：build.py 加 `x86_64-unknown-linux-gnu` target + `packaging/linux/`（control/布局/图标/回执模板化，含 `X-Oink-Build`/`X-Oink-Source-Tree` 自动写入）+ `packaging/tests/` 对应测试 + CI job（分层验证省额度）；决定签名与发布形态（GitHub Release 资产？）与**在线更新 feed / 服务化回滚**要不要做（macOS 有签名 v2 catalog 在线更新 `crates/oink-agent/src/update/online.rs:285` cfg(macos)；Windows 有 winsvc 服务化安装+回滚；Linux 现仅本地 .deb+xdg-open）。
- 验收：一条命令产出与 §9 口径一致的 .deb（过 local_deb 契约 5 项+`oink-agent --version` 冒烟+ldd 零缺失）；CI 绿；构建号单调递增纪律写入工具（当前 900002，下一个 900003）。
- 硬约束：不改 CI/工作流文件之外的既有 job 语义；发布动作（tag/Release）仍须用户当次授权。

**T9 Linux 崩溃 minidump**
- 现状：W4 信号数值胶囊（类别/构建号）已进诊断链；无 Windows 的 minidump collector（`crash_report.rs` collector 接线 cfg(windows) 论证保留）。
- 线索：评估 breakpad/crashpad 引入成本 vs 收益；或维持胶囊并增强（栈回溯符号化？）。先出评估再定实现。
- 验收：评估结论落文档；若实现，隔离子进程崩溃产出 dump 且符号化可读了了，真会话禁止触发信号的红线不变。

**T10 telemetry Platform 枚举与 DiagOs 加 Linux**
- 现状：telemetry Platform 闭枚举无 Linux（W4 刻意避免 schema 扰动）；诊断导出 DiagOs 报 Other（`crates/oink-agent/src/diagnostics/wire_values.rs:273-275` 注释在案）。
- 验收：走协议 schema 兼容流程（appended-only、`schema_compatibility.py`+`compatibility.py` 实跑、旧端拒识方向安全论证）后两端落地。

### P4 验证债（需要硬件/用户配合，代理可准备不可代判）

**T11 多屏真实验收**：oink-display Linux 排列/布局已实现，仅单屏实证（本机无多屏硬件）。备好验证清单交用户。
**T12 音频听感主观验收**：阶段 6 F3 遗留（自动化已过，听感未做）。备清单交用户。
**T13 阶段 5/6 遗留手工项对账**：`project-phase5-closure`/`project-phase6-closure` 两份交接里的待手工项（B3/E、G2/F6/D3/B3 等）部分已被阶段 7 复测覆盖——逐项对账，关闭已覆盖项、重登记仍开放项，输出一页现状表。
**T14 contacts `0x020b` 产品契约**：plan.md 登记"未声称端到端完成"——核实该契约范围，要么补端到端证据要么在文档明确降格。

## 2. 不要做（边界与已定性项）

- **Wayland**：明确不做（plan.md:10）；Wayland/无图形会话拒绝启动并准确提示是既有正确行为。
- **触摸板/触摸/精细滚动**：本机无硬件，BLOCKED 书面例外（plan.md:389），不得伪造证据放宽。
- **拖文字到编辑器选区被拒**：目标应用政策（GTK 文本视图恒拒，真实 GTK 源 A/B 对照证实，交接 §4.4），非 oink 缺陷，不改代码。
- **对端离线灰色斜杠磁贴**、**虚拟麦无设置开关**（agent 幂等自建）：均为设计如此。
- **协议只准 appended key**；serde default 保旧配置含义；默认不套用 Mac Command 语义。
- `.release-tools/linux-probes/dnd-roles`（顶层）是 11-17 旧协议 stale 二进制，**勿用**；现行=phase5-gate-2026-11-21/w7/bin/dnd-roles。

## 3. 环境坑（本会话新增，其余见 phase8 交接 §6）

- 全量 `cargo test --workspace` 会把 `target/debug/oink` 洗成无 custom-protocol 特性版（窗口永不 shown）——live 起 UI 前必须重跑 `cargo build -p oink-ui --features custom-protocol --bin oink` 并核对 mtime。
- dnd-roles 探针带 text/uri-list 时，xed 会把纯文本载荷当文件名"打开"；单 token 随机载荷同效——文字类对照实验须用仅文字目标+带空格句子载荷（变体构建法见交接 §4.4）。
- `linux-native-test.py` 不透传自定义环境变量进探针；`getactivewindow`（WM 视角）可能说谎，焦点真相用 `getwindowfocus`。
- xdotool XTEST click+key 组合会楔死 metacity 使后续映射窗口永不托管；activate+key（无 click）安全。
- agent shell 可能带 DISPLAY=:92（Xephyr）——起真 GUI 显式 DISPLAY=:0；原生探针严禁 DISPLAY=:0。

## 4. 红线（全文沿用，违者返工）

不 sudo、不装系统包；不改 CI/GitHub Actions（T8 明确授权的除外）；不 tag、不发 Release；推送/合并须用户当次明确授权；不记录真实按键/剪贴板正文/音频正文/凭证（证据只记结构化数值）；保留红证据；原生限额 4GiB/CPU 200%/TasksMax 1024（systemd-run --user --scope；`cargo test` 不加限额）；严禁向宿主 DISPLAY=:0 注入合成键鼠；原生探针只走 `build-support/linux-native-test.py` 私有 Xephyr，跑后 `pgrep -x Xephyr` 核实零残留；不删除 bait 文件；源文件 ≤500 行（存量超限仅接受 ≤30 行小步接线）；对话与产品 UI 默认中文；用户可感行为修复先复测再提交；每波本地提交，push 须授权。

## 5. 每波 DoD 门禁

```bash
cargo fmt --all -- --check
systemd-run --user --scope -p MemoryMax=4G -p CPUQuota=200% -p TasksMax=1024 \
  cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --no-fail-fast   # 期望恰 10 failed ⊆ 名单，随 T2 递减
cd apps/oink && npm run typecheck && npm test && npm run build   # 前端有改动时
python3 -m unittest discover -s build-support -p 'test_linux*.py'
python3 crates/oink-protocol/tests/schema_compatibility.py && python3 crates/oink-protocol/tests/compatibility.py   # 动协议时
```

交付构建顺序：`npm run build` → `cargo build -p oink-ui --features custom-protocol --bin oink` → `cargo build --release 按需在前`；live 验证前逐二进制核对 mtime。

## 6. 建议执行顺序

T1/T2（缺陷先行）→ T13 对账（便宜，厘清残余）→ T8（管线，后续一切的载体）→ T3/T4/T5（功能面对齐）→ T6/T7（需设计评审）→ T9/T10（评估驱动）→ T11/T12/T14（约用户）。

## 7. 2026-11-29 T12-a 音频抽检缺陷：切换本机默认输出（build 900008 修复）

- **用户报告（900007 安装态）**：T12-a 第 5 项切默认输出（Cinnamon 声音设置选 UGREEN USB「模拟输出」）后，到 Win11 的音频转发彻底停止；此后任何配置调整无效、音量也调不了。其余抽查项基本正常。
- **两层定性**：
  1. **产品语义缺口（确定，已修复）**：Linux 与 Win/mac 共用 takeover 语义——`DefaultOutputChanged` → 转发关闭并持久化 off_reason、须手动重开；但 Linux 采集的是默认 sink 的 monitor 且本机播放不停，清单要求"自动跟随新默认输出，2 秒内恢复"。修复：`AudioPlatform::follows_default_output()`（Linux=true，`audio.rs:262,371`）+ `apply_capture_takeover` 跟随分支（`link.rs:1138-1158`）：默认变化只重建 capture（Rebuild），`forwarding_enabled` 保持 true、清 `retired_capture_off_reason=DefaultOutputChanged`；local-controls takeover 优先级不变。合成测试 2 条新增（普通切换跟随；retirement 期间迟到通知仍跟随），既有非跟随 takeover 测试保持绿。
  2. **控制线程死亡（现象指纹，根因未复现，已加护栏+可见性）**：原事故后端无 `oink-audio-cont`/`oink-pulse-capt` 线程，而设备监控/报告线程存活、status 快照冻结、configure/refresh 全失败 → 音频控制线程退出而非阻塞。120 轮 pactl 切默认+重开+USB profile 翻转压力（真实 pulse capture、真实 tone）零复现、零 panic 证据；bare GUI 后端 stderr=/dev/null 且无 FILE_WRITER 时 panic 原本不可见。加固：控制线程 supervisor（`link.rs:266-356`，catch_unwind 每轮重建 runtime+Owner，≤8 次 500ms 退避，超限发布 Failed/BackendFailed 快照）+ bare role panic 兜底落盘 `oink-panic.log`（`logs.rs:272`）。
- **端到端验证（dev 真实栈，真实 pulse monitor capture + Win11 对端在线）**：`pactl set-default-sink` 双向切换 → capture 重绑新 monitor（实测 ~330ms，≤2s 达标）、phase 保持 Forwarding、`forwarding_off_reason=null`、tone 在新默认上 `sent` 立即恢复增长；日志 `audio capture retired outcome=Rebuild restart_reason=Some("default output changed; following")`，无 panic。
- **遗留**：控制线程死亡根因仍未定位（护栏只保证可见与自愈）；T12-a 其余项与第 5 项复测交用户（build 900008 安装态）。

## 8. 2026-11-29 build 900008 安装态反复切输出设备导致后端 SIGABRT（已修复，待复测）

- **用户报告**：900008 安装态，来回快速切换输出设备几次后整个 Oink 异常退出；退出前切换快速正常。
- **证据链（硬证据）**：core `coredumpctl` PID 1434335（signal 6/SIGABRT，本地 23:25:40–41）；UI `end=Lost("服务进程断开了连接")`；core 内嵌断言文本 `Assertion 'q->front' failed at ../src/pulsecore/queue.c:81, function pa_queue_push()`；崩溃线程为音频控制线程，栈顶在 `volume::linux::query` → `pa_context_get_sink_info_by_name` → `pa_pstream_send_packet` → `pa_queue_push`。无 `oink-panic.log`（C 层 abort，非 Rust panic）。
- **根因**：违反 libpulse threaded-mainloop 并发契约（thread-mainloop.h：pa_context/pa_operation 等对象的一切调用须持 mainloop 锁）。`volume::linux::query` 在锁外发 introspection 请求：主循环线程同时消费同一无锁 `pa_queue`（socket 写入队列）或并发 disconnect 释放 pstream 时，`pa_queue_push` 断言 abort。快速切默认输出触发音量端点重绑（open/read/drop 循环），窗口被放大。
- **复现**：临时压力夹具（30k 次锁外 read + 2000 次 open→read→drop 重绑，8 个 CPU 烧机线程）稳定复现与用户 core 完全相同的断言与 SIGABRT；修复后同夹具通过（夹具已删除，未入库）。
- **修复范围（同一缺陷类全扫）**：所有 Linux pulse context 调用统一置于 mainloop 锁内——
  - `volume/linux.rs`：`query()` 加锁发请求、`Native::drop` 改为锁内摘除订阅回调后交由 `Connection::drop` 有序 teardown；
  - `linux/devices.rs`（subscribe）、`linux/enumerate.rs`（4 处 introspect）、`linux/mic_virtual.rs`（5 处 module/source op）、`linux/mic_demand.rs`（2 处 introspect + Drop 内 disconnect）、`linux/microphone.rs`（source_info introspect + teardown disconnect）全部加锁。
- **门禁**：fmt/clippy（-D warnings）/全量 workspace 测试通过后本地提交（未推送）；构建 900009 交用户复测——复测步骤见 `.release-tools/install-900009.sh`。
- **900009 安装态复测（2026-11-30，用户）**：反复快速切换输出设备无异常退出；切换到任一输出设备后 win11 均恢复出声 → 崩溃场景验收通过。用户观察"本机设备与 win11 同时出声"，定性=**设计如此**：Linux 端采集当前默认 sink 的 monitor（复制一份转发），本机播放从不停（§7 语义；capture.rs:1 模块文档），切设备只是把采集点移到新默认输出；本机静音会连转发一起静音（capture.rs:9-12 阶段 2 探针实证），故无"仅对端出声"开关。声音设置里的 "Oink Microphone Feed" 为虚拟麦克风渲染节点，正常存在，不应选作输出。

## 9. 2026-11-30 v0.3.8 发布记录（fork 自建 Release）

- **授权与路线**：用户当次明确授权"提交变更、推送、触发发布新版本"，并选定 fork 自建 v0.3.8 Release 路线——推 main → 本地构建 Linux deb → fork CI（release.yml workflow_dispatch，sequence）构建未签名 Windows MSI → 手动 `gh release create`；不含 macOS（无签名条件）。
- **发布物**：[v0.3.8](https://github.com/GitHubNull/oink/releases/tag/v0.3.8)，tag 指向 `e253290c7b1e6145fb1f48839bd63cfa464b6b0c`，源树 `e093c9c4…a823`：
  - `oink_0.3.8-build900017_amd64.deb`（sha256 `7a06c3ae…c992`；X-Oink-Build 900017、X-Oink-Source-Tree 同源树；payload 内 installed.json 一致，oink-agent 0.3.8 可运行）
  - `Oink-0.3.8-windows-x64.msi`（build 308003，sha256 `9150bbe2…437e`，unsigned）
  - `release-windows.json`（built_commit=e253290，report_sent=false）、`SHA256SUMS`
- **6a65cba 之后过 CI 的修复批次**（平台/环境类，无产品行为变更）：
  1. `e566613` Windows 跳过 deb 打包的 POSIX 权限断言（`packaging/tests/test_linux_deb.py`，与 `test_provenance.py` 同先例）。
  2. `d35d2b0` 应对 2026-11-29 新发布 RUSTSEC 公告：url 2.5.8→2.5.9（RUSTSEC-2026-0592）、cookie 0.18.2→0.18.3（RUSTSEC-2026-0594）；`deny.toml` 登记 RUSTSEC-2026-0620（curve25519-dalek 仅 nightly AVX-512 后端受影响，修复只在 semver-major 5.1.0，ed25519-dalek/spake2 锁 ^4）。本地 `cargo deny check` 全绿。
  3. `e253290` Cargo.lock 版本变化触发许可清单漂移门禁，重生成 NOTICE / THIRD_PARTY_LICENSES.md / third-party-licenses.json（731 组件）。
- **烧号**：deb 900010–900016、MSI 308001/308002 均因 HEAD/许可漂移作废未发布；发布用 900017/308003，`packaging/linux/build-floor.json` 已抬至 900017。
- **最终 CI**：run `46307680608`（e253290）四条 leg 全 success（linux / windows / macos-15 arm64 / macos-15-intel）；本地 fmt/clippy/全量测试/release-lib/打包测试/deny 全绿。
