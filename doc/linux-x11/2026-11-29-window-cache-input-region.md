# Chromium/GTK 命中测试与 catcher 输入区域（T1 证据笔记）

> 2026-11-29 重取证。原 tmp/chromium-dnd 存档已丢失，本文档替代之。

## 源码锚点

- `ui/gfx/x/window_cache.cc`，chromium/chromium main 分支，复核修订 `724049f9a4d75debf91a4971ac08534eb2222e60`（镜像存于 `tmp/reference/chromium/`）。
- `GetWindowAtPointImpl`（cc:142-193）命中条件：窗口 mapped、点落在矩形内、**点同时落在 bounding 与 input 两个 shape region 内**（cc:159-168）、不在 ignore 集、顶层优先、最终命中窗口须 `has_wm_name`（cc:189）。
- shape 来源：`AddWindow`（cc:329-338）对 `{Bounding, Input}` 两种 kind 各发一次 `GetRectangles`；`XShapeGetRectangles` 对空 input region 返回空列表，`any_of` 空列表为 false → 空 input region 的窗口**永远 miss**。
- **运行期更新可行**：`OnEvent` Shape::Notify 分支（cc:298-305）在缓存存活期间对 Bounding/Input 变化重新查询并更新缓存；拖拽循环每个 motion 都重新 walk。
- **GTK3 同样查双区域**（gtk-3-24 `gdk/x11/gdkdnd-x11.c`，镜像存于 `tmp/reference/gtk/`，系统版本 3.24.41）：`is_pointer_within_shape`（:718-761）= bounding ∩ input，逐 child 缓存（`shape_valid`），`XShapeSelectInput(ShapeNotifyMask)` + ShapeNotify 过滤器失效重读；缓存构建 `gdk_window_cache_new`（:563+）枚举根子窗；dest 发现 `get_client_window_at_coords`（:818+）**在每个 drag motion 上同步执行**——单次跳进 strip 的 motion 若赶上空区域即永久 miss（无后续 motion 不重试）。
- **证伪旧假设**：给 catcher 永久设空 input region 会让 Chromium/GTK 完全看不见它，不可行。

## 设计决策（v5：静止穿透，按键即恢复，XI2 门铃）

catcher（InputOnly override-redirect 边缘条）的 input region 按状态切换：

- 静止（无按键）：空 input region → strip 区 press 与 release 都穿透到下层窗口，点击完全恢复。
- 拖拽恢复：任意按键按下（`XQueryPointer` mask，含 XTEST 注入态）→ 全区域；全部释放 → 回空。**无位移阈值、无 strip 包含条件**（v4 两条件均被证伪，见下）。
- 全区域兜底：oink 自身会话（held/own drag）期间恒为全区域，不干扰进行中的 XDND 协议。
- **XI2 门铃**：root 上选 `XI_RawButtonPress/Release`（raw 选择非独占，与 core ButtonPressMask 不同），按键事件到达即唤醒事件循环立即翻转，60ms idle tick 仅作 XI2 缺席时的兜底。翻转必须落在 source 的 press 与首个 drag motion 之间（GTK 同步 hit-test，错过不重试）。
- 出生即空：初始 catcher 在 `setup()` 里先于 shape 句柄创建，须在 map 前显式应用空区域；`new_catcher_window`（replace_catcher）创建即应用当前状态（拖拽中=全区域）。
- 点击平权由 X11 抓取语义兜底：press 投递时区域为空 → 按下窗口持隐式 grab → release 恒达该窗口，与之后区域是否填满无关。

### v4 被证伪的记录（教训）

1. **≥4px 位移阈值 + press_origin 竞态**：轮询首次观察到按键时指针可能已在移动后（DOWN→MOVE 仅数 ms，轮询 60ms），origin 记在移动后位置 → 静止等待期间位移恒 0 → 永不翻转。phase5 套件 catcher 场景确定性超时（`timeout waiting for detected`，oink_dnd_x11 零 Enter 痕迹）。
2. **strip 包含条件**：GTK 在 motion 上同步 hit-test，单跳进入 strip 的 motion 赶上空区域即 miss 且不重试；0.3s 静置也不能救（origin 竞态先行）。
3. A/B 锚点：钉死全区域（DEBUG）3/3 过、旧二进制（无 shape 逻辑）过、v4 确定性挂 → 回归锁定在区域状态机而非其它 T1 改动。

## 风险登记

1. Chromium 模态拖拽循环若不派发 ShapeNotify，缓存空 input 将持续整段拖拽（Chrome 源拖拽在 Xephyr 不可合成验证，browser_source_synthetic_blocked 行已登记）。缓解=用户真机 Chrome 拖拽复测（T1 验收项）。GTK 路径已由 phase5 套件 catcher 场景实证（ShapeNotify 失效重读生效）。
2. 按下即全区域：拖拽期间 strip 区对"重新 hit-test 的第三方"可见（这正是目的）；对进行中的他人 press-drag 无影响（隐式 grab）。

## 实现与验收记录（2026-11-29）

- 实现：`crates/oink-clipboard/src/linux/shape.rs`（XFixes SetWindowShapeRegion(ShapeInput) 空/默认切换）；`linux/dnd/input.rs`（CatcherInput 状态机+单测，run.rs 拆分产物）；`linux/dnd/run.rs` 薄接线（held/own 强制、初始 catcher map 前应用空区域）；`linux/x11.rs` `select_raw_button_events`（XI2 门铃，guard 随 run 存活）。
- 门禁：`build-support/linux_dnd_windowcache.py`（GetWindowAtPointImpl 复刻，含 bounding+input 双区域）+ `build-support/linux_phase5_catcher_shape_scenarios.py`（T1 门：静止穿透/静止 walk 跳过/按住即命中/释放还原）。
- 红证据（未修复代码）：`static click must reach the window below; got []`（strip 内 press/release 均被 catcher 吃掉）。
- 绿证据：T1 门 3/3；phase5 套件 8/8（含 5 个 catcher 场景）；same-server / ghost(3) / trace 全过；chrome-target-text-drop 过（chrome 源 3 行 BLOCKED=XTEST 平台限制已登记）；单测 296 中 6 失败全为登记基线。
- **环境坑（累计登记）**：①libXext `XShapeGetRectangles` 对显式空区域返回 NULL（语义=空区域，不是"无 shape"）；②ctypes POINTER 索引返回缓冲区视图，XFree 后成悬空内存（须深拷贝）；③FOCUS→DOWN 映射竞态（press 落 root，签名 `press:0 raw_down:1`）由 `wait_mapped`（map_state==2 轮询）修复；④9bca908 全边缘条几何后套件坐标须在条带内（CATCHER_POINT/RESUME_POINT=(640,795)/(700,795)）；⑤中途失败遗留 XTEST 按住状态会级联毒化后续场景（runner finally `xdotool mouseup 1`）；⑥`linux-native-test.py` 不透传自定义 env（OINK_DND_TRACE_STDERR 须在会话内设置）；⑦app 套件 `--suite all` 连跑 Firefox 源偶发失败为已知 flake，单跑 `--suite firefox` 为准。
