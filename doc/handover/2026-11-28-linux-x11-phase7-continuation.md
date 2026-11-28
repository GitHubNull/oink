# Linux X11 阶段 7 交接 · 阶段 5/6 验收收尾与阶段 7 续作（第十二轮）

## 0. 一句话状态

**阶段 1–6 已实现并收口；阶段 5/6 真实会话验收于 2026-11-27 按用户决定收尾（A1–A7、B1/B2/B5、C1–C3、D1/D2、F1–F5、G1–G4、H 通过；C4 登记受限；B3、E/30 分钟负载、F6 按用户条件暂缓）。** 本轮 8 个验收修复已提交，并随 `ec69bb7..6827051`（25 个提交，含上游 v0.3.6/v0.3.7 合并）于 2026-11-28 经用户当次授权推送到公开 fork `GitHubNull/oink`；HEAD `6827051` = `origin/main`。**阶段 7（协议、设置与桌面配套）与阶段 8（Linux 打包/安装）均未开始。**

## 1. 仓库、环境与 git 状态

- 仓库：`/home/wgh/dev/cross_platform_app/oink`，分支 `main`，HEAD `6827051`，工作区干净，stash 为空；未创建任何 tag/release。
- 远端：`origin` = `git@github.com:GitHubNull/oink`（**公开仓库**，commit 内容勿写入内网地址/主机名/凭证）；`upstream` = oinkvm/oink。辅助分支 `merge/upstream-v0.3.7`（`f35b752`，worktree `../oink-merge`）内容已在 main 中，可忽略。
- 授权口径：2026-11-27/28 的推送授权**仅限当次**；后续 push/合并/发版必须重新取得用户明确授权。
- 基线环境：Linux Mint（Cinnamon，X11；真实会话 `DISPLAY=:0`）；12 核 / 31 GiB；Node v24；Rust stable；私有 Xephyr 供探针使用。
- 持久证据（gitignored，仅存磁盘）：`.release-tools/linux-probes/phase5-gate-2026-11-21/w7/`、`.release-tools/linux-probes/phase6-gate-2026-11-23/w7/`；本轮机禁汇总 `phase6-gate-2026-11-23/w7/gates/final-gates-2026-11-27.txt`，12 条登记失败名单 `phase5-gate-2026-11-21/w7/gates/failed-names.txt`。

## 2. 任务表

### 2.1 验收遗留（不阻塞阶段 7，按用户条件恢复）

| ID | 内容 | 状态 / 下一步 |
|---|---|---|
| B3 磁盘满 | 延期：用户 2026-11-27 无制造磁盘满的条件；有环境后按阶段 5 清单补测 |
| E / H 30 分钟混合负载 | 用户决定暂不测；退出清理由 H 已实证（进程/挂载/模块全 0） |
| F6 Firefox 文件源 | 需第二台发送端，用户暂缓；Chromium 合成源/Firefox 文件源为登记限制 |
| C4 Linux→Win 浏览器拖拽 | **受限**：Linux 侧浏览器 XDND 源从未进入捕获（诊断窗口内只有 Nemo 文件拖拽 `kind_mask=17`，无 `PlatformEvent Detected`）。下一步：在 pickup/catcher 侧加**不含正文**的结构化记录后请用户复测，再定性 |
| Win→Linux 拖拽虚影 | 缺口：Linux 目标端 `set_target_image`/`update_target_image` 为空实现（`crates/oink-clipboard/src/dnd.rs:417`、`:420`），Win/mac 目标端有文件虚影；不影响落盘，可随阶段 7 补 |
| D1 真实安装态自动注册 | 注册门逻辑已修（`6827051`），但调试栈按设计不注册；需阶段 8 打包安装后验证 |
| D3 口径 | 现为静态 shell 集成（与 Windows 同口径：安装且开关开保留，卸载/关闭清除，退出不清除）；若要求“退出即移除”需两平台一起改，先请用户决策 |

### 2.2 阶段 7（全部未开始）

计划正文：`doc/linux-x11/plan.md` §7。顺序建议：

| ID | 范围 | 状态 | 入口 |
|---|---|---|---|
| P7-1 | `ClipPlatform`/native MIME 真实 Linux 分支，修所有二分平台假设；Unknown 不得凭相等关系获得解码权限 | 未开始 | `crates/oink-foundation/src/clipboard.rs`（LinuxAtom 臂阶段 5 已建）、`crates/oink-clipboard/src/negotiation.rs`、`wire.rs` |
| P7-2 | v1 字段编号保留；Linux↔Windows portable formats/文件 namespace/音频契约互通；新字段有旧版本解码测试 | 未开始 | wire 转换与协议测试 |
| P7-3 | `InputTransform`、路由/API 编解码、前端类型与映射编辑 Linux 目标；默认不套用 Mac Command 语义 | 未开始 | `crates/oink-foundation/src/input_transform.rs`（430 行，Linux 目标待补）、`apps/oink/src/api/types.ts` |
| P7-4 | 按真实能力修正设置与视图（布局/热键/输入映射/剪贴板/文件/音频/麦克风/配对/缓存/诊断/语言/托盘/登录项） | 未开始 | `apps/oink/src/settings/model.ts`、`settings/SettingsPage.tsx`、`window/Upgrade.tsx` |
| P7-5 | `oink-autostart` XDG autostart desktop entry；仅用户显式操作登记；查询以磁盘真实状态为准 | 未开始 | `crates/oink-autostart/src/lib.rs`（576 行，无 Linux 臂） |
| P7-6 | 本地诊断导出、IPC/snapshot、隐私控制复用；Linux 原生崩溃信号有界数值记录（不输出内存/按键/剪贴板/音频）；仅隔离子进程验证 | 未开始 | `crates/oink-crash/src/{lib.rs,capsule.rs,local.rs}` |
| P7-7 | Linux 更新：明确告知无在线 feed；本地包升级先安全退出再交系统安装器由用户授权；**不建在线自动更新服务** | 未开始 | `crates/oink-agent/src/update.rs`（878 行，无 Linux 臂） |

阶段 8（Linux 打包/DEB、安装态验证、D1 自动注册复核）见 `doc/linux-x11/plan.md` §8，同样未开始。

## 3. 本轮修复提交（已推送）

| commit | 内容 | 关联 |
|---|---|---|
| `84496df` | 本机键盘 Esc 取消对端托管/待处理拖拽（`dnd_escape` 接受 local，释放远端静默按住；2 回归测试） | C3 |
| `27daf6c` | dnd 交接测试 rustfmt 回填 | 门禁 |
| `6827051` | Nemo 注册门改由后端解析兄弟 GUI `oink` + 同目录 `installed.json`（7 单测） | D1 |
| `d4ab6e2` | 屏幕边缘夹持时的原生拖拽交接（Linux→Windows 误取消/探针竞态） | C1/C2 |
| `e62dde3` | 退出先强取消 FUSE 在途读再 shutdown；退出卸载虚拟麦 | H/G |
| `91d90da` | agent 停止时卸载剪贴板桥接共享 | H |
| `7ec35d9` | FUSE 索引提供目录与符号链接属性 | B1 |
| `3932a36` | 文件列表无可读根时 capture 显式失败（不伪造） | A3/B2 |
| 更早 | `e2ac877` 分块复制、`c6d2f66` 隐私标记映射、`7fae0a1` pulse teardown、`6402649` 投影字节、`55bb882` Nemo 写入器对齐等（随同一推送上远端） | A/B/D |

产品代码定位（便于核对）：`crates/oink-routing/src/router/dnd.rs:1564`（`dnd_escape`）、`crates/oink-agent/src/paste_file/linux.rs:17`（`apply_in`）、`:42`（`packaged`）、`6827051` 的两条注册单测同文件 `#[cfg(test)]`。

## 4. 已验证证据（2026-11-27/28）

全量门禁（汇总 `.release-tools/linux-probes/phase6-gate-2026-11-23/w7/gates/final-gates-2026-11-27.txt`）：

```bash
cargo fmt --all -- --check                                        # rc=0
bounded cargo clippy --locked --workspace --all-targets -- -D warnings  # rc=0，零告警
cargo test --locked --workspace --no-fail-fast                    # rc=101；12 failed 与登记基线逐字一致（BASELINE-MATCH，零新增）
cd apps/oink && npm run typecheck && npm test && npm run build    # 0 TS 错误；108 文件 / 1598 测试；build rc=0
python3 -m unittest discover -s build-support -p 'test_linux*.py' # rc=0
```

真实会话验收（清单已回填，证据目录同上两处 `w7/real-session-checklist.md` 及其旁证）：

- 阶段 5：A1–A7 通过（xclip/浏览器/LibreOffice，10 MiB 双向 INCR）；B1/B2 通过（634 MB 多文件+mtime、取消零残留、源消失显式 ENOENT）；B5 通过（两个 FUSE 挂载在驻时 Nemo 侧栏亦无 oink 入口；正常退出后进程/挂载/`/run/user/1000/oink/mounts` 全 0）；C1/C2 通过（用户真实手势）；C3 通过（5 次本机 Esc 均产生 Cancel+SourceCancel，Windows 侧 9 条 `CatcherLost`+`Released` 无落盘）；D1/D2 通过（用户经 Nemo 菜单落盘 740 B/333 B）。
- 阶段 6：F1（用户听感双向）、F2（12 次输出切换 + 11 轮 null-sink 热插拔零崩溃）、F3（用户听感+自动化）、F4（Linux 设计隐藏“本地同时播放”，截图确认）、F5（pipewire 重启约 2 s 自愈）、G1–G4（物理拔插、界面黄色三角、`oink_input` 对端可见、外国消费者 ≤2 s）、H 退出清理通过。
- 关键设计定性（勿再当缺陷）：主界面“灰色显示器+斜杠”磁贴 = 对端**离线占位**（双向对称，`apps/oink/src/arrange/Arrangement.tsx:688`；paused 为暂停图标），不是 Nemo 残留入口；Nemo/GVfs 本来就不列原始 FUSE 挂载（无 `x-gvfs-show`），B5 的验收口径是挂载/进程/目录核查。
- 二进制：`target/debug/oink` 23:03 以 `--features custom-protocol` 重建；`oink-agent`/`oink-backend` 22:15，cargo 指纹与 HEAD 源码一致。

未验证项单列（非缺陷）：B3、E/30 分钟负载、F6、C4 出向专项、Win→Linux 拖拽虚影、D1 安装态注册（见 §2.1）。

## 5. 接手先做的只读核验

```bash
cd /home/wgh/dev/cross_platform_app/oink
git log --oneline -5                     # HEAD 应为 6827051 或其后继
git status --short                       # 应干净
cargo fmt --all -- --check
bounded() { systemd-run --user --scope --quiet -p MemoryMax=4G -p CPUQuota=200% -p TasksMax=1024 timeout "$@"; }
bounded 3600 cargo clippy --locked --workspace --all-targets -- -D warnings
python3 -m unittest discover -s build-support -p 'test_linux*.py'
```

全量 `cargo test` 不加 bounded（`oink-agent` rustc 峰值 >4 GiB 会 OOM 死循环）；基线为 12 条登记失败，零新增才算绿。前端：`cd apps/oink && npm run typecheck && npm test && npm run build`。

## 6. 环境手册

- **构建顺序**：先 `cd apps/oink && npm run build`，再 `cargo build -p oink-ui --features custom-protocol --bin oink`（**必须带 feature**：`cargo test`/`clippy` 会把 `target/debug/oink` 覆写成无 feature 版本，webview 回落 devUrl `http://localhost:1440`，无 dev server 时窗口永不现身），再 `cargo build -p oink-agent --bins`。UI 二进制 mtime 必须晚于 `dist/index.html`。
- **限额**：每条 Bash 都重新定义 `bounded()`（见 §5）；原生探针、受控构建用限额，全量 workspace 测试除外。
- **真实会话验收**：`DISPLAY=:0`、由**用户**执行；严禁 agent 向真实桌面注入合成键鼠或 grab 键盘。原生探针：`DISPLAY=:0 python3 build-support/linux-native-test.py --timeout N -- <cmd>`，串行、私有 Xephyr 自动分配。
- **C 探针**：`$(pkg-config --cflags --libs x11)` 放在源文件之后（`--as-needed` 会丢弃前置库）；DnD roles 六源必须与当前源码**同批**构建（阶段 5 后 FIELDS 扩至 11–17，旧二进制不兼容）；XRes 头/库用 `.release-tools/xres-sysroot`；链接 `-lXext` 收尾。
- **网络**：`https_proxy=http://127.0.0.1:7890`；git HTTPS 被 RST 时用 `git@github.com:GitHubNull/oink.git`。
- **私有 PipeWire 栈关键事实**（阶段 6 实证）：① 录音流 pw 节点名=客户端名（统一 `oink-microphone`）；② 无 session manager 时流永不自动链接，探针层用 core socket+PortConfig+pw-link 显式接线；③ 一流断开带走全部脉冲流节点；④ teardown 必须 disconnect 后有界等 `Terminated` 再 `mainloop.stop()`；⑤ 写回调先于 `connect_playback` 安装；⑥ 真实会话无声先查 `pactl get-default-sink`，可听输出为 Built-in 线缆输出；崩溃残留 `oink_mic`/`oink_input` 须手工 unload。
- **Nemo 集成**：调试栈按设计不注册动作；临时手工动作放 `~/.local/share/nemo/actions/`、Exec 指向 GUI `oink`，重启 Nemo 生效，下次调试后端启动会按设计清除。
- **日志**：Oink 日志时间戳为 UTC（Z），用户在本机 UTC+8；对照用户口述时间先 +8。
- **Windows 端**：由用户操作（非提权 PowerShell 5.1；服务 `OinkInput`，后端 `oink.exe --service`；默认输出 Realtek HD 2nd；可用 Set/Get-Clipboard、SoundPlayer 造音源）。agent 只给零占位符命令，不代跑交互步骤，不记录凭证。
- **长后台任务**：显式 `timeout=7200000`；管道会吞 exit code，验证用日志/结构化记录；tail 监控只匹配 ERROR/panic。

## 7. 已知坑与平台限制

- 私有 PipeWire 栈（无 session manager）的异常不预期出现在真实 Cinnamon；真实会话复现则单独上报。
- Linux 源端静音不支持（monitor 捕获无端点租约）——界面隐藏为设计，登记不改写。
- Xephyr 无合成器；观感证据必须真实会话；触摸/手势 BLOCKED（硬件不可得）。
- Nemo/GVfs 不列原始 FUSE 挂载；主界面灰色斜杠磁贴=对端离线占位（设计）。
- 单文件 ≤500 行硬门禁；新增探针文件须加入 `test_linux_dnd_scenarios.py` 名单。
- W2 类探针对宿主残留敏感：手测过的 `target/debug/oink`/`oink-backend` 必须清干净（`pkill -f '[o]ink'` 防自匹配），否则 `no_residual` 红灯。
- 多 bin 仓“已验证”前逐个核对**实际运行二进制**的 mtime/指纹；干净构建后 live 演示前先确认 custom-protocol。
- `/tmp` 证据不持久（本轮已被系统清理）：重要输出写 `.release-tools/...`。
- 用户可感行为的修复遵循“**先复测再提交**”；用户报告的观察即事实，换层级取证而非要求重复验证。

## 8. 用户红线与禁止事项（继续生效）

不 sudo、不安装系统包（可用 `apt-get download` + `dpkg-deb -x` 建本地 sysroot）；不改 CI/GitHub Actions；不 tag、不发 Release；推送/合并/发版须当次明确授权；不记录真实按键内容、剪贴板正文、音频正文、凭证（证据只记结构化状态/尺寸/计数/SHA-256/RMS/nonzero）；保留红证据；原生限额 4 GiB/CPU 200%/TasksMax 1024；严禁向宿主 `DISPLAY=:0` 注入合成键鼠或 grab 真实键盘；真机危险操作只验证状态；破坏性操作须用户点名；不删除 bait 文件；对话与产品 UI 默认中文。

## 9. 验收标准（DoD）与待用户确认项

- 每个工作波次 DoD：scoped 测试 → fmt/clippy `-D warnings` 零告警（含存量）→ 全量 workspace 测试仅 12 条基线失败 → 前端 typecheck+vitest+build → Python 探针单测 → 原生探针/证据落盘 → 本地提交；推送另行授权。
- 本轮验收已按用户决定关闭；阶段 7 以实现与门禁为主，不再重跑阶段 5/6 已通过项。
- 待用户：B3 条件、E/30 分钟负载、F6 第二发送端、C4 仪器化后复测、阶段 8 安装态验证、D3 是否要求“退出即移除”。

## 10. 交接记录

| 时间 | 代理 | 范围 | 结果 |
|---|---|---|---|
| 2026-11-23 | Qoder（第十轮） | 阶段 6 W1–W7 | 系统音频/麦克风实现完成，门禁与探针全绿 |
| 2026-11-27 | Qoder（第十一轮） | 阶段 5/6 真实会话验收 | A/B/D、F1–F5、G1–G4、H 通过；8 处修复提交；C4 受限；证据回填两份清单 |
| 2026-11-28 | Qoder（第十二轮） | 验收收尾、推送与交接 | 门禁全绿（12 基线零新增）；25 提交推送 `GitHubNull/oink`（HEAD `6827051`）；stash 清空；本文档 |