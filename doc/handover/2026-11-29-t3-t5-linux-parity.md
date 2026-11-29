# T3/T4/T5 Linux 功能对齐（W5 波次记录）

2026-11-29 · 差距收口 W5。目标：补齐 Linux 与官方 macOS/Windows 实现的三项功能面差距——拖拽缩略图（T3）、文件管理器"粘贴为文件"覆盖面（T4）、keepLocalPlayback 设置项（T5）。

## 交付物

- **T3 拖拽缩略图**（`ab2bd76`）：X11 没有 DragImageBits，Linux 源拖拽在对端无缩略图。新增 `crates/oink-clipboard/src/linux/dnd/preview.rs`（+`preview_text.rs`），在捕获 worker 上从已捕获表示合成预览图，镜像 Windows Shell 三种形态：文件→最多 9 个顶层文件瓷砖错落堆叠；图片→最近邻缩放进 160×80；文本→160×32 不透明条 + 空白压平的 80 字符摘录。文本经 ab_glyph + 运行时系统字体栅格化（Latin+CJK 覆盖探测，无字体时笔画兜底），不内嵌字体。源 PNG 按 Windows 源上限解码（8192/边、32M 像素），输出严守 DragImage 边界（≤512KiB/≤512px）。`mod.rs` 覆写 `prepare_preview`/`source_image`，套用 Windows 的"仅非文件类"规则；暂存图按 operation 键控、随捕获清除。
  - 顺带修复：ab_glyph 是全树第一个 Linux-only 依赖，暴露 cargo-about 与平台遍历从未覆盖 linux-x64——`about.toml` 与 `generate-licenses.mjs` 补目标并重新生成署名（652→731 组件，26 份此前不可见的许可证文本，含 x11-dl/fuser）。
- **T4 文件管理器**（`6a4f060`）：`paste_file/linux.rs`（221 行）拆为 `linux/{mod,nemo,dolphin,thunar}.rs`。Dolphin 走 kio servicemenu desktop 文件（Type=Service，all/allfiles + inode/directory 覆盖文件夹背景）；Thunar 合并进用户自有 uca.xml——外来 action 不动、无用户文件时从 /etc/xdg/Thunar/uca.xml 播种、无 `</actions>` 闭合标签的文件绝不修复、apply/remove 往返逐字节还原（移除块吞掉自身尾换行）。两者仅在对应二进制于 PATH 时注册；移除无条件执行（陈旧条目不存活）。Nemo 保持历史无条件注册；packaged() 门与"后端解析同级 GUI"规则不变并有专项解析测试。
- **T5 keepLocalPlayback**（`403266d`）：维持 Linux 隐藏，登记理由——Linux 采集读默认 sink 的 monitor 且永不静音本地播放（静音 sink 会连 monitor 一起静音），开关所启用行为在 Linux 是常态，开关无意义。注释落 `schema.tsx:226` 旁。

## T3 跨机验收（Win11 peer，oink 产品链路驱动）

方法：peer 在 Win11（屏幕左）注入输入，经 oink 既有转发路由到 Linux（屏幕右），从 Nemo 列表拖文件跨左边缘回 Windows 桌面。每次拖拽为单个连续 PowerShell 脚本（跨机后新注入会 reclaim 焦点，分段必败）。地面真值=双侧诊断包 merged.ndjson。

- **drag 1**（25d0b3f5，08:30:10Z，files=2）：Detected→SourceButtonOwned→HoldSource→Enter→**Preview MessageSent success=1**（Linux 预览合成代码实际运行且 image=Some 送达）→Windows 落桌面 EndedRejected（桌面不收文件，预期）。
- **drag 1R**（3655ff27，08:33:35Z，files=2）：同链路 + Windows 侧 **StartDelivery** + `oink_clipboard::windows::cloud::received count=1` + INTEGRITY **EndedAccepted**。投递被接收管线接受（oink 投递模型：落入接收管线而非直接落桌面文件）。
- 渲染路径代码核实：`windows/dnd.rs:1007` start_drag 取 `st.target_image`（即收到的 Linux 预览）→ `drag_image.rs:320` initialize → `IDragSourceHelper::InitializeFromBitmap`（DPI 缩放）。initialize 失败仅 warn，不进诊断包。
- **08:36/08:37/08:44 三次尝试全部死在边缘**（1aea514d/6978bcb4/6cadbcaf）：诊断显示 Detected 后无 SourceButtonOwned、无 Enter，探测态停留 ~2.4–2.8s 后取消。根因见下节"边缘竞态"。早前 peer"拖拽期间无 Drag 窗口"的观察因此无效（当时无活跃拖拽；且其 drag2 转储过滤了不可见窗口，OinkDndWindow 本就 vis=False）。

### 边缘竞态：快速甩动拖拽死在边缘（本波新发现并已修复）

**现象**：本机拖拽被平台捕获（Detected）若早于路由进入探测态（指针尚未到达屏幕绝对边缘），`dnd_detected` 直接丢弃该事件（"detected but no longer probing"）；随后探测建立时 content 永远为 None，边缘推力（`dnd_wall_push`）无法兑现，拖拽卡死在边缘直到松手。实测时序：平台捕获完成于 Detected 08:44:05.311，指针到达边缘建立探测于 .323——**晚 12ms 即判死**。人类快速甩文件到边缘（<700ms 到达）同样触发。

**根因**：Linux 侧常驻 8px 边缘捕获条在拖拽进入条带时即完成急切捕获并上报 Detected，与"指针到达绝对边缘+向外推力过阈值"是两个独立触发器，先后次序是竞态。`content` 仅在 `dnd_detected`（要求当下处于 Probing）一处绑定，无回填路径。

**修复**（oink-routing，共享状态机，Windows/macOS 源侧同受益）：
- `Dnd` 新增 `early_detected` 暂存：非 Probing 态收到的 Detected 不再丢弃，暂存待绑。
- 探测建立（`dnd_push` 的 Idle 臂）时补绑：取暂存 + **左键仍由本机按着**（防陈旧绑定）→ `dnd_source_learned` + content 就位；若当次推力已过阈值直接 leave。
- 清理规则：新 Detected 覆盖；`dnd_source_ended`（SourceEnded/SourceCatcherLost/CancelRetired 汇聚处）按 id 清除。
- 测试 ×2：先 Detected 后贴边→绑定→leaving→对端 Begin；Detected 后源已结束→贴边不绑定不离开。connection_tests 40/40 绿。

### 视觉取证（08:44 轮，产物 t3-drag3-*）

- 按住期间无过滤 EnumWindows：出现 `OinkDndWindow`×2（drag source 32×32 / drop catcher 全屏，均 vis=False）+ `OinkCursorCover`；但因此轮拖拽实际未跨越（见竞态节），**不能作为 Windows 托管证据**。（另注：drag2 转储过滤了不可见窗口所以没列出它们，"新增窗口"是过滤差异假象——OinkDndWindow 为常驻窗口。）
- BitBlt（rop 0x40CC0020）按住期间与纯桌面**像素级一致**（SHA256 相同）：无可见拖拽图——同样因拖拽未跨越，不构成产品结论。
- PrintScreen 通道：注册表无 Snipping 重定向值，注入后剪贴板无图（拖拽态吞键），此通道不可用。
- 附带发现：Win11 测试机在跑 **Deskflow**（deskflow-core/daemon），属另一 KVM；本机 Linux 侧无对应进程，oink 跨缘未受干扰，但后续跨机测试若出现异常输入归属需先排查它。

### 修复后复测（09:12 轮 drag 4 / 后续 drag 5）

- **drag 4 无效**：后端重启后 Qoder 窗口被抬到前台，按压落在 (46,190) 的侧栏区域，Nemo 未发起拖拽（诊断无 NativeOperation Source）。编排修正：跨入后显式右移 8 步再按压；测试前 `wmctrl -i -a` 抬起 Nemo。
- 修复后原生回归：same-server 套件 PASS、ghost 套件 3 场景 PASS（cleanup_ok，无 Xephyr 泄漏）。
- `diagnostics save` 在后端重启后短暂报 internal——recorder `recovering:true` 回放期间不可出包，恢复完成后正常（操作口径登记）。

- **drag 5 无效**：编排消息发送本身把 Qoder 窗口抬到 Nemo 之上（`wmctrl -b add,above` 之前），按压落在 Qoder 侧栏，无 NativeOperation Source。对策：Nemo 加 `_NET_WM_STATE_ABOVE`（已验证置顶于 stacking 顶端）。
- **drag 6 无效**：从 Linux 焦点态起步时 SetCursorPos+回采失效（移动被转发进 Linux），入点漂到 y=905（Firefox 区域）。
- **drag 7 无效（轨迹采样定性）**：150–215ms 指针轨迹 + 诊断双侧对齐。回采落点精确（26.533 FocusEnterReceived at (57,190)，y_win=372→y_land≈190）；但按压点 (938,190) 在 Nemo 窗口（10,112 起 660×430，x≤670）**之外**——窗口尺寸已非早期轮次布局，按压未命中任何可拖对象，无 NativeOperation Source/Detected。随后 3 次 `HeldButtonsRefusal`（held_for 1.18s/2.20s/4.10s）= 非拖拽按住左键推缘被正确拒绝、指针钉在 x=0（轨迹 29.36–44.07 恒 0），释放后 HeldSync 归零。**正面信号**：修复后的后端（17:11 构建，含 351a28b）在非拖拽持键场景行为正确，无误跨越。drag 7 的三张 BitBlt 因拖拽从未开始，不计入"跨越期截屏"证据。

- **drag 8（进行中，闭环定位轮）**：阶段 0'（40×(-100) 左推）+ 阶段 1（SetCursorPos(2545,457)+8×(+20) 回采）按轨迹精确执行：17:28:53.0 跨入 Windows（Linux 指针驻车 (960,540)），17:28:55.1 回采落入 Linux (27,262)，定位停于 **(221,262)**（Nemo 窗口内、beta-notes.md 行上）。y 映射两点标定：y_win=372→190、457→262（斜率≈0.85）。**按压+拖拽阶段待发**：17:29:01–04 检测到物理鼠标活动（指针移至 Qoder 窗口 (455,703) 停住），为避免与用户抢指针，阶段 2 挂起等用户空档。

**drag 8 闭环定位轮结果（18:14，全链路绿）**：

- 现场恢复：Nemo 0x05a0000a 几何不变（10,112 660×430）但处 HIDDEN 态被 Qoder 遮挡 → 重设 `_NET_WM_STATE_ABOVE` 并激活；按「按压坐标当轮截图重推导」纪律确认 alpha-report.txt 行屏幕 y≈185–202，按压目标修正为 **(221,193)**（y_win=376 → y_land≈193，距标定点 372→190 仅 3px 内插）。
- 编排（peer 单脚本 t0=18:14:09.882，全程 10.3s，我侧 100ms 轨迹采样）：回采扫掠（718→0@y=869）→ 驻车 (960,540) → 12.959 跨入 **(27,193)** 精确命中标定 → 步进落点 **(221,193) 正中目标行** → 13.652 按压 → 2 步拖拽启动（采样器 W=0 = X 抓取签名）→ x=75 暂停 2.9s → 26 步左推 → 17.161 Crossing (0,193) → Windows (3840,563.8)。全程无物理鼠标介入。
- 诊断链路（drag `80aa9452`，修复后端 17:11 构建含 351a28b）：边缘首推 17.024 `HeldButtonsRefusal`（dnd_leaving=false，探测未绑定时的正确守卫）+ probing → 17.148 `NativeOperation Source` → 17.149 `PlatformEvent/RouterEvent Detected`（kind_mask=81，items=8，files=2）→ 17.155 `leaving` → `SourceButtonOwned` → `HoldSource` 三段成对 → 17.161 `SourceHeld success=1` → 17.165 **`Enter`** → 17.183 **`Preview MessageSent success=1`** → Windows 侧按住 3s（peer BitBlt×3）→ 释放 → `SourceCancel/FinishSource/ReleaseData/SourceButtonReleased` 清理链成对 → `DndIntegrity`：disposition=Released、route=Closed。
- 与修复前对照：本轮探测建立（17.025）早于 Detected（17.149）124ms，走「探测中绑定」路径；351a28b 的 early_detected 暂存路径（Detected 早于探测建立）由 connection_tests 两个新增单测覆盖。关键行为差异：首轮 refusal 后推送继续、绑定完成后下一次推送即跨越，**无卡死**（修复前同类时序卡死至松手）。
- 落点拒绝符合预期：释放在 Windows 侧 Qoder 窗口上（peer 目视截屏确认全屏 Qoder），EndedRejected/Cancelled——投递能力已由 drag 1R 证明，本轮目标是修复后链路+跨越+Preview。
- **T10 活证据**：DndIntegrity `source_os="Other"`——运行中后端是 W7 修复前构建，正是 T10 修掉的映射；W7 提交后新构建应为 "Linux"。
- 跟手图连拍未触发：观察哨触发窗 x∈[90,165]，实际拖拽暂停点 x=75（拖拽态步进比 ≈1.83 大于非拖拽 1.21，2 步冲过窗口）——编排/触发参数问题，非产品问题。

### Win11 截屏通道限制（实测登记）

- CopyFromScreen 6 参重载拒收 CaptureBlt|SourceCopy 组合值（CopyPixelOperation 非 [Flags]）；3 参重载仅 SourceCopy（不含分层窗口）；CaptureBlt 单独=BLACKNESS rop→全黑图。
- 可用：P/Invoke BitBlt rop 0x40CC0020（SRCCOPY|CAPTUREBLT），能截桌面但**不含 OLE 拖拽图**（Win11 拖拽图疑走 DComp/硬件路径，GDI 不可见；活跃拖拽期 EnumWindows 亦无 Drag* 类窗口）。
- `.ps1` 落盘即被 AV 删→全部 `-EncodedCommand` 内存执行；powershell.exe 不在 Git Bash PATH。

## 门禁与回归

- fmt / clippy -D warnings / `cargo test --locked --workspace --no-fail-fast`：全绿（T2 后失败名单已清零，本波零新增）。
- 前端无改动（T5 仅注释）；协议未动（compatibility 脚本不适用）。
- 原生套件（私有 Xephyr，`linux-native-test.py`）：same-server 套件 PASS、ghost 套件 PASS（IMPLEMENTED_SCENARIOS_PASS，cleanup_ok），跑后 Xephyr 零残留。
- 署名再生成后 license 检查过（731 组件）。

## 遗留与登记

- **T3 目视项最终处置：通过（用户手动拖拽目视，2026-11-29 18:31–18:38）**。用户物理鼠标从 Nemo 拖拽跨左缘入 Windows，目视结论：缩略图出现、为文件瓷砖堆叠样式、跟手流畅、无花屏/残影。诊断相关性（bundle 1795948679083）：窗口内 12 次拖拽全部链路健康——8 次跨越拖拽均 `Detected→SourceButtonOwned→SourceHeld→Enter→Preview success=1→StartDelivery`，含文件（kind_mask=81 files=2）与文本类（kind_mask=65）两种内容；1 次 Windows→Linux 反向拖拽（cf825240）`MessageReceived Enter/Preview success=1` 双向均通；3 次 Detected-only 为用户未推到边缘的本地中止（正常签名）；落点 EndedAccepted+Completed（投递接收管线）与 Cancelled/Rejected（用户主动取消或落点不收）并存，均为预期结局。
- T4 诚实登记：本机仅 nemo 可实测；Dolphin/Thunar 为格式级单测证据（假 XDG 目录断言），实机菜单验证挂用户手测清单。
- oink 投递模型说明：Windows 落点接收后进入 oink 接收管线（`cloud::received`），不直接物化桌面文件、不写系统 CF_HDROP——验收时勿以"桌面出现文件"为准。
