# SylixOS Rust 工具链仓库维护规范

## 仓库合规与边界

- 保持工具链独立解耦：禁止在仓内引入个人路径（`/home/...`、`/Users/...`）、板卡/内网 IP 或外部私有构建工具引用。
- `tools/`（含 `tools/sylixos-rust-ld/`）、`tests/` 与 `crates/**/sylixos*` 源码严禁写注释（仅允许脚本首行 shebang）；执行 Python 脚本统一带 `PYTHONDONTWRITEBYTECODE=1`，禁止残留 `__pycache__`、`tests/**/target`、`tools/*/target`、`crates/*/Cargo.lock`、`.cargo-ok`、`.orig`、`.bak`。
- 上游大型测试向量与第三方源码不入仓，使用锁定版本与 SHA-256 外部缓存目录拉取；验证用临时工程放会话 scratch 或外部缓存，不留宿工作区与上层目录。
- 提交前运行 `PYTHONDONTWRITEBYTECODE=1 python3 tools/check-repo.py`（已生成 `dist/` 或发版前加 `--require-dist`，严格检查加 `--strict`）、`PYTHONDONTWRITEBYTECODE=1 python3 tools/crates-sync.py check --offline --require-patches` 与 `PYTHONDONTWRITEBYTECODE=1 python3 tools/self-test.py`，确认补丁同步、`dist/` 同步、干净树完整性、注释规范及全仓宿主 `unexpected_cfgs` 零告警。

## `rust.patch`、链接器与标准库维护

- 保持 `patches/rust.patch` 最小化且只承载工具链根因修复（不要为测试 runner 变通改动 `rust/library/test/`）；修改 `rust/` 后须同时执行 `tools/export-patches.sh` 原子刷新补丁与完整 `bash tools/build-toolchain.sh` 重建 `dist/sylixos-rust-toolchain`（仅改 `crates/libc` 才可用 `--rust-src-only`）。
- 静态 ABI 链接标志下沉在 `rust/compiler/rustc_target/src/spec/` 的 `pre_link_args`；动态参数过滤、Base 目录探测与 app/cdylib 分派由纯 `std` 原生二进制 `tools/sylixos-rust-ld`（以 `aarch64-sylixos-rust-ld`/`x86_64-sylixos-rust-ld` 软链调用）承载，改动后须运行 `cargo test --manifest-path tools/sylixos-rust-ld/Cargo.toml --target-dir <tmp>`。
- 验证 `coretests`/`alloctests`/`std` 时不要跑 `x.py`（会污染 `rust/build` 并重编 sysroot），改用 `RUSTC_BOOTSTRAP=1 cargo +sylixos test --target aarch64-unknown-sylixos`。
- `tests/` 下禁止使用 `#[tokio::main]`，须显式构造 `tokio::runtime::Builder` 并在退出前调用 `shutdown_timeout`，避免 `VPROC_EXIT_FORCE=0` 下后台线程阻塞退出。

## `crates/libc` 双基线 ABI 纪律

- `crates/libc` 必须同时兼容 3.6.5 LTS 与 3.9.0 ECS 双基线：严禁加入仅 3.9.0 存在的 `*at`/`AT_*` 或任何基线未导出的幽灵符号；C 原型与 POSIX 宽度不一致或双基线返回类型分化的接口（如 `kill`/`sigqueue`/`fgets`/`ttyname_r`）须通过私有 64 位 `#[link_name]` 外部声明加运行时判别的 POSIX 包装函数收口，禁止仅靠 `exemptions.json` 掩盖真实运行时 ABI 不兼容。
- 每次改动 `crates/libc` 后必须通过双基线全量离线四维校验：`PYTHONDONTWRITEBYTECODE=1 python3 tools/abi-probe/run.py --base365 <lts365-base> --base390 <ecs390-base>`（0 错、100% 审计；`tools/abi-probe/exemptions.json` 仅用于登记私有 shim 与头文件签名差异等不可消除项，必须限定基线作用域，禁用通配符）。
- 仅改动 `crates/libc` 时须运行 `bash tools/build-toolchain.sh --rust-src-only` 同步刷新 `dist/sylixos-rust-toolchain` 内嵌 `rust-src` 的 `library/libc` 副本（发布打包再加 `--tarball`）。

## `crates/` 生态补丁规范

- 新增或调整 `crates/<dir>` 后必须在 `crates/patch-crates-io.toml` 与 `crates/UPSTREAM.toml` 同步登记，并运行 `PYTHONDONTWRITEBYTECODE=1 python3 tools/crates-sync.py export-patches` 与 `check --offline --require-patches` 同步更新 `patches/crates/<dir>.patch`；同一 crate 多主版本按 `<name>-<major.minor>` 建目录并用 `<name>_<majmin>` 别名注册（如 `nix-0.32` / `nix_032`），多版本须保持 `template_group` 补丁一致。
- 凡源码引用 `target_os = "sylixos"` 的补丁 crate（无论是否开启 `deny(unexpected_cfgs)`），都必须在 `build.rs` 声明 `println!("cargo:rustc-check-cfg=cfg(target_os, values(\"sylixos\"))");` 或在 `Cargo.toml` 的 `[lints.rust.unexpected_cfgs]` 补充 `check-cfg = ['cfg(target_os, values("sylixos"))']`，确保宿主默认 `rustc` 共用 `[patch.crates-io]` 时零报错、零告警。
- 维护 `crates/cc` 或 C/C++ `*-sys` 补丁（含 CMake builder）时：强制透传 `-mno-outline-atomics`（避免 GCC 10.2.1 生成未定义的 `__aarch64_*` 辅助符号）；SylixOS Base 头文件（含 `libcextern/libcextern/include`）使用 `-isystem` 而非 `-I`（避免系统头告警打断 `-Werror`）；与链接器一致支持 `SYLIXOS_CC` / `SYLIXOS_X86_64_CC` 环境变量。
- 维护 `std` 或 POSIX 封装 crate（`socket2`/`rustix`/`nix`/`mio` 等）时，须注意以下 SylixOS 内核差异（完整分层契约见 `docs/PLATFORM_CONTRACT.md`）：
  - `wait` 状态码：内核 `WIFSTOPPED`（`0xff0000`）与 `WIFEXITED`/`WIFSIGNALED`（`0xff00`）非互斥，已在 `crates/libc` 统一收口为互斥实现并补齐 `WIFCONTINUED`，上层 crate 直接复用 `libc` 宏，勿再重复写 `!WIFSTOPPED` 特判。
  - 文件描述符标志：经双板实测，`socket`/`socketpair`/`pipe2`/`eventfd` 原生支持 `*_NONBLOCK`/`*_CLOEXEC` 标志，且 `accept`/`accept4` 不继承监听 socket 的 `O_NONBLOCK`，无需追加重复 `fcntl` 兜底；但 `pipe2` 非阻塞空读存在跨版本差异（3.9.1 LTS 返 `-1/EAGAIN`，3.9.0 ECS 返 `0`），`eventfd` 非阻塞空读在双基线均置 `EAGAIN` 但返 `0`。
  - 进程与路径行为：`posix_spawn` 会静默截断超过 128 项的 `argv`/`envp`（须前置返回 `E2BIG`）；`exec`/退出路径须设 `LW_VPROC_EXIT_FORCE`；`sockaddr_un` 须填写 `sun_len`；相对路径 `canonicalize` 须展开 `cwd` 符号链接。

## 产物校验与板端测试

- 上板前对目标 ELF 执行双基线 `PYTHONDONTWRITEBYTECODE=1 python3 tools/check-elf.py --base365 <lts365-base> --base390 <ecs390-base>`，确认满足 `DT_NEEDED` 白名单、`cdylib` 零 `libvpmpdm`-only 符号依赖、无缺失符号，且无 `PT_TLS`/`DT_RPATH`/可执行栈/ARM64 LSE 指令（`-C prefer-dynamic` 传 `--sysroot dist/sylixos-rust-toolchain`）。
- 板端测试优先通过 `tools/sylixos-test-runner.py`：工具链默认已启用 `panic=unwind`，`auto` 模式自动走 `native` 原生执行 `#[should_panic]`，无需 `-Zpanic_abort_tests`；仅对显式 `-C panic=abort` 产物使用 `-Zpanic_abort_tests`（配 `SYLIXOS_TEST_MODE=hybrid` 与 `--test-threads=1`）。默认主线程栈为 4 MiB。
- 每次板端验收须在 `VPROC_EXIT_FORCE=0` 下确认干净退出，测后核查 `/tmp` 前后 diff 零残留与 `ps` 无孤儿进程（`tools/run-regression.py --log-dir <dir>` 自动执行并归档）。
