# T8 Linux .deb 打包管线（W4 波次记录）

2026-11-29 · 差距收口 W4。目标：一条命令产出满足 `local_deb.rs` 契约的本地 .deb，替代阶段 8 交接 §9 的手工配方。

## 交付物

- `packaging/linux/deb.py`：组装 + 自校验。布局 /opt/oink（三二进制 + installed.json 回执）+ /usr/bin/oink 符号链接 + desktop 项 + hicolor 32/128/256/512 图标；`--root-owner-group`、755/644 归一。Depends = 三二进制直接 NEEDED ∪ dlopen 审计表（x11-dl 的 7 个 X 扩展库 ldd 不可见），逐 soname 显式映射包名，**未登记的 soname 直接失败**（fail-closed）。
- `packaging/linux/{control.template,oink.desktop,build-floor.json}` + 图标复用 `apps/oink/src-tauri/icons`。
- `build-support/build.py`：TARGETS 扁平元组 → per-target 描述结构（roles/binary_suffix/packages/native_flags/split_debuginfo/packager/version_scheme），新增 `x86_64-unknown-linux-gnu`（packager=linux-deb，version_scheme=monotonic）；mac/win 路径行为逐位不变（`packaging/tests/test_build.py` 未改且全绿）。
- 构建号单调纪律：`build-floor.json` exclusive_floor=900003，≤floor 拒绝；`--allow-nonmonotonic-build` 仅限一次性包。
- `.github/workflows/ci.yml` 新增 Linux job（分层：fmt/clippy/test 一层；构建+组包+`dpkg-deb -x` 冒烟+ldd 审计一层）；不动既有 job，不含 tag/Release。
- `packaging/tests/test_linux_deb.py`：8 项（Depends 审计/构建号地板/布局/权限/五字段契约/缺二进制拒组）。

## 实测踩坑（900004 构建序列，六轮）

1. 尝试 2：license 抓取 60s 超时（慢代理）→ `/tmp/oink-license-npm` tarball 缓存可续跑，重试即过。
2. 尝试 3：attribution drift——W2 加 `unicode-normalization`/`libc` 依赖未同批重生成署名。补 `7043e46`（652 组件）。**教训：加依赖的提交必须同批 `npm run licenses`。**
3. 尝试 4：Depends 审计首跑真二进制即 fail-closed 拦下 `libcairo.so.2`——映射表按手工 900003 配方写成，没见过 Tauri GUI 的真实 NEEDED 面。`7882f5f` 按 `objdump -p` 实测补齐 webkit2gtk/gtk-rs 直接链接面 7 个 soname，修正 `.so.37` 错 soname；`libsystemd0` 移出（全仓零链接零 dlopen，dbus crate 纯协议实现）。审计现映射全部 20 个直接 soname → 19 个包。
4. 尝试 5：组包成功但 97MB（900003 为 29.9MB）——共享 release 策略内嵌 debug=1+strip=none，mac 靠编译期 split、win 靠 PDB，Linux 两臂都没有，DWARF 全进载荷（900003 二进制 0 个 .debug_* 段）。`f949e05` 组包前 `objcopy --strip-debug`（symtab 保留，panic/胶囊仍能解析名字），`--symbols-output` 给定时归档 `<dir>/linux/*.debug`。
5. 尝试 6（终）：**成功**。同号重打安全：97MB 的 900004 未安装未分发。

## 最终产物与验证

- 包：`target/x86_64-unknown-linux-gnu/release/oink_0.3.7-build900004_amd64.deb`，30,345,688 字节（900003 为 29.9MB，同量级），sha256 `cfaeb6c30f2a84271b2bfb272bb20dac628096d8f27666061e5a5499551ee3b8`。
- 五字段契约（独立 `dpkg-deb --field` 复核，对 `local_deb.rs:44-66`）：Package=oink / Version=0.3.7 / Architecture=amd64 / X-Oink-Build=900004 / X-Oink-Source-Tree=bf5752c3…29fbc。
- 载荷与 900003 安装态逐路径一致（/opt/oink 四件 + /usr/bin 符号链接 + desktop + hicolor 四档）；installed.json 回执 schema 1 / protocol_baseline 1 / build 900004。
- 三二进制 0 个 .debug_* 段、symtab 保留；ldd 零缺失 ×3；`oink-agent --version` → 0.3.7。
- 私有符号归档 `/home/wgh/oink-symbols/900004/linux/*.debug`（528MB，构建树外）。
- 测试：packaging 套件 287 项 OK、build-support 套件 330 项 OK（`test_build.py` 未改动）。

## 安装验收（交用户）

`.release-tools/install-900004.sh`（gitignored）：dpkg -i → 契约/布局/回执/二进制/运行库五段自动检查 → 界面内三项手测（粘贴为文件开关→nemo actions 落盘、autostart 开关→Exec=/opt/oink/oink、Nemo 右键菜单）。**顺带复核 D1（安装态自动注册）与 autostart `0872850` 修复**（对账文档重登记项）。

## 登记缺口

- `generate-licenses.mjs:81` platforms 列表无 linux-x64 → 署名产物不含 Linux-only 依赖（x11-dl/fuser 等）。本轮登记，不阻塞（署名面向已发布平台；Linux 包对外发布前须补）。
