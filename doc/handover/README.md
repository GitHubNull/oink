# 任务转交文档

本目录保存跨会话、跨 AI 编程代理的任务转交记录。每份文档必须自包含：接手者不需要本目录之外的历史对话。

## 命名与结构

- 文件名：`YYYY-MM-DD-<范围>-<主题>.md`，例如 `2026-11-17-linux-x11-port.md`。
- 新转交新建文件，**不要覆盖或删除旧文件**；旧文件是当时状态的快照。
- 长期计划正文放在 `doc/linux-x11/plan.md`（或对应领域目录），实施记录追加到计划文件，不要只留在对话里。
- 本 README 的索引表在每次新增交接文档时更新。

## 每份转交文档至少包含

1. 日期、仓库、基线环境、当前 HEAD 与 git 状态。
2. 一句话状态，明确“已完成 / 进行中 / 未开始”，禁止把探针或编译通过写成产品功能通过。
3. 任务表：ID、范围、状态、证据或下一步。
4. 已验证证据：命令、结果、日志路径；未验证项单列。
5. 产品代码现状：按 crate/文件给 `path:line` 证据和缺口。
6. 环境手册：工具链路径、依赖检查、隔离测试入口、代理、资源限制、构建/验收命令。
7. 已知坑与平台限制。
8. 用户红线与禁止事项。
9. 验收标准（DoD）与待用户确认项。
10. 交接记录表（日期 / 代理 / 范围 / 结果 / 产物）。

## 索引

当前续作入口：[Linux 登录前（pre-login）键鼠共享实施交接](2026-12-10-linux-prelogin-handoff.md)（分支 `feat/linux-prelogin`，代码与自动化门禁完成，MDM 真机验收待用户执行）。此前阶段 1–8 与差距收口 W1–W8 记录见 [第十四轮交接](2026-11-29-linux-x11-gap-closure-handoff.md)（0.3.8 已发布）。

| 日期 | 范围 | 文档 | 状态 |
|---|---|---|---|
| 2026-11-17 | Linux X11 桌面完整适配 | [2026-11-17-linux-x11-port.md](2026-11-17-linux-x11-port.md) | 进行中：机制探针大部分通过；产品实现未开始 |
| 2026-11-17 | Linux X11 阶段 2 机制门槛（第二轮） | [2026-11-17-linux-x11-phase2-continuation.md](2026-11-17-linux-x11-phase2-continuation.md) | 历史快照：GTK DnD/输入矩阵/音频 route+restart 通过 |
| 2026-11-17 | Linux X11 阶段 2 Qt 夹具验收后续作（第三轮） | [2026-11-17-linux-x11-phase2-qt-continuation.md](2026-11-17-linux-x11-phase2-qt-continuation.md) | 历史快照：Qt/GTK 文本矩阵已验收（代码 2d2061a） |
| 2026-11-20 | Linux X11 阶段 2 A2–F 分波与 F 用户实证（第四轮） | [2026-11-20-linux-x11-phase2-af-waves.md](2026-11-20-linux-x11-phase2-af-waves.md) | 历史快照：A2/B/C/D/E 与 FUSE、真机麦克风、物理按键、锁屏完成；触摸类 BLOCKED，阶段 2 未通过，产品未开始 |
| 2026-11-20 | Linux X11 阶段 2 收口状态与后续开发（第五轮） | [2026-11-20-linux-x11-phase2-closure-handoff.md](2026-11-20-linux-x11-phase2-closure-handoff.md) | 历史快照：除触摸类外全部收口；阶段 2 门槛随后按用户书面例外关闭（见 plan.md），阶段 3 实施中 |
| 2026-11-21 | Linux X11 阶段 3 W1–W3 完成与 W4 待办（第六轮） | [2026-11-21-linux-x11-phase3-w3-handoff.md](2026-11-21-linux-x11-phase3-w3-handoff.md) | 历史快照：W0–W3 完成并推送（72e22a2）；W4 随后完成 |
| 2026-11-21 | Linux X11 阶段 3 收口（第七轮） | [2026-11-21-linux-x11-phase3-closure.md](2026-11-21-linux-x11-phase3-closure.md) | 历史快照：阶段 3 完成；C4 `9de8223` 与验收记录 `a2ab43c` 已推送，真实会话托盘已由用户确认 |
| 2026-11-21 | Linux X11 阶段 4 续作（第八轮） | [2026-11-21-linux-x11-phase4-continuation.md](2026-11-21-linux-x11-phase4-continuation.md) | 历史快照：阶段 4 当时未开始；W1–W5 随后完成并本地提交 |
| 2026-11-21 | Linux X11 阶段 5 交接（第九轮） | [2026-11-21-linux-x11-phase5-handoff.md](2026-11-21-linux-x11-phase5-handoff.md) | 历史快照：阶段 5 后续已完成并收口（6270bb6） |
| 2026-11-22 | Linux X11 阶段 6 交接（第十轮） | [2026-11-22-linux-x11-phase6-handoff.md](2026-11-22-linux-x11-phase6-handoff.md) | 历史快照：阶段 6 后续已完成并收口 |
| 2026-11-23 | Linux X11 阶段 7 交接（第十一轮） | [2026-11-23-linux-x11-phase7-handoff.md](2026-11-23-linux-x11-phase7-handoff.md) | 历史快照：阶段 6 已完成；真实会话验收随后完成 |
| 2026-11-28 | Linux X11 阶段 7 续作（第十二轮） | [2026-11-28-linux-x11-phase7-continuation.md](2026-11-28-linux-x11-phase7-continuation.md) | 历史快照：验收收尾、门禁全绿、已推送（6827051） |
| 2026-11-28 | Linux X11 阶段 8 交接（第十三轮） | [2026-11-28-linux-x11-phase8-handoff.md](2026-11-28-linux-x11-phase8-handoff.md) | 历史快照：阶段 8 构建/菜单/autostart 后续完成 |
| 2026-11-29 | Linux X11 差距收口（第十四轮） | [2026-11-29-linux-x11-gap-closure-handoff.md](2026-11-29-linux-x11-gap-closure-handoff.md) | 历史快照：W1–W8 全收口、T12-a 跟随修复、900008→900009 复测通过；0.3.8 已发布（v0.3.8 / e253290） |
| 2026-12-10 | Linux 登录前键鼠共享 | [2026-12-10-linux-prelogin-handoff.md](2026-12-10-linux-prelogin-handoff.md) | 当前续作入口：`feat/linux-prelogin` 代码与自动化门禁完成；MDM 真机验收待用户执行 |

## 长期计划

- [Linux X11 桌面完整适配计划](../linux-x11/plan.md)：已批准的范围、8 个阶段、阶段门槛、验收矩阵与实施记录。
