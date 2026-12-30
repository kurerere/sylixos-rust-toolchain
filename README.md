# SylixOS ARM64 Rust 工具链

面向 SylixOS ARM64 (`aarch64-unknown-sylixos`) 用户态的独立 Rust 交叉编译工具链，零改动兼容只读 SylixOS Base（已验证 `ecs365` 与 `ecs390`）。

## 前置依赖

- 宿主机：`x86_64-unknown-linux-gnu`
- 官方交叉编译器：`aarch64-sylixos-elf-*`
- 只读 SylixOS Base 目录（Release 版 `libsylixos` 与 `libcextern`）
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
```

包含 `libc` 在内的全部 26 个补丁 crate 均位于 `crates/` 并统一在 `crates/patch-crates-io.toml` 注册。外部项目可通过本地路径或单一 Git 仓库 URL 直接在 `[patch.crates-io]` 引用（发布正式 tag 后建议固定到对应 tag，也可用本地 `path`；`aarch64-sylixos-elf-gcc` 不在默认位置时设置 `SYLIXOS_CC`）：

```toml
[patch.crates-io]
libc = { git = "https://github.com/kurerere/sylixos-rust-toolchain", branch = "master" }
mio = { git = "https://github.com/kurerere/sylixos-rust-toolchain", branch = "master" }
tokio = { git = "https://github.com/kurerere/sylixos-rust-toolchain", branch = "master" }
```

### 补丁 Crate 清单与要点

- **基础与运行时**：`libc`（0.2.192）、`cc`（1.16.0，统一传入 `-mno-outline-atomics`、对 SylixOS 基线头文件含 `libcextern/libcextern/include` 使用 `-isystem`，并支持 `SYLIXOS_CC` 环境变量定位编译器与配套 binutils）、`errno`（0.3.15）、`getrandom-0.2`（0.2.15）/ `getrandom-0.3`（0.3.3）/ `getrandom-0.4`（0.4.4）、`parking_lot_core`（0.9.12）、`num_cpus`（1.17.0）、`memmap2`（0.9.12）、`terminal_size`（0.4.4）、`walkdir`（3.1.1）。
- **网络、异步与加密**：`socket2`（0.6.7）、`mio`（1.2.6）、`tokio`（1.55.1）、`ring`（0.17.14）、`if-addrs`（0.16.0）。
- **系统接口（双基线非 `*at` 策略）**：`rustix`（1.1.7，`use-libc` 后端）、`nix-0.30`（0.30.1）/ `nix-0.31`（0.31.4）/ `nix-0.32`（0.32.0）、`faccess`（0.2.4）。严格遵循 `ecs365` / `ecs390` 双基线导出交集，裁剪仅 `ecs390` 存在的 `*at`/`AT_*` 族接口以保证产物跨版本可加载；对齐 BSD `sockaddr*` 长度字段（含 `SockaddrLike::len()`）、无 `d_ino` 的 `dirent` 及 `termios` 布局。
- **TLS、随机源、网卡与命令行批处理**：
  - `aws-lc-sys`（0.48.0）：`sylixos` 下跳过 `-pthread` 与 `find_package(Threads)`、启用 `-DOPENSSL_SYLIXOS=1` 与 `-mno-outline-atomics`、关闭 ELF 弱符号钩子、以固定 `x0` 的 EL0 寄存器探测 `id_aa64pfr0_el1`/`id_aa64isar0_el1`、使用 `getentropy` + `jitterentropy` 熵源并标记无 `fork`；内置对齐 SylixOS ABI（`tm`/`pthread_rwlock_t`/`FILE`）的预生成绑定，免 `bindgen`/`libclang` 支持 `aws-lc-rs 1.20`、`rustls 0.23` 与 `reqwest 0.13` 默认 TLS 后端。
  - `openssl-probe`（0.2.2）：新增 SylixOS 默认系统 CA 路径 `/lib/jsre/certs/ca-certificates.crt` 与 `/lib/jsre/certs`（兼容 `/etc/ssl/certs`），使 `rustls-native-certs` 在无 `SSL_CERT_FILE`/`SSL_CERT_DIR` 环境变量时也能自动发现根证书。
  - `rand-0.8`（0.8.8）：`ReseedingRng` 在 `target_os = "sylixos"` 上跳过 `pthread_atfork`，避免 `thread_rng()` 与 HTTP Digest 认证触发 `ENOSYS` panic。
  - `network-interface`（1.1.4）：基于 `getifaddrs` 枚举网卡 IPv4/IPv6 与 MAC 地址，按 `IFF_BROADCAST` 过滤避免伪广播地址。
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
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/check-elf.py <elf>
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/abi-probe/run.py
python3 tools/check-repo.py
```

- **离线 `rust-src` 打包（`tools/build-toolchain.sh`）**：默认将 `rust/library`、同步复制并重写相对路径后的 `crates/libc`（不改动源仓库）以及离线 `vendor/` 与 `.cargo/config.toml` 一并打包至 `<sysroot>/lib/rustlib/src/rust/library`，支持 `rust-analyzer` 源码跳转与 `-Z build-std` 离线解析。常用开关：
  - `--no-rust-src`：跳过 `rust-src` 打包；
  - `--no-rust-src-vendor`：打包 `rust-src` 但跳过离线 `vendor/`；
  - `--rust-src-only`：不重编 `rustc`，幂等刷新已有 `dist` 工具链内的 `rust-src`（默认仅刷新目录，需配 `--tarball` 才重打 `.tar.gz` 与 `.sha256`）。
- **离线 ABI 全量校验（`tools/abi-probe/run.py`）**：基于 `rustdoc JSON` 对 `crates/libc` 做四维离线校验（常量值、类型与字段布局、函数/静态签名、动态库符号表）。默认要求 `--base`（或 `SYLIXOS_BASE`）同时包含源码头文件与 Release 动态库；若头文件与动态库分属不同目录，可通过 `--sym-base` 指定动态库目录（双基线可用 `--base365`/`--base390` 及 `--sym-base365`/`--sym-base390`）。
- **板端测试执行器（`tools/sylixos-test-runner.py`）**：作为 `cargo test` runner 上传并在 SylixOS 开发板上运行交叉编译产物，内置失败二分定位与 `#[should_panic]` 校验。推荐配合 `-Zpanic_abort_tests` 以精确校验 `#[should_panic]` 预期消息（不加该标志时默认跳过 `#[should_panic]`，或设 `SYLIXOS_TEST_SHOULD_PANIC=abort_only` 仅校验 `SIGABRT`）：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
export SYLIXOS_BOARD=<board-ip>
export SYLIXOS_SYDB=/path/to/sydb.py
export RUSTC_BOOTSTRAP=1
export CARGO_TARGET_AARCH64_UNKNOWN_SYLIXOS_RUSTFLAGS="-Zpanic_abort_tests"
export CARGO_TARGET_AARCH64_UNKNOWN_SYLIXOS_RUNNER="python3 $(pwd)/tools/sylixos-test-runner.py"
cargo +sylixos test --target aarch64-unknown-sylixos -- --test-threads=1
```

上游标准库与核心生态测试套的双板实测结果及差异清单见 [tests/UPSTREAM_TEST_RESULTS.md](tests/UPSTREAM_TEST_RESULTS.md)。

## 运行期边界

- **带 `std` 的 `cdylib` 禁 `dlclose`**：含 `std` 全局状态与模拟 TLS，可 `dlopen`/`dlsym`，运行期禁止 `dlclose`。
- **`AF_UNIX` 行为差异**：`AF_UNIX SOCK_STREAM` 的 `connect()` 同步阻塞等待对端 `accept()` 握手；`MSG_PEEK`、`shutdown(SHUT_WR)` 半关闭读缓冲、`SO_PEERCRED`、非阻塞 `SOCK_DGRAM` 写满返回值及 `readv`（`std` 已回退 `default_read_vectored`）与 Linux 存在内核差异。
- **lwIP 与 `poll` 边界**：不支持 `SO_REUSEPORT`；`SO_SNDBUF` 不可动态缩小；connected UDP 不上报 ICMP Port Unreachable；无 `POLLRDHUP`/`EPOLLRDHUP`（TCP/UDS 对端半关闭不会触发 `is_read_closed()`）。
- **`VPROC_EXIT_FORCE=0` 与进程退出**：`VPROC_EXIT_FORCE` 为 TShell 变量而非进程环境变量；默认 `0` 下，`main` 返回或未接管 `SIGTERM` 均不强制终止后台工作线程，主线程会阻塞等待，服务须显式处理 `SIGTERM` 并在退出前关闭运行时与工作线程。多线程 Rust 进程中主线程调用 `std::process::exit(1)` 会因 `LW_VPROC_EXIT_FORCE` 清理子线程产生 `0x0901`（与外部 `kill -9` 无法区分），非主线程调用 `exit(1)` 则产生 `0x0f01`（与外部 `kill -TERM` 无法区分）；`exit(N != 1)` 均已在 `std` 正确还原退出码。
- **多线程并发 `abort()` 与测试并发度**：目标采用 `panic=abort`，板端多线程并发触发 `abort()` 或超时强杀高并发进程时可能出现不可杀内核安全区阻塞线程；跑包含 `catch_unwind` 或高并发压测的测试二进制建议传 `--test-threads=1`（`sylixos-test-runner.py` 在失败二分阶段默认自动追加）。
- **无 `fork()`、`pre_exec`、`mkfifo` 与 `pthread_atfork`**：`fork()`、`pthread_atfork()`、`mkfifo()` 均返回 `ENOSYS`；`Command` 基于 `posix_spawn`，`CommandExt::pre_exec` 返回 `ErrorKind::Unsupported`，`Command::exec` 退出前会先设置 `LW_VPROC_EXIT_FORCE`；依赖 `pthread_atfork` 的 `rand 0.8` 已在 `crates/rand-0.8` 提供规避补丁。
- **`sysconf(_SC_ARG_MAX)` 与 `posix_spawn` 参数上限**：SylixOS `sysconf(_SC_ARG_MAX)` 返回 `64`（`LW_CFG_SHELL_MAX_KEYWORDLEN`），且 `posix_spawn` 参数解析受 `LW_CFG_SHELL_MAX_PARAMNUM=128` 截断限制；`std::process::Command::spawn` 已前置检查 `argv`/`envp` 数量（`> 128` 返回 `E2BIG`），批量拼装外部命令参数时应使用 `crates/argmax` 补丁或将单批 `argv` 个数控制在 120 以内。

## 许可证

本仓库自有脚本与配置采用 MIT / Apache-2.0 双协议（见 `LICENSE-MIT` 与 `LICENSE-APACHE`）；`crates/` 与 `patches/` 遵循各自上游开源协议。
