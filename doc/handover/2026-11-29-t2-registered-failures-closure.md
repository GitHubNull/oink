# T2 十条登记失败清零记录（2026-11-29）

登记名单 `.release-tools/linux-probes/phase5-gate-2026-11-21/w7/gates/failed-names.txt`
从 12 行（10 实 + 2 陈旧）降到 **0 行**。逐条红证据 → 定性 → 修复如下。

## 1. rename 身份簇（3 条，缺陷 → 产品修复 fail-closed）

- 红证据：`grants::tests::…durable_grant…`、`linked::tests::…acquired_files_survive…`、
  `transfer` 持久读测试在 Linux 上重命名后仍按记录路径读到**替换文件**内容。
- 定性：缺陷。macOS 用 NSURL bookmark、Windows 用 volume+fileID 跨重启跟随重命名；
  Linux 无任何持久解析器，旧行为把记录路径上的**新对象**当原对象读（身份混淆）。
- 修复：`content/grants/location.rs` resolve() 的 NotFound 兜底加 cfg 守卫——
  无 bookmark/fileID 解析器的平台上，仅当当前对象 identity == 记录指纹 identity 才
  接受路径兜底，否则 `Unavailable::Superseded`。测试按平台分臂断言
  （macOS/Windows 跟随重命名；Linux fail-closed Superseded）。

## 2. grants directory_nodes（NoSuchItem vs Permission，过期断言）

- 定性：平台语义差异。macOS/Windows bookmark 可解析 rename-out 的逃逸目标 →
  Permission；Linux rename-out 与删除不可区分 → NoSuchItem。测试 cfg 分臂并注释。

## 3. namespace/local external_links（陈旧断言）

- `page.entries.len()` 非 macOS 期望 1 是 0.3.0 时代残留；外部 symlink 现经
  Followed 守卫在全桌面平台跟随 → 统一期望 2。

## 4. received.rs NFC（真实规范化缺陷）

- 红证据：`e\u{301}` 组合序列 `starts_with("é ")` 失败。
- 修复：`received.rs` Linux normalized_name 臂改 `value.nfc().collect()`
  （新增 unicode-normalization 依赖，锁内 0.1.26）。

## 5. UDP 探针对（2 条，真实 Linux 平台缺陷）

- 红证据：`manual_query_closed_udp_port…` / `expired_service_budgets…` 均
  `Elapsed(())`（1s 包装超时）；strace：connect+一次 sendmsg（QUIC Initial）后
  **零 recvmsg、零 ECONNREFUSED**；关键帧 `epoll_wait → {EPOLLOUT|EPOLLERR}`
  事件已投递但 recv 永未被驱动。
- 定性：缺陷。Linux 把 connected-UDP 的 ICMP port-unreachable 以
  EPOLLERR（无 EPOLLIN）上报 → tokio 只置写就绪 → quinn 驱动器 poll_recv
  永远 Pending → 错误队列无人读取；macOS 经 recv 路径同步 surfaced 故通过。
- 修复（不动共享 socket 错误政策）：
  - `link/probe_socket.rs`：Socket 持有 `try_clone()` 的第二描述符，
    新增 `take_pending_error()`（getsockopt SO_ERROR，只消费挂起错误）。
  - `link/runtime.rs`：probe drain 追加 `.or_else(take_pending_error)`；
    `next_deadline()` 在有 pending probe 时叠加 20ms 轮询上限
    （`link/mod.rs` `PROBE_ERROR_POLL`），因为没有任何唤醒源为该错误敲门。
- 验证：两测试 0.04s 内 Refused（loopback ICMP 在 sendmsg 返回前已入队，
  首次 drain 即命中）。

## 6. diagnostics dr_thread（真实 Linux 平台缺陷，非时序 flake）

- 红证据：trace.rs:1642 `dr_thread > 0` 恒假。
- 定性：缺陷。`oink-foundation/src/drag_trace.rs` thread_info() 的
  非 Windows/macOS 臂是硬编码 `(0, 0, -1)` 桩——Linux 从未填充线程身份。
  （计划假说"固定 sleep 竞态"被红证据推翻。）
- 修复：`libc::gettid()` 填充 dr_thread，tid==pid 判定 dr_main；apartment 无
  COM 恒 -1。oink-foundation 新增 libc 依赖（锁内既有传递依赖 0.2.191）。

## 7. exit_child（采集假阳性，非真实失败）

- 红证据（W7 日志 4887–4915 行）：`fatal_host_panic_keeps_crash_recovery`
  的子进程（故意 panic 夹具）继承父测试进程输出流，其 libtest
  `failures: exit_child` 块混入 workspace 日志 → 名单采集误判。
- 修复：父测试 piped 捕获子进程输出，`wait_with_output()` 后断言
  `!status.success()` **且** stderr 含 "synthetic fatal host panic"
  （断言更强、日志不再泄漏 FAILED 块）。

## 8. two_nodes echo ×2（陈旧登记）

- 此前已修复，本轮复跑确认通过 → 从名单删除。

## 门禁终态

- `cargo test --locked --workspace --no-fail-fast`：**0 failed**（名单清空）。
- fmt / clippy -D warnings：零告警。
