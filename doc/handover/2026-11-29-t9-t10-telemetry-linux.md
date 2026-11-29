# W7 波次记录：T9 minidump 评估 + T10 telemetry/diagnostics Linux 平台值

2026-11-29 · 差距收口第七波。

## T9 — Linux 崩溃栈采集评估（仅评估，不含实现）

交付物：`doc/design/linux-minidump-eval.md`。

结论：**Go，走 D（增强信号胶囊），C（ptrace 助手）保留为升级路径**；A/B（breakpad/crashpad）因引入 C++ 构建链 + vendored 体量 + 信任模型切换被否决。D 以最小信任面补「Linux 崩溃零栈」这一最大缺口：`-Cforce-frame-pointers=yes` + OINKCR04 版本化帧数组扩展 + 信号 handler 走 RBP 链（≤32 帧、防御性检查）+ report_manifest ELF 臂。实施切片与工作量估计（约 300–400 行 Rust + 120 行 Python）已写入文档，**本轮不实现**；帧指针 1–3% CPU 开销等评审点待用户拍板。

## T10 — DiagOs / telemetry Platform 追加 Linux

四处编辑（全部 appended-only，不动既有编号/命名）：

1. `crates/oink-protocol/src/v1/dto/diagnostic_values.rs`：`open_enum!(DiagOs)` 追加 `Linux=3`。
2. `crates/oink-agent/src/diagnostics/wire_values.rs`：`oink_routing::Os` 映射 `Linux=>Linux`（原 `Linux=>Other`），删除「frozen enum 早于 Linux port」的过时注释；文件尾新增回归测试 `linux_keeps_its_own_diagnostic_os_identity`（走 `Value::wire()` 真实投影路径断言 Linux/Other 不再同值）。
3. `crates/oink-telemetry/src/model.rs`：`closed!(Platform)` 末尾追加 `Linux`（serde snake_case `"linux"`；按「只追加」纪律放 Unknown 之后）。
4. `crates/oink-agent/src/telemetry/projections.rs`：`platform()` 增 `Os::Linux => Platform::Linux` 臂（原落 `_ => Unknown`）；新增 `every_known_os_keeps_its_own_platform_dimension` 四臂全覆测试（此前正是 `_` 通配把 Linux 静默吞成 Unknown）。

### 旧端拒识方向安全论证

- **DiagOs（open_enum，线上）**：线格式 u32 编号，旧端读到 3 → `Unknown(3)` 优雅降级（`from_number` 兜底），新端读旧端 2 → Other。双向零拒绝。诊断包是可交换面，这是唯一过网的部分。
- **Platform（closed!，本地）**：oink-protocol 零引用（无 telemetry 依赖；PlatformPair 仅 oink-telemetry 内部；diagnostics wire_values 不引用 model::Platform）→ 不过网。仅存在于本地 telemetry 存储与同机构建导出物；旧构建读到 `"linux"` → serde 拒识整条（fail-closed），不会误归因为 macOS/Windows。反向（新读旧）无新值可遇到。
- 不追加的代价：platform_pair 维度把 Linux 舰队永久误归 Unknown，按平台统计崩溃率/输入时延失去意义（19823f3 阶段 8 W4「刻意不加」是该波范围决策，非原则禁令，交接 T10 复核结论=追加）。
- 先例：OsVersionClass::Linux 已按「胶囊显式编号、旧读者拒识」口径落地（capsule.rs Linux=4）。

## 门禁

- `schema_compatibility.py`：过（append-only 注册表校验，DiagOs 追加判合法）。
- `compatibility.py`（frozen-release-gate 模式，非 development-smoke）：基线 = v0.3.7 tag worktree 独立构建（`OINK_BASELINE_REVISION=v0.3.7 OINK_BASELINE_FROZEN=1`，sha256 `d9ec5571…a999`），HEAD peer 同树 release 构建。**1899 向量双向、14 协商矩阵、6 畸形帧拒收、0 扩展向量（枚举值追加不产生新消息分配）全过**。
- fmt / clippy -D warnings（oink-protocol + oink-telemetry + oink-agent）：零告警。
- workspace test 两轮（日志 /tmp/t1-wip/w7-gate-test{,2}.log）：
  - 第一轮 3472 passed / 2 failed——两个失败均为 `v1_golden` 快照测试（`schema.json`/`manifest.schema_sha256` 尚未包含 DiagOs=3）：本波备忘漏列夹具再生成步骤，门禁按设计拦截。处置：`v1-fixtures --append-compatible`（冻结纪律内追加：新增 `enum-DiagOs-3.hex`（字节 `03`）、`schema.json` +4 行、`manifest.json` +10/-1，既有夹具字节零改动），`v1_golden` 3/3 复绿。
  - 第二轮 3473 passed / 1 failed——唯一失败 `oink-clipboard content::grants::tests::atomic_save_rebinds_only_after_original_identity_is_gone`（`ContentError(Superseded)` @ tests.rs:538），裁定为**与本波无关的负载相关偶发**：① W7 未触碰 oink-clipboard；② 同代码第一轮该项通过；③ 隔离单跑 5/5 通过；④ W6 全量通过。机制疑点（select 重绑路径 grants.rs:1283-1286 的指纹二次读取比较）登记为 flake 观察项，复发即立项。
  - **复发结案（2026-11-29 深夜，`ab86b6b`）**：900007 收尾全量再触发一次 → 立项挖根因，机制非二次读指纹，而是**测试场景依赖文件系统巧合**：原测试在路径上原地删+重建替换文件，只有 fs 把刚释放的 inode 与同一粗粒度时钟刻度的 btime 交给替换文件时，`Location::matches`（ino+btime 相等）才把它当成"同一对象"走重绑分支；W2 fail-closed（`9007724`）已定 Linux 无 bookmark/file-ID 解析器时替换对象必须 Superseded，兄弟测试已按平台拆分，唯此测试未拆、靠 inode 复用巧合常绿，并行负载打破巧合即红。修复：替换文件改为**先在旁生成（身份与原件必然不同）再改名就位**，期望按平台拆分（macOS/Windows Gone 后重绑并读出、Linux Superseded），`location.rs` 过时注释同步修正。验证：隔离 15/15、oink-clipboard 全套 305 连跑 3 轮全绿、clippy 零告警；product 代码零改动（语义即 W2 决定）。
  - 口径：3474 个测试中 3473 个两轮均过，1 个已裁定 flake；快照修复后 v1_golden 绿。

## 遗留

- T9 D 切片实施另起轮次（评审点 A/B/C 待用户拍板：帧指针开销、OINKCR04 扩展、走查防御矩阵）。
- 存量已超 500 行的 wire_values.rs（897→910）/model.rs（963→964）为历史体量，行数门禁（G5 系列）只挂特定新文件范围，本次追加不触发；如实登记增量。
