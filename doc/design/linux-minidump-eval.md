# Linux 崩溃栈采集评估（T9）：minidump 还是增强胶囊

2026-11-29 · 差距收口 W7 交付物。评估结论驱动：评估说 go 才实现；本文不含实现代码。

## 1. 现状：三平台崩溃证据不对称

| 平台 | 采集机制 | 有栈帧？ | 身份绑定 |
|---|---|---|---|
| Windows | `oink-crash/collector.rs` 独立采集子进程写 minidump；`windows.rs` 进程内 last-chance 数字兜底；`dump.rs` 本地解析 minidump → 类型化 SafeCrash（帧 = ImageSlot+offset+debug_id） | ✅ | PE CodeView（debug_id+age） |
| macOS | 系统写 .ips；`macos.rs` 做可归因投影（仅授权生命周期内的 .ips 才提取） | ✅ | Mach-O UUID（`executable_uuid`） |
| **Linux** | `linux.rs` 致命信号数字胶囊：无锁 signal handler，`pwrite` 固定尺寸记录（MAGIC `OINKCR03`，128B 基础 + panic 源文件扩展），SA_RESETHAND 重抛保持原死亡语义 | ❌ **只有 signal 号 + 构建身份 + Rust panic 位置** | 无（见 §4 前提缺口） |

Linux 崩溃报告因此只能说「agent 在 build X 收到 SIGSEGV」，没有任何栈。定位崩溃只能靠复现。

隐私架构（三平台一致，不可破坏）：原始内存/寄存器/符号名永不出本机；跨进程/上报的只有类型化投影（帧 = 模块槽位 + 模块内偏移 + debug_id），符号化发生在离线侧，靠构建时 `build-support/report_manifest.py` 生成的 manifest 绑定 debug_id → 构建产物。

## 2. 共享前提缺口（无论选哪个方案都要补）

1. **ELF 身份**：`report_manifest.py` 只有 Mach-O/PE 两臂（W4 已登记此缺口）；`oink-telemetry capture.rs` 的 `Image.debug_id [u8;16]` 没有 Linux 生产者。需要：读 ELF `NT_GNU_BUILD_ID`（通常 20 字节 SHA-1）→ 映射进 16 字节（截断前 16 字节并在 manifest schema 注明映射规则；不引入新字段）。
2. **text 段基址口径**：Mach-O 臂强制 `__TEXT` 基于镜像头；ELF 需定义等价物（首个 PT_LOAD 可执行段的 vaddr，通常是 PIE 基址 0）——帧偏移统一为「运行时 IP − 模块加载基址」，与 Windows/Mach-O 的 offset 口径一致。

## 3. 方案对比

### A. google-breakpad（C++）
- 优点：信号处理器内写 .dmp 的异步信号安全设计成熟；产出与 Windows 相同的 minidump 格式，`dump.rs` 概念上可复用（但 `dump.rs` 的 `executable_image` 是 PE CodeView 导向，ELF 模块身份仍需新臂）。
- 缺点：**引入 C++ 构建链**（当前 crate 构建纯 cargo，仅个别 `cc` 依赖）；vendored 代码量大；license 需过 deny；与「信号 handler 无分配」的现有胶囊纪律相比是另一套信任模型。构建复杂度与收益不成比例。

### B. crashpad（Chromium，C++）
- 更重（out-of-process handler、IPC），面向多进程应用套件。单进程 agent 用不上其架构红利。排除。

### C. `minidump-writer`（纯 Rust，rust-minidump 组织，Firefox 同款）
- 优点：纯 Rust、MIT/Apache；输出 .dmp 与既有 `minidump` reader 配对；能拿全线程栈。
- 缺点：**崩溃后进程内运行要做分配与 /proc 读取**——分配器损坏时死锁风险真实存在（Firefox 接受此风险）；更稳的用法是「启动时预 fork 助手 + `PR_SET_PTRACER` 放行 + 崩溃时管道唤醒助手 ptrace 读父进程」，但这引入常驻第二进程与 ptrace 面（yama scope 交互、容器/加固环境可能拒绝）。`dump.rs` 仍需 ELF 臂。

### D. 增强胶囊：帧指针回溯（推荐）
- 机制：构建期 `RUSTFLAGS=-Cforce-frame-pointers=yes`（Linux target 专属，build.py per-target flags 已有挂点）；handler 内沿 RBP 链走 ≤32 帧，只读栈内存、零分配、零锁——与现有 handler 纪律同级；模块基址在 **arm 时**（正常上下文）从 /proc/self/maps 读好主二进制基址存入 Armed；帧以「主模块内偏移」编码进胶囊扩展区（OINKCR04：32×u64 + 计数 + 校验）；越出主模块的帧记为 Unknown 槽位或直接截断。
- 符号化：本仓 release 已带 `debug=1`（行表在二进制内），偏移 + 既有 manifest 机制即可离线 addr2line；依赖 crate 同受 RUSTFLAGS 覆盖（workspace 级 flags 作用于全部依赖）。
- 优点：**无新依赖、无新进程、无分配器风险**；完全落在既有 capsule→recover→投影管道内；隐私口径天然一致（只有主模块偏移，libc/显卡驱动帧不过界）。
- 缺点：① 帧指针开关带来 ~1–3% 运行时开销（x86_64，全 workspace 重编）；② 遇不保留 FP 的代码（手写汇编、部分 C 依赖、JIT）链断——但我们关心的是自家 Rust 帧，链断点之后的 libc 帧本来就要丢弃；③ 栈被踩坏时走查可能二次 fault——SA_RESETHAND 已恢复默认处置，二次 SIGSEGV 直接死，胶囊可能半写（校验和兜底，recover 拒收半写记录，与现状一致）；④ 单线程栈（崩溃线程）——没有全线程视图。

### 否决项说明
不引入「崩溃时 exec 外部工具」（gdb/eu-stack）：依赖目标机环境、行为不可审计、违背本地固定格式原则。

## 4. 建议

**Go，走 D（增强胶囊），C 保留为升级路径。** 理由：D 以最小信任面补上「零栈」这个最大缺口；若后续证明需要全线程栈/外来模块帧（例如崩溃频发于 X 回调深处），再评估 C 的 ptrace 助手模型。A/B 因 C++ 构建链成本否决。

D 的实施切片（供未来执行波参考，本轮不实现）：
1. build.py Linux target 加 `-Cforce-frame-pointers=yes`（per-target native_flags 挂点已存在）；记录性能口径（对比基准可选）。
2. capsule.rs：OINKCR04 版本化扩展（帧数组区 + 校验），recover/投影同步，旧 OINKCR03 记录仍按现规则回收（版本字节已隔离）。
3. linux.rs：arm 时解析 /proc/self/maps 取主模块基址（一次性、正常上下文）；handler 走 RBP 链（≤32 帧、对齐检查、向低地址单调检查防环）。
4. report_manifest.py ELF 臂 + build-id→16B 映射（§2，共享前提，独立可交付）。
5. 测试：故障注入二进制（深递归 + 已知函数名）→ 胶囊帧序列与 addr2line 离线符号化对拍；半写/坏校验拒收回归；`debug=1` 行表存在性断言。

工作量粗估：切片 1–3 约 300–400 行（含测试），切片 4 约 120 行 Python + 测试。风险最高点是 RBP 走查的防御性检查（坏 RBP 不二次踩雷），用故障注入矩阵覆盖。

## 5. 评审点（需用户拍板）

- **A. 帧指针开销**：全 workspace release 加 `-Cforce-frame-pointers=yes`，x86_64 典型 1–3% CPU 开销换崩溃栈。可接受？（备选：只给 oink-agent/oink-backend 两 bin 所在闭包加——但 RUSTFLAGS 是构建全局的，按 target 区分需在 build.py 分两次构建，复杂度换不来收益，不推荐。）
- **B. 隐私口径确认**：胶囊帧只含主模块内偏移（libc/驱动帧丢弃），与「无内存/寄存器出机」原则一致——确认此口径即可开工。
