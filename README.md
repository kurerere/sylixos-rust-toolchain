# SylixOS Rust 工具链

面向 SylixOS 用户态的独立 Rust 交叉编译工具链，支持 `aarch64-unknown-sylixos`（兼容只读 `ecs365` / `ecs390` 双基线，已完成双板真机验证）与 `x86_64-unknown-sylixos`（基于 SylixOS 3.6.5 LTS `X86_64/Release` 完成离线交叉工具链、四维 ABI 与 ELF 校验；无 x86_64 真机板卡，未做板端实测）。

## 前置依赖

- 宿主机：`x86_64-unknown-linux-gnu`
- 官方交叉编译器：`aarch64-sylixos-elf-*`（构建 `x86_64-unknown-sylixos` 时另需 `x86_64-sylixos-elf-*`）
- 只读 SylixOS Base 目录（Release 版 `libsylixos` 与 `libcextern`；`x86_64` 使用含 `build/X86_64/Release` 的目录）
- `python3`

## 安装与使用

```bash
sha256sum -c sylixos-rust-toolchain-aarch64-x86_64-linux.tar.gz.sha256
tar -xzf sylixos-rust-toolchain-aarch64-x86_64-linux.tar.gz -C /opt
rustup toolchain link sylixos /opt/sylixos-rust-toolchain-aarch64
```

不使用 `rustup` 时，将 `/opt/sylixos-rust-toolchain-aarch64/bin` 加入 `PATH`。

纯 `std` 项目可直接构建：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
cargo +sylixos build --target aarch64-unknown-sylixos --release

export SYLIXOS_X86_64_BASE=/path/to/sylixos-x86_64-base
cargo +sylixos build --target x86_64-unknown-sylixos --release
```

工具链默认 panic 策略已启用 **`panic=unwind`**（`aarch64-unknown-sylixos` 与 `x86_64-unknown-sylixos` 均复用 GCC `crtbegin.o` `DT_INIT` `__register_frame_info` 与 `libgcc.a`，保持 `eh_frame_header: false` 与 `TlsModel::Emulated`）。`#![no_std]` + `panic = "abort"` 工程须配合 `RUSTC_BOOTSTRAP=1` 与 `-Z build-std=core,alloc` 构建，避免从预编 `panic=unwind` 的 `libcore` 带出未定义的 `rust_eh_personality`。

包含 `libc` 在内的全部 26 个补丁 crate 均位于 `crates/` 并统一在 `crates/patch-crates-io.toml` 注册。外部项目可通过本地路径或单一 Git 仓库 URL 直接在 `[patch.crates-io]` 引用（发布正式 tag 后建议固定到对应 tag，也可用本地 `path`；交叉 GCC 不在默认位置时分别设置 `SYLIXOS_CC` 或 `SYLIXOS_X86_64_CC`）：

```toml
[patch.crates-io]
libc = { git = "https://github.com/kurerere/sylixos-rust-toolchain", branch = "master" }
mio = { git = "https://github.com/kurerere/sylixos-rust-toolchain", branch = "master" }
tokio = { git = "https://github.com/kurerere/sylixos-rust-toolchain", branch = "master" }
```

### 补丁 Crate 清单与要点

- **基础与运行时**：`libc`（0.2.192，按架构区分 `wchar_t`：`aarch64` 为 `c_uint`，`x86_64` 为 `c_int`）、`cc`（1.16.0，支持 `aarch64-unknown-sylixos` 与 `x86_64-unknown-sylixos`，ARM64 统一传入 `-mno-outline-atomics`，对 SylixOS 基线头文件含 `libcextern/libcextern/include` 使用 `-isystem`，并支持 `SYLIXOS_CC` / `SYLIXOS_X86_64_CC` 与 `SYLIXOS_BASE` / `SYLIXOS_X86_64_BASE` 环境变量定位编译器与头文件）、`errno`（0.3.15）、`getrandom-0.2`（0.2.15）/ `getrandom-0.3`（0.3.3）/ `getrandom-0.4`（0.4.4）、`parking_lot_core`（0.9.12）、`num_cpus`（1.17.0）、`memmap2`（0.9.12）、`terminal_size`（0.4.4）、`walkdir`（3.1.1）。
- **网络、异步与加密**：`socket2`（0.6.7）、`mio`（1.2.6）、`tokio`（1.55.1）、`ring`（0.17.14）、`if-addrs`（0.16.0）。
- **系统接口（双基线非 `*at` 策略）**：`rustix`（1.1.7，`use-libc` 后端）、`nix-0.30`（0.30.1）/ `nix-0.31`（0.31.4）/ `nix-0.32`（0.32.0）、`faccess`（0.2.4）。严格遵循 `ecs365` / `ecs390` 双基线导出交集，裁剪仅 `ecs390` 存在的 `*at`/`AT_*` 族接口以保证产物跨版本可加载；对齐 BSD `sockaddr*` 长度字段（含 `SockaddrLike::len()`）、无 `d_ino` 的 `dirent` 及 `termios` 布局。
- **TLS、随机源、网卡与命令行批处理**：
  - `aws-lc-sys`（0.48.0）：`sylixos` 下跳过 `-pthread` 与 `find_package(Threads)`、启用 `-DOPENSSL_SYLIXOS=1` 与 ARM64 `-mno-outline-atomics`、`cmake_builder` 显式传入 `CMAKE_SYSTEM_PROCESSOR=target_arch()`（恢复 AArch64 汇编产物）、关闭 ELF 弱符号钩子、以固定 `x0` 的 EL0 寄存器探测 `id_aa64pfr0_el1`/`id_aa64isar0_el1`、使用 `getentropy` + `jitterentropy` 熵源并标记无 `fork`；内置对齐 `aarch64-unknown-sylixos` ABI（`tm`/`pthread_rwlock_t`/`FILE`）的预生成绑定，免 `bindgen`/`libclang` 支持 `aws-lc-rs 1.20`、`rustls 0.23` 与 `reqwest 0.13` 默认 TLS 后端（`x86_64_unknown_sylixos` 暂缺预生成绑定）。
  - `openssl-probe`（0.2.2）：新增 SylixOS 默认系统 CA 路径 `/lib/jsre/certs/ca-certificates.crt` 与 `/lib/jsre/certs`（兼容 `/etc/ssl/certs`），使 `rustls-native-certs` 在无 `SSL_CERT_FILE`/`SSL_CERT_DIR` 环境变量时也能自动发现根证书。
  - `rand-0.8`（0.8.8）：`ReseedingRng` 在 `target_os = "sylixos"` 上跳过 `pthread_atfork`，避免 `thread_rng()` 与 HTTP Digest 认证触发 `ENOSYS` panic。
  - `network-interface`（1.1.4）：为 `target_os = "sylixos"` 添加 `libc` 依赖并复用现有 `unix` 模块实现与导出，附 `check-cfg` 声明；未修改上游 `getifaddrs` 或广播地址过滤逻辑。
  - `argmax`（0.4.0）：绕开误报的 `sysconf(_SC_ARG_MAX)=64` 与 ARM64 64 KiB 页扣减归零问题，采用 64 KiB 净字节预算并限制单批 `argv` 总参数个数 `<= 120`，防止触碰内核 `posix_spawn` 128 参数上限而静默截断。

### 真实 CLI 应用交叉构建参考

将上游源码引入 `[patch.crates-io]`（上游自带 `Cargo.lock` 锁旧版本时先移除或刷新以命中 patch），使用以下构建参数即可生成双基线兼容的 ARM64 Release ELF：

- **`fd`（`fd-find 10.5.2`）**：关闭默认 `use-jemalloc`，开启 `completions`：

```bash
cargo +sylixos build --release --target aarch64-unknown-sylixos --no-default-features --features completions
```

  板端使用 `-x`/`-X` 时，目标子命令须传真实 ELF（如 `/usr/local/bin/wc`、`/usr/local/bin/sha256sum`），不可调用 ttinyShell 内建命令；超 120 个文件时 `-X` 经 `crates/argmax` 自动分批执行。

- **`xh`（`0.25.3`）**：基于 `reqwest 0.12` 与 `ring 0.17.14`（新版 `reqwest 0.13` / `rustls` 默认 `aws-lc-rs` 后端已由 `crates/aws-lc-sys` 支持）：

```bash
cargo +sylixos build --release --target aarch64-unknown-sylixos --no-default-features --features rustls,network-interface
```

  支持 HTTP/1.1、HTTPS TLS 1.3 + HTTP/2（ALPN `h2`）、自动发现系统 CA 或通过 `SSL_CERT_FILE`/`--verify` 指定根证书、Basic/Digest 认证及 `--interface <ifname>` 网卡绑定。

## 源码复现与校验入口

上游 `rust` 与 `rust/library/backtrace` 基准 commit 及补丁位于 `patches/`（参数详见各脚本 `--help`）：

```bash
bash tools/setup-source.sh --fetch
bash tools/export-patches.sh
SYLIXOS_BASE=/path/to/sylixos-base bash tools/build-toolchain.sh
SYLIXOS_BASE=/path/to/sylixos-base SYLIXOS_X86_64_BASE=/path/to/sylixos-x86_64-base bash tools/build-toolchain.sh
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/check-elf.py <elf>
python3 tools/check-elf.py --arch x86_64 --base /path/to/sylixos-x86_64-base <elf>
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/abi-probe/run.py
python3 tools/abi-probe/run.py --arch x86_64 --base /path/to/sylixos-x86_64-base
python3 tools/run-regression.py --suite all --base365 <lts365-base> --base390 <ecs390-base> --board <board-ip> --exec-test
python3 tools/check-repo.py --require-dist
```

- **多架构构建与链接器包装**：`tools/build-toolchain.sh` 默认输出 `dist/sylixos-rust-toolchain-aarch64`；仅设 `SYLIXOS_BASE` 时只编 `aarch64-unknown-sylixos`，同时设置 `SYLIXOS_X86_64_BASE`（或 `--targets aarch64-unknown-sylixos,x86_64-unknown-sylixos`）时一并构建 `x86_64-unknown-sylixos` 标准库并打包 `tools/x86_64-sylixos-rust-ld`（因 `x86_64-sylixos-elf-gcc` 默认 `*link:` spec 为空，链接器包装显式传入 `-Wl,-shared -shared`）。
- **离线 `rust-src` 打包（`tools/build-toolchain.sh`）**：默认将 `rust/library`、同步复制并重写相对路径后的 `crates/libc`（不改动源仓库）以及离线 `vendor/` 与 `.cargo/config.toml` 一并打包至 `<sysroot>/lib/rustlib/src/rust/library`，支持 `rust-analyzer` 源码跳转与 `-Z build-std` 离线解析。常用开关：
  - `--no-rust-src`：跳过 `rust-src` 打包；
  - `--no-rust-src-vendor`：打包 `rust-src` 但跳过离线 `vendor/`；
  - `--rust-src-only`：不重编 `rustc`，幂等刷新已有 `dist` 工具链内的 `rust-src`（默认仅刷新目录，需配 `--tarball` 才重打 `.tar.gz` 与 `.sha256`）。
- **离线 ABI 全量校验（`tools/abi-probe/run.py`）**：基于 `rustdoc JSON` 对 `crates/libc` 做四维离线校验（常量值、类型与字段布局、函数/静态签名、动态库符号表），支持 `--arch {aarch64,x86_64}`（默认 `aarch64`）。默认要求 `--base`（或 `SYLIXOS_BASE`）同时包含源码头文件与 Release 动态库；若头文件与动态库分属不同目录，可通过 `--sym-base` 指定动态库目录（双基线可用 `--base365`/`--base390` 及 `--sym-base365`/`--sym-base390`）。
- **仓内回归套件入口（`tools/run-regression.py`）**：自动发现 `tests/` 下的套件并默认使用外部临时 `target-dir`（不污染 `tests/**/target`），完成交叉编译、双基线 `tools/check-elf.py` 与可选 `--board` 上板执行和 `/tmp` 零残留核查。其中 `m0-smoke` 为 `#![no_std]` + `panic = "abort"`，脚本自动以 `RUSTC_BOOTSTRAP=1` + `-Z build-std=core,alloc` 复用 `dist/` 内置离线 `rust-src`；`realworld-app` 默认附加 `--self-test`；`--exec-test` 额外触发 `regression-suite` 的 `Command::exec` 子模式。
- **板端测试执行器（`tools/sylixos-test-runner.py`）**：作为 `cargo test` runner 上传并在 SylixOS 开发板上运行交叉编译产物。`auto` 模式自动识别 `panic=unwind` 产物（检测 `.gcc_except_table` 段与真实定义的 `rust_eh_personality`）并默认走 `native` 模式原生执行 `#[should_panic]`，无需 `-Zpanic_abort_tests`；对显式 `-C panic=abort` 产物保持 `hybrid` / `abort_only` / `skip` 向下兼容（在 `panic=unwind` 目标上显式加 `-Zpanic_abort_tests` 时请同时设 `SYLIXOS_TEST_MODE=hybrid`）：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
export SYLIXOS_BOARD=<board-ip>
export SYLIXOS_SYDB=/path/to/sydb.py
export CARGO_TARGET_AARCH64_UNKNOWN_SYLIXOS_RUNNER="python3 $(pwd)/tools/sylixos-test-runner.py"
cargo +sylixos test --target aarch64-unknown-sylixos -- --test-threads=1
```

上游标准库与核心生态测试套的双板实测结果及差异清单见 [tests/UPSTREAM_TEST_RESULTS.md](tests/UPSTREAM_TEST_RESULTS.md)。

## 运行期边界

- **带 `std` 的 `cdylib` 禁 `dlclose`**：含 `std` 全局状态与模拟 TLS，可 `dlopen`/`dlsym`，运行期禁止 `dlclose`。
- **`AF_UNIX` 行为差异**：`AF_UNIX SOCK_STREAM` 的 `connect()` 同步阻塞等待对端 `accept()` 握手；`MSG_PEEK`、`shutdown(SHUT_WR)` 半关闭读缓冲、`SO_PEERCRED`、非阻塞 `SOCK_DGRAM` 写满返回值及 `readv`（`std` 已回退 `default_read_vectored`）与 Linux 存在内核差异。
- **lwIP 与 `poll` 边界**：不支持 `SO_REUSEPORT`；`SO_SNDBUF` 不可动态缩小；connected UDP 不上报 ICMP Port Unreachable；无 `POLLRDHUP`/`EPOLLRDHUP`（TCP/UDS 对端半关闭不会触发 `is_read_closed()`）。
- **`VPROC_EXIT_FORCE=0` 与进程退出**：`VPROC_EXIT_FORCE` 为 TShell 变量而非进程环境变量；默认 `0` 下，`main` 返回或未接管 `SIGTERM` 均不强制终止后台工作线程，主线程会阻塞等待，服务须显式处理 `SIGTERM` 并在退出前关闭运行时与工作线程。多线程 Rust 进程中主线程调用 `std::process::exit(1)` 会因 `LW_VPROC_EXIT_FORCE` 清理子线程产生 `0x0901`（与外部 `kill -9` 无法区分），非主线程调用 `exit(1)` 则产生 `0x0f01`（与外部 `kill -TERM` 无法区分）；`exit(N != 1)` 均已在 `std` 正确还原退出码。
- **`eventfd` 与 `tcgetattr` 内核返回差异**：SylixOS `eventfd` 在 `O_NONBLOCK` 且计数器为 0 时调用 `_ErrorHandle(EAGAIN)` 但返回 `0` 而非 `-1`（`std::io::Read` 会视作 `Ok(0)`，直接校验须用 `libc::read`）；3.9.1 LTS 上对非 tty（如 `stdin` 或 `/dev/null`）调用 `tcgetattr` 返回 `ENOSYS` 而非 `ENOTTY`。
- **`panic=unwind` 与并发 `abort()` 边界**：默认目标策略已切为 `panic=unwind`；若显式切回 `panic=abort`，板端多线程并发触发 `abort()` 仍可能产生不可杀内核安全区阻塞线程，跑高并发测试建议传 `--test-threads=1`（`sylixos-test-runner.py` 在失败二分阶段默认自动追加）。
- **无 `fork()`、`pre_exec`、`mkfifo` 与 `pthread_atfork`**：`fork()`、`pthread_atfork()`、`mkfifo()` 均返回 `ENOSYS`；`Command` 基于 `posix_spawn`，`CommandExt::pre_exec` 返回 `ErrorKind::Unsupported`，`Command::exec` 退出前会先设置 `LW_VPROC_EXIT_FORCE`；依赖 `pthread_atfork` 的 `rand 0.8` 已在 `crates/rand-0.8` 提供规避补丁。
- **`sysconf(_SC_ARG_MAX)` 与 `posix_spawn` 参数上限**：SylixOS `sysconf(_SC_ARG_MAX)` 返回 `64`（`LW_CFG_SHELL_MAX_KEYWORDLEN`），且 `posix_spawn` 参数解析受 `LW_CFG_SHELL_MAX_PARAMNUM=128` 截断限制；`std::process::Command::spawn` 已前置检查 `argv`/`envp` 数量（`> 128` 返回 `E2BIG`），批量拼装外部命令参数时应使用 `crates/argmax` 补丁或将单批 `argv` 个数控制在 120 以内。
- **`x86_64-unknown-sylixos` 当前边界**：`aws-lc-sys 0.48.0` 暂缺 `x86_64_unknown_sylixos` 预生成绑定（需独立 `bindgen` 工程生成，不阻塞其余 22 个核心 crate 与 `ring 0.17.14`）；目前无 x86_64 真机板卡，仅完成离线工具链、四维 ABI 与 ELF 校验。

## 许可证

本仓库自有脚本与配置采用 MIT / Apache-2.0 双协议（见 `LICENSE-MIT` 与 `LICENSE-APACHE`）；`crates/` 与 `patches/` 遵循各自上游开源协议。
