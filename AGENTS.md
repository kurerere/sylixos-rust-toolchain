# SylixOS Rust 工具链仓库维护规范

## 仓库合规与边界

- 保持工具链独立解耦：禁止在仓内引入个人路径（`/home/...`、`/Users/...`）、板卡/内网 IP 或外部私有构建工具引用。
- `tools/`、`tests/` 与 `crates/**/sylixos*` 源码严禁写注释（仅允许首行 shebang）；执行 Python 脚本统一带 `PYTHONDONTWRITEBYTECODE=1`，禁止残留 `__pycache__`、`tests/**/target`、`.cargo-ok`、`.orig`、`.bak`。
- 上游大型测试向量与第三方源码不入仓，使用锁定版本与 SHA-256 外部缓存目录拉取；验证用临时工程放会话 scratch 或外部缓存，不留宿工作区与上层目录。
- 提交前运行 `PYTHONDONTWRITEBYTECODE=1 python3 tools/check-repo.py`（已生成 `dist/` 或发版前加 `--require-dist`），确认 `patches/` 与 `rust/` 同步、`dist/` 同步、注释规范及全仓宿主 `unexpected_cfgs` 零告警。

## `rust.patch` 与标准库维护

- 保持 `patches/rust.patch` 最小化且只承载工具链根因修复（不要为测试 runner 变通改动 `rust/library/test/`）；修改 `rust/` 后须同时执行 `tools/export-patches.sh` 刷新补丁与完整 `bash tools/build-toolchain.sh` 重建 `dist/`（仅改 `crates/libc` 才可用 `--rust-src-only`）。
- 验证 `coretests`/`alloctests`/`std` 时不要跑 `x.py`（会污染 `rust/build` 并重编 sysroot），改用 `RUSTC_BOOTSTRAP=1 cargo +sylixos test --target aarch64-unknown-sylixos`。
- `tests/` 下禁止使用 `#[tokio::main]`，须显式构造 `tokio::runtime::Builder` 并在退出前调用 `shutdown_timeout`，避免 `VPROC_EXIT_FORCE=0` 下后台线程阻塞退出。

## `crates/libc` 双基线 ABI 纪律

- `crates/libc` 必须同时兼容 3.6.5 LTS 与 3.9.0 ECS 双基线：严禁加入仅 3.9.0 存在的 `*at`/`AT_*` 或任何基线未导出的幽灵符号；C 原型与 POSIX 宽度不一致或双基线返回类型分化的接口（如 `kill`/`sigqueue`/`fgets`/`ttyname_r`）须通过私有 64 位 `#[link_name]` 外部声明加运行时判别的 POSIX 包装函数收口，禁止仅靠 `exemptions.json` 掩盖真实运行时 ABI 不兼容。
- 每次改动 `crates/libc` 后必须通过双基线全量离线四维校验：`PYTHONDONTWRITEBYTECODE=1 python3 tools/abi-probe/run.py --base365 <lts365-base> --base390 <ecs390-base>`（0 错、100% 审计；`tools/abi-probe/exemptions.json` 仅用于登记私有 shim 与头文件签名差异等不可消除项，必须限定基线作用域，禁用通配符）。
- 仅改动 `crates/libc` 时须运行 `bash tools/build-toolchain.sh --rust-src-only` 同步刷新 `dist/` 内嵌 `rust-src` 的 `library/libc` 副本（发布打包再加 `--tarball`）。

## `crates/` 生态补丁规范

- 新增或调整 `crates/<dir>` 后必须在 `crates/patch-crates-io.toml` 同步登记；同一 crate 多主版本按 `<name>-<major.minor>` 建目录并用 `<name>_<majmin>` 别名注册（如 `nix-0.32` / `nix_032`）。
- 凡源码引用 `target_os = "sylixos"` 的补丁 crate（无论是否开启 `deny(unexpected_cfgs)`），都必须在 `build.rs` 声明 `println!("cargo:rustc-check-cfg=cfg(target_os, values(\"sylixos\"))");` 或在 `Cargo.toml` 的 `[lints.rust.unexpected_cfgs]` 补充 `check-cfg = ['cfg(target_os, values("sylixos"))']`，确保宿主默认 `rustc` 共用 `[patch.crates-io]` 时零报错、零告警。
- 维护 `crates/cc` 或 C/C++ `*-sys` 补丁（含 CMake builder）时：强制透传 `-mno-outline-atomics`（避免 GCC 10.2.1 生成未定义的 `__aarch64_*` 辅助符号）；SylixOS Base 头文件（含 `libcextern/libcextern/include`）使用 `-isystem` 而非 `-I`（避免系统头告警打断 `-Werror`）；与链接器一致支持 `SYLIXOS_CC` 环境变量。
- 维护 `std` 或 POSIX 封装 crate（`socket2`/`rustix`/`nix`/`mio` 等）时，须防备以下 SylixOS 内核差异：
  - `wait` 状态码：`WIFSTOPPED`（`0xff0000`）与 `WIFEXITED`/`WIFSIGNALED`（`0xff00`）非互斥，解码 `exited`/`signaled` 前必须排除 `WIFSTOPPED`。
  - 文件描述符标志：`accept`/`accept4` 会继承监听 socket 的 `O_NONBLOCK`，socket/pipe/eventfd 创建标志须经 `fcntl` 兜底，且未请求非阻塞时须显式清除继承的 `O_NONBLOCK`。
  - 进程与路径行为：`posix_spawn` 会静默截断超过 128 项的 `argv`/`envp`（须前置返回 `E2BIG`）；`exec`/退出路径须设 `LW_VPROC_EXIT_FORCE`；`sockaddr_un` 须填写 `sun_len`；相对路径 `canonicalize` 须展开 `cwd` 符号链接。

## 产物校验与板端测试

- 上板前对目标 ELF 执行双基线 `PYTHONDONTWRITEBYTECODE=1 python3 tools/check-elf.py --base365 <lts365-base> --base390 <ecs390-base>`，确认仅依赖基线动态库、无缺失符号且无 `PT_TLS` 段（目标使用 emulated TLS）。
- 板端测试优先通过 `tools/sylixos-test-runner.py` 配合 `-Zpanic_abort_tests`（保持无该标志的向下兼容），使用充足主线程栈（默认 4 MiB）；含 `catch_unwind` 并发 `abort()` 的测试套或二分排查阶段使用 `--test-threads=1`。
- 每次板端验收须在 `VPROC_EXIT_FORCE=0` 下确认干净退出，测后核查 `/tmp` 零残留与无孤儿进程。
